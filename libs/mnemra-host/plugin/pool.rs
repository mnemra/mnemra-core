//! Plugin instance pool — 3–5 instances per plugin type (R-0016-a/b, R-0007-d).
//!
//! # Pool design
//!
//! The pool holds pre-initialised, tenant-stateless Wasmtime component instances.
//! At host startup, before the MCP server accepts requests (Task 23), the pool
//! is populated with 3–5 instances per registered plugin type. Each invocation
//! borrows a slot, executes, and returns it to the pool — no cross-call state
//! is retained in the instance (R-0007-d: instances are reset or replaced, not
//! re-used across tenant boundaries). A call that finds every slot of its plugin
//! taken waits for one, for at most [`SLOT_WAIT`].
//!
//! # Task 21 scope
//!
//! At V0 the pool mechanism is compiled and the struct is constructible. A live
//! component binary (`.wasm`) is required to populate slots; the `mnemra-echo`
//! plugin is built by the workspace's `plugins/mnemra-echo` crate but is not
//! embedded at compile time (R-0005-d applies to manifests, not component bytes
//! at this stage). Population from actual `.wasm` bytes is deferred to Task 23
//! (MCP server startup wiring).
//!
//! The RED tests do not exercise the pool — they only exercise the `PluginRuntime`
//! manifest-load surface. Pool correctness is validated by integration/smoke tests
//! added when Task 23 wires the pool into the startup sequence.
//!
//! # Core plugin non-uninstallability (R-0002-a/d)
//!
//! The four `core: true` plugins are signed by the mnemra root. They are
//! structurally non-uninstallable at runtime: the pool holds the only live
//! references and there is no API to remove a registered plugin entry from a
//! running pool. The only removal path is a binary rebuild (R-0002-d).
//!
//! At V0 this is structural: `PluginPool` has no `remove` or `unregister` method.
//! A future task that adds dynamic plugin support must go through an ADR gate.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use wasmtime::component::{Component, Instance, Linker};
use wasmtime::{Engine, Store};

use crate::plugin::allowlist::VerifiedGrants;
use crate::plugin::component::{self, HostState};
use crate::plugin::epoch_thread::{EpochTickThread, HealthState, TICK_INTERVAL};
use crate::plugin::limits::{EPOCH_DEADLINE, FUEL_LIMIT, build_engine};

// ---------------------------------------------------------------------------
// Pool constants
// ---------------------------------------------------------------------------

/// Minimum number of pre-initialised instances per plugin type (R-0016-a).
pub const POOL_MIN: usize = 3;

/// Maximum number of pre-initialised instances per plugin type (R-0016-a).
pub const POOL_MAX: usize = 5;

/// The longest a call waits for a slot: one invocation's epoch deadline
/// (R-0007-b). A guest holding a slot is interrupted at that deadline, so a slot
/// still taken after it is one the caller should not count on. Time a holder
/// spends inside a host function is not interrupted and can exceed it. The 500
/// ticks also take slightly longer than 5 s, since each sleeps at least 10 ms: a
/// caller behind five runaway guests can give up just before their slots return.
pub const SLOT_WAIT: Duration =
    Duration::from_millis(TICK_INTERVAL.as_millis() as u64 * EPOCH_DEADLINE);

/// Why no slot was handed to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotUnavailable {
    /// No plugin of that name is registered.
    NotRegistered,
    /// Every slot stayed taken or empty for all of [`SLOT_WAIT`].
    Busy,
    /// The epoch-tick supervisor is degraded (R-0007-h).
    SupervisorDegraded,
}

fn has_free_slot(live: &[LiveModuleEntry], plugin_name: &str) -> bool {
    live.iter()
        .any(|e| e.plugin_name == plugin_name && e.slots.iter().any(Option::is_some))
}

// ---------------------------------------------------------------------------
// LiveSlot — a Task-22 live, trappable instance slot
// ---------------------------------------------------------------------------

/// A live, pre-instantiated, trappable plugin instance held by the pool
/// (R-0016-a/b, R-0007-e/f).
///
/// Holds an ACTUAL Wasmtime `Store` + `Instance` ready to run a verb. This is
/// what makes kill-and-replace GENUINE: the breaching invocation runs on the live
/// instance taken from a slot, and that store (now trapped/poisoned) is dropped
/// while a fresh instance is instantiated back into the slot synchronously
/// (R-0016-c).
///
/// Task 23 migrates this population path to the component model: the slot holds
/// a `component::Component` instantiated via the host `Linker<HostState>`, and a
/// `Plugin` typed-export world handle for the typed `content` invoke.
struct LiveSlot {
    /// The live store for this slot's instance — its data is the `HostState`
    /// (workspace ctx + fenced map + memory limiter). `None` only transiently
    /// while an invocation has taken the slot out and before the replacement lands.
    store: Store<HostState>,
    /// The live, instantiated raw component `Instance` bound to `store`. The raw
    /// instance (not the typed `Plugin` world handle) is held so the pool can
    /// carry both real content plugins and the trap fixtures (which export a bare
    /// `run`, not `content`) uniformly.
    instance: Instance,
}

/// The live, registered component + identity for a plugin, plus its live slots.
///
/// Holds the compiled `Component` and the host `Linker<HostState>` used to
/// (re)instantiate slots. `LiveModuleEntry` is the trappable population path.
struct LiveModuleEntry {
    plugin_name: String,
    plugin_version: String,
    component: Arc<Component>,
    /// The host Linker for this component (host-fn imports + WASI trap-stubs).
    linker: Arc<Linker<HostState>>,
    /// What the signed manifest grants this plugin (host fns, verbs).
    grants: VerifiedGrants,
    /// Live slots. Each is `Some` when populated and `None` only transiently
    /// during a take→repopulate cycle. `slot_count` counts the `Some` entries.
    slots: Vec<Option<LiveSlot>>,
}

/// A live invocation borrowed out of the pool: the slot's store + component world
/// handle moved out for the duration of the call, plus the identity and slot
/// index needed to emit the event and repopulate the slot afterward.
///
/// The `store` + `plugin` are the GENUINE live entry taken from the slot — the
/// slot is left empty (`None`) until `repopulate_slot` instantiates a fresh one.
/// On a trap the store is poisoned; dropping this struct kills it.
pub struct LiveInvocation {
    /// The live store taken from the slot — the caller applies the budget here.
    pub store: Store<HostState>,
    /// The live raw component `Instance` to invoke an export on (the typed
    /// `content` export for the real path; a bare `run` for the trap fixtures).
    pub instance: Instance,
    /// The plugin identity (for the emitted event).
    pub plugin_id: String,
    /// The plugin version (for the emitted event).
    pub plugin_version: String,
    /// The slot index the live entry was taken from (for repopulation).
    pub slot_index: usize,
}

// ---------------------------------------------------------------------------
// PluginPool
// ---------------------------------------------------------------------------

/// The host-level plugin instance pool.
///
/// Holds a pool of slots per registered plugin. Populated at host startup
/// before the MCP server accepts requests (Task 23 wiring). Thread-safe via
/// internal `Mutex`.
pub struct PluginPool {
    /// The shared Wasmtime engine — configured with fuel, epoch, memory limits.
    engine: Engine,
    /// The supervised epoch-tick thread. Must be healthy before any invocation.
    epoch_thread: EpochTickThread,
    /// Per-plugin-name LIVE component entries (trappable path). Each holds a
    /// compiled `Component` + host `Linker` + POOL_MIN live instances usable by
    /// `invoke_with_recovery`.
    live_modules: Mutex<Vec<LiveModuleEntry>>,
    /// Signalled, with `live_modules`, when a slot is filled again. One condvar
    /// serves every plugin, so it is always `notify_all`: a single wake-up could
    /// go to a caller of another plugin and be lost.
    slot_filled: Condvar,
    /// Counts calls that found every slot taken, so a unit test can tell that a
    /// caller is waiting without sleeping.
    #[cfg(test)]
    pub(crate) slot_waits: std::sync::atomic::AtomicUsize,
}

impl PluginPool {
    /// Initialise the pool: build the engine, start the epoch-tick thread, and
    /// prepare empty slot vectors.
    ///
    /// Call this at host startup, before the MCP server accepts any requests
    /// (R-0016-a: pool is ready before first invocation).
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let engine = build_engine()?;
        let epoch_thread = EpochTickThread::start(engine.clone());

        Ok(Self {
            engine,
            epoch_thread,
            live_modules: Mutex::new(Vec::new()),
            slot_filled: Condvar::new(),
            #[cfg(test)]
            slot_waits: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    /// Check the epoch-tick thread health state.
    ///
    /// Callers MUST check this before dispatching to a plugin (R-0007-h).
    pub fn epoch_health(&self) -> HealthState {
        self.epoch_thread.health_state()
    }

    /// Returns `true` iff the epoch-tick thread is healthy and plugin dispatch
    /// is safe.
    pub fn can_invoke(&self) -> bool {
        self.epoch_thread.is_healthy()
    }

    // -----------------------------------------------------------------------
    // R-0007-h test-only fault-injection seam (gated behind `test-hooks` feature)
    // -----------------------------------------------------------------------
    //
    // These hooks are NOT gated behind `#[cfg(test)]`: integration-test crates
    // link the library compiled WITHOUT `--test`, so cfg(test) items would be
    // invisible. Gated behind `#[cfg(feature = "test-hooks")]` — a non-default
    // cargo feature — so the default build and production binary cannot reach them.
    // Once Task 23 wires untrusted MCP dispatch into the same process, these
    // in-process-callable methods must not coexist with an untrusted path on the
    // default surface (task #1702, Warden condition 1).

    /// Test hook: degrade the pool's epoch-tick supervisor, simulating a thread death.
    ///
    /// Delegates to `EpochTickThread::inject_death_for_test()`, which stops the
    /// current tick thread, transitions health to `Degraded`, and clears the
    /// confirmed flag. Used by integration tests to drive the R-0007-h gate.
    ///
    /// The accessor on `PluginPool` mirrors the existing per-thread hook so tests
    /// hold a handle to the pool (not the inner thread) — the same object the
    /// MCP invoke path reads from.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn inject_epoch_death_for_test(&self) {
        self.epoch_thread.inject_death_for_test();
    }

    /// Poison the pool lock, as a panic under it would, so a unit test can show
    /// that a waiting call survives it. Needs a registered plugin.
    #[cfg(test)]
    pub(crate) fn poison_lock_for_test(&self) {
        let panicked = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
                    assert!(live.is_empty(), "seeded poison");
                })
                .join()
        });
        assert!(panicked.is_err() && self.live_modules.is_poisoned());
    }

    /// Returns a reference to the Wasmtime engine (for Task 23 component loading).
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Returns the fuel limit constant for configuring Stores.
    pub fn fuel_limit() -> u64 {
        FUEL_LIMIT
    }

    /// Returns the epoch deadline constant for configuring Stores.
    pub fn epoch_deadline() -> u64 {
        EPOCH_DEADLINE
    }

    // -----------------------------------------------------------------------
    // Task-22 live-module path (trappable instances + kill-and-replace)
    // -----------------------------------------------------------------------

    /// Register a compiled `component::Component` as a live, trappable plugin and
    /// populate `POOL_MAX` live instances (R-0016-a, R-0007-e/f, R-0016-b).
    ///
    /// Each live slot is a pre-instantiated `Store<HostState>` + `Plugin` world
    /// handle ready to run the typed `content` export. These slots are genuinely
    /// trappable: a resource-limit breach during a verb call kills the live
    /// instance and a fresh one is instantiated synchronously (R-0016-c).
    ///
    /// The host `Linker<HostState>` (host-fn imports + WASI trap-stubs) is built
    /// once per registered component and reused for every (re)instantiation.
    /// `grants` is what the plugin's SIGNED manifest grants; a component importing
    /// a host function outside it is refused before any instance is built
    /// (R-0003-b), and its verb list is what the MCP verb gate reads
    /// (`verified_verbs` / `is_verb_exposed`).
    ///
    /// Rejects duplicate registrations (same `plugin_name`) fail-closed via a
    /// two-phase guard: an early-out check is performed under a short-lived lock
    /// before instantiation (avoids wasting POOL_MAX slot builds in the common
    /// duplicate case), and an authoritative recheck is performed under the final
    /// push lock before the entry is committed. A concurrent duplicate that passes
    /// the early-out is rejected at the recheck; its locally-built slots are
    /// dropped (R-0016-a, no TOCTOU window).
    pub fn register_module(
        &self,
        plugin_name: &str,
        plugin_version: &str,
        component: &Component,
        grants: &VerifiedGrants,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Cheap early-out: reject obvious duplicates before the (possibly slow)
        // POOL_MAX instantiation loop. This check is an OPTIMIZATION — the
        // authoritative guard is the recheck performed under the final lock below.
        // Drops the lock before instantiation so the slow path does not hold it.
        {
            let live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
            if live.iter().any(|e| e.plugin_name == plugin_name) {
                return Err(Box::from(format!(
                    "plugin '{plugin_name}' is already registered"
                )));
            }
        }

        let component = Arc::new(component.clone());
        // Build the host Linker once for this component (host-fn imports wired,
        // remaining imports trap-stubbed). Reused for every slot (re)instantiation.
        let linker = Arc::new(component::build_linker(&self.engine, &component, grants)?);

        // Pre-instantiate POOL_MAX live slots. A failure to instantiate the
        // fixture is a registration error, surfaced to the caller (fail-closed).
        let mut slots: Vec<Option<LiveSlot>> = Vec::with_capacity(POOL_MAX);
        for _ in 0..POOL_MAX {
            let slot = self.instantiate_live_slot(&component, &linker)?;
            slots.push(Some(slot));
        }

        let mut live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
        // Authoritative recheck under the final lock — closes the TOCTOU window
        // between the early-out check and this push. A concurrent register_module
        // for the same name that passed the early-out is rejected here; the locally-
        // built `slots` Vec is dropped on return (the loser's instantiated work is
        // discarded, which is correct and intended).
        if live.iter().any(|e| e.plugin_name == plugin_name) {
            return Err(Box::from(format!(
                "plugin '{plugin_name}' is already registered"
            )));
        }
        live.push(LiveModuleEntry {
            plugin_name: plugin_name.to_owned(),
            plugin_version: plugin_version.to_owned(),
            component,
            linker,
            grants: grants.clone(),
            slots,
        });

        Ok(())
    }

    /// The verbs `plugin_name`'s signed manifest exposes, in manifest order.
    /// Empty when the plugin is not registered (fail closed: nothing advertised).
    pub fn verified_verbs(&self, plugin_name: &str) -> Vec<String> {
        let live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
        live.iter()
            .find(|e| e.plugin_name == plugin_name)
            .map(|e| e.grants.verbs().to_vec())
            .unwrap_or_default()
    }

    /// The MCP verb gate (R-0010-d): `true` iff `plugin_name` is registered and
    /// its signed manifest exposes `verb`. An unregistered plugin exposes nothing.
    pub fn is_verb_exposed(&self, plugin_name: &str, verb: &str) -> bool {
        let live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
        live.iter()
            .find(|e| e.plugin_name == plugin_name)
            .is_some_and(|e| e.grants.is_verb_allowed(verb))
    }

    /// The number of currently-populated live slots for `plugin_name`.
    ///
    /// Used to assert pool-size preservation across a kill-and-replace (R-0016-c):
    /// because the replacement is synchronous, the count is equal before and after
    /// a breaching invocation that returns an error.
    pub fn slot_count(&self, plugin_name: &str) -> usize {
        let live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
        live.iter()
            .find(|e| e.plugin_name == plugin_name)
            .map(|e| e.slots.iter().filter(|s| s.is_some()).count())
            .unwrap_or(0)
    }

    /// Instantiate a fresh live slot for `component` on this pool's engine using
    /// `linker` (R-0016-b component instantiation via the Linker).
    ///
    /// Builds a `Store<HostState>` whose data carries the shared fenced artifact
    /// store + the memory limiter (unbound to a workspace until the dispatch site
    /// sets it, R-0006-b), then instantiates the component world. The
    /// per-invocation budget is applied at invocation time and replaces the
    /// setup budget given here.
    ///
    /// Since wasmtime 46 instance setup runs as compiled code and is metered:
    /// a fuel-enabled store with no fuel traps `OutOfFuel` during
    /// instantiation. Setup is therefore bounded by the same policy ceilings
    /// as an invocation (`FUEL_LIMIT`, `EPOCH_DEADLINE`), not left unbounded.
    fn instantiate_live_slot(
        &self,
        component: &Component,
        linker: &Linker<HostState>,
    ) -> Result<LiveSlot, Box<dyn std::error::Error>> {
        let mut store = component::new_store(&self.engine);
        // INTERIM, no ruling: the setup budget is a placeholder pending the design
        // question filed as #4008. Bounded by tests/resource_limits.rs
        // (`register_module_bounds_a_looping_start_function`).
        store.set_fuel(FUEL_LIMIT)?;
        store.set_epoch_deadline(EPOCH_DEADLINE);
        let instance = component::instantiate(&mut store, component, linker)?;
        Ok(LiveSlot { store, instance })
    }

    /// Take the live instance out of the first populated slot for `plugin_name`
    /// for an invocation (R-0016-c kill-and-replace step 1), waiting up to
    /// [`SLOT_WAIT`] while none is populated.
    ///
    /// The slot is left EMPTY (`None`) — the caller runs the verb on the returned
    /// `LiveInvocation`, then calls `repopulate_slot` to instantiate a fresh
    /// instance back into the slot before returning to its own caller.
    ///
    /// Blocks the calling thread; never call it from an async worker thread.
    ///
    /// # Errors
    ///
    /// [`SlotUnavailable`]: `NotRegistered` at once. Otherwise, once a slot is
    /// free or the wait has run out, `SupervisorDegraded` if the epoch-tick
    /// supervisor is degraded by then, whether or not a slot is free, and `Busy`
    /// if it is healthy and no slot is.
    pub fn take_live_invocation(
        &self,
        plugin_name: &str,
    ) -> Result<LiveInvocation, SlotUnavailable> {
        let mut live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
        if !live.iter().any(|e| e.plugin_name == plugin_name) {
            return Err(SlotUnavailable::NotRegistered);
        }

        #[cfg(test)]
        if !has_free_slot(&live, plugin_name) {
            self.slot_waits
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }

        // The condition is tested under the lock and the wait releases the lock
        // atomically, so a slot filled in between cannot be missed. Not
        // `wait_timeout_while`: on a poisoned mutex it returns at the first
        // wake-up without testing the condition again.
        let deadline = Instant::now() + SLOT_WAIT;
        while !has_free_slot(&live, plugin_name) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            live = self
                .slot_filled
                .wait_timeout(live, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }

        let entry = live
            .iter_mut()
            .find(|e| e.plugin_name == plugin_name)
            .ok_or(SlotUnavailable::NotRegistered)?;
        // Before the slot lookup: a dead supervisor with every slot held must
        // read as degraded, not busy (R-0007-h).
        if !self.can_invoke() {
            return Err(SlotUnavailable::SupervisorDegraded);
        }
        // A slot filled just as the wait ran out is still taken: the slots, not
        // the deadline, decide.
        let slot_index = entry
            .slots
            .iter()
            .position(Option::is_some)
            .ok_or(SlotUnavailable::Busy)?;
        let live_slot = entry
            .slots
            .get_mut(slot_index)
            .and_then(Option::take)
            .ok_or(SlotUnavailable::Busy)?;

        Ok(LiveInvocation {
            store: live_slot.store,
            instance: live_slot.instance,
            plugin_id: entry.plugin_name.clone(),
            plugin_version: entry.plugin_version.clone(),
            slot_index,
        })
    }

    /// Instantiate a fresh live instance back into `slot_index` for `plugin_name`
    /// (R-0016-c kill-and-replace step 2 — synchronous replacement).
    ///
    /// Called after a verb invocation (whether it trapped or returned) to restore
    /// the slot to a live, ready state. The old (possibly trapped) store was moved
    /// into the `LiveInvocation` and is dropped by the caller — this method creates
    /// its replacement so the pool size is preserved.
    ///
    /// Fail-closed: if re-instantiation fails (it should not for a component that
    /// already instantiated at registration), the slot is left empty and the
    /// failure is logged; the pool does not panic.
    pub fn repopulate_slot(&self, plugin_name: &str, slot_index: usize) {
        // Resolve the component + linker under the lock, then instantiate, then
        // store back. Cloning the Arcs releases the lock before instantiation.
        let (component, linker) = {
            let live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
            match live.iter().find(|e| e.plugin_name == plugin_name) {
                Some(entry) => (Arc::clone(&entry.component), Arc::clone(&entry.linker)),
                None => return,
            }
        };

        let fresh = match self.instantiate_live_slot(&component, &linker) {
            Ok(slot) => slot,
            Err(e) => {
                tracing::error!(
                    event = "plugin_slot_replacement_failed",
                    plugin_id = %plugin_name,
                    error = %e,
                    "failed to re-instantiate plugin slot after kill — slot left empty (fail-closed)"
                );
                return;
            }
        };

        let mut live = self.live_modules.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = live.iter_mut().find(|e| e.plugin_name == plugin_name)
            && let Some(slot) = entry.slots.get_mut(slot_index)
        {
            *slot = Some(fresh);
            self.slot_filled.notify_all();
        }
    }
}
