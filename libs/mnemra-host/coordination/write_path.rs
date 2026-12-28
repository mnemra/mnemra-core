//! The privileged coordination-write seam and its transaction handle.
//!
//! Decision hidden: **the end-to-end shape of a guaranteed coordination
//! operation.** [`PgCoordinationStore`] owns the timeout bound, the
//! per-session serialization, the attachment renewal, the outbox-audit flush,
//! and the fail-closed [`Unavailable`] mapping; the caller's body owns only
//! the state transition and audit staging. The scoped-closure shape (the body
//! runs on a machinery-owned txn) is what lets a single
//! `tokio::time::timeout` cancel the whole operation — pool acquire included —
//! in green; a two-call begin/commit API could not enforce that end-to-end
//! bound.
//!
//! **Status (Task 3 sub-run c-green):** the guarantees are filled.
//! `run_write` and `run_read` (`claim list`) share one path, which wraps
//! `{ begin → session lock → body → renew attachment → flush audit → commit }`
//! in one `tokio::time::timeout(write_timeout, …)` (pool-acquire and the lock
//! wait included in the bound, R-0074-b); a `Commit` body's staged audit rows
//! are flushed into the `coordination_audit` outbox on the SAME txn before the
//! one COMMIT (R-0075-c emit-guarantee — a flush failure rolls the whole txn
//! back); a `Refuse` rolls back with no renewal and no audit; a body
//! [`StorageFailure`] or an elapsed bound surfaces as a structured
//! [`Unavailable`], never silent (R-0074-a).
//! Every outcome (commit, refusal, unavailable) emits one op-log entry
//! (R-0075-a) via [`log_outcome`], carrying the acting coordination actor
//! (via [`CoordinationTxn::record_acting_actor`], additive seam,
//! maintainer-adjudicated per the decision brief cited on `log_outcome`) when
//! the body resolved one, alongside the retained `token_id` context field.

use std::error::Error;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool, Postgres};
use uuid::Uuid;

use crate::auth::workspace_ctx::WorkspaceCtx;
use crate::coordination::COORDINATION_TARGET;
use crate::coordination::CoordinationConfig;
use crate::coordination::CoordinationOp;
use crate::coordination::audit::AuditRecord;

/// A boxed, `Send` future borrowing for `'a` — the return shape of a `run_write`
/// body. Defined locally so the seam needs no `futures` dependency.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Outcome of a coordination write body.
#[derive(Debug, Clone, PartialEq)]
pub enum WriteResult<T> {
    /// State transition + staged audit committed atomically.
    Commit(T),
    /// A structured refusal (R-0065-c etc.): rolled back, op-logged, no audit.
    Refuse(Refusal),
}

/// The closed refusal grammar (spec §API Contract). A refusal is a completed,
/// understood operation the substrate declined — DISTINCT from [`Unavailable`]
/// (a write that could not be verified). Closed by design: an out-of-enum code
/// is a spec amendment, so this enum is intentionally NOT `#[non_exhaustive]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The resource has a live holder — carries the holder + expiry (the
    /// workspace-visible facts, C8 read default; R-0065-c).
    ResourceHeld {
        holder_actor_id: Uuid,
        expires_at: DateTime<Utc>,
    },
    /// `renew`/`release` by a non-holder (R-0065-d).
    NotHolder,
    /// `takeover` against a still-live lease (R-0066-a).
    NotExpired,
    /// No matching live lease (expired/released/never-existed; R-0065-d).
    LeaseNotFound,
    /// `acquire` duration above the policy maximum, or zero/negative (R-0065-d).
    InvalidDuration,
    /// Malformed / out-of-family resource identifier.
    InvalidResource,
    /// The reserved `actor:` family, barred from every `claim` action (R-0067-c).
    ReservedFamily,
    /// The session holds no live attachment (R-0064-e).
    NotAttached,
    /// Attach to an actor that already has a live attachment (R-0064-c).
    ActorLiveAttached,
    /// A re-`poll` with a different `role_instance` than the session bound to
    /// (R-0064-e).
    AttachmentMismatch,
    /// Attach resolved a `human`/`system` actor row (R-0064-c).
    WrongActorType,
    /// The `role_instance` failed the one host-registered identifier rule
    /// (R-0064-a).
    InvalidRoleInstance,
    /// `ack`/`disposition` by a caller who is not the message's addressee
    /// (R-0069-b).
    NotAddressee,
    /// A message state transition out of order (R-0068/-0069).
    InvalidTransition,
    /// A `disposition` value outside the closed set (R-0069).
    InvalidDisposition,
    /// A `send` payload violated its named type + schema-version (R-0070-b).
    SchemaViolation,
    /// A `send` naming an unknown message type / version (R-0070-b).
    UnknownType,
    /// `ack`/`disposition` naming a message id that does not exist (R-0069).
    MessageNotFound,
}

impl Refusal {
    /// The closed, machine-readable reason code — spec §API Contract's
    /// `reason_code` enum, verbatim. Carried on every refusal's op-log entry
    /// (R-0075-a) and intended to double as the client-facing response code.
    pub fn reason_code(&self) -> &'static str {
        match self {
            Refusal::ResourceHeld { .. } => "resource_held",
            Refusal::NotHolder => "not_holder",
            Refusal::NotExpired => "not_expired",
            Refusal::LeaseNotFound => "lease_not_found",
            Refusal::InvalidDuration => "invalid_duration",
            Refusal::InvalidResource => "invalid_resource",
            Refusal::ReservedFamily => "reserved_family",
            Refusal::NotAttached => "not_attached",
            Refusal::ActorLiveAttached => "actor_live_attached",
            Refusal::AttachmentMismatch => "attachment_mismatch",
            Refusal::WrongActorType => "wrong_actor_type",
            Refusal::InvalidRoleInstance => "invalid_role_instance",
            Refusal::NotAddressee => "not_addressee",
            Refusal::InvalidTransition => "invalid_transition",
            Refusal::InvalidDisposition => "invalid_disposition",
            Refusal::SchemaViolation => "schema_violation",
            Refusal::UnknownType => "unknown_type",
            Refusal::MessageNotFound => "message_not_found",
        }
    }
}

/// The structured "cannot verify the write" state (R-0074-b) — DISTINCT from a
/// [`Refusal`]. The client surfaces it as a stop (R-0074-a): never
/// empty-success, never silent retry.
#[derive(Debug)]
pub enum Unavailable {
    /// The end-to-end write bound elapsed (pool acquire included), or the
    /// server ended a lock wait first (`lock_timeout`, SQLSTATE 55P03).
    Timeout { op: CoordinationOp, bound: Duration },
    /// A storage acquire / begin / commit failure.
    Store(Box<dyn Error + Send + Sync>),
}

impl Unavailable {
    /// A lock wait the server ended (`lock_timeout`, SQLSTATE 55P03) is the
    /// write bound elapsing, so it surfaces as [`Unavailable::Timeout`].
    fn lock_timeout_as_timeout(self, op: CoordinationOp, bound: Duration) -> Self {
        let Unavailable::Store(error) = self else {
            return self;
        };
        let mut cause: Option<&(dyn Error + 'static)> = Some(error.as_ref());
        while let Some(current) = cause {
            let code = current
                .downcast_ref::<sqlx::Error>()
                .and_then(sqlx::Error::as_database_error)
                .and_then(|db| db.code());
            if code.as_deref() == Some("55P03") {
                return Unavailable::Timeout { op, bound };
            }
            cause = current.source();
        }
        Unavailable::Store(error)
    }
}

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unavailable::Timeout { op, bound } => write!(
                f,
                "coordination write unavailable: {op:?} exceeded the {bound:?} end-to-end bound"
            ),
            Unavailable::Store(e) => {
                write!(f, "coordination write unavailable: storage failure: {e}")
            }
        }
    }
}

impl Error for Unavailable {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Unavailable::Timeout { .. } => None,
            Unavailable::Store(e) => Some(e.as_ref()),
        }
    }
}

/// Body-internal storage error. The machinery maps it to [`Unavailable::Store`]
/// (to [`Unavailable::Timeout`] where the cause is a lock wait the server
/// ended, SQLSTATE 55P03), keeping it DISTINCT from [`Refusal`] so a body cannot
/// launder a real storage failure as a refusal (or vice-versa).
#[derive(Debug)]
pub struct StorageFailure(pub Box<dyn Error + Send + Sync>);

/// Fault injected on the coordination write path (test seam, R-0074-b/R-0075-c).
///
/// Sibling to the startup [`crate::InjectedFailure`] (the startup enum's
/// contract is boundary-specific; these fire on the write path).
/// `test-hooks`-gated so the seam is unreachable in the default build;
/// `tests/no_test_seams.rs` is extended to assert the check-sites do not compile
/// in (sub-run c).
///
/// **Skeleton status:** the variants exist so the red tests can name them, but
/// the machinery does NOT consult `injected_fault` yet (check-sites are green
/// work, sub-run c) — injecting a fault has no effect, so the fault-injection
/// tests fail by design.
#[cfg(feature = "test-hooks")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinationFault {
    /// Force the outbox audit flush to fail (R-0075-c): green rolls the whole
    /// txn back → the state transition is provably absent on recovery.
    AuditEmitFail,
    /// Force the store acquire/begin to fail (R-0074): green returns
    /// [`Unavailable::Store`] within the bound.
    StoreUnavailable,
}

/// The privileged coordination-write seam. V0 realization: Postgres-coupled.
//
// off-default: Postgres-coupled coordination seam for V0; a second-engine
// abstraction lands here. The K/V `Storage` trait cannot express a
// uniqueness-constrained lease insert or the outbox composition, so this seam
// operates on a concrete `sqlx::Transaction<Postgres>` (follows the merged
// Task-2 precedent — leases/messages are raw Postgres DDL in schema/init.rs).
// This is NOT an abstract coordination-store trait; the coupling is deliberate
// and tripwired — when a second engine arrives, the abstraction lands at THIS
// seam. (Named in the deviation report.)
pub struct PgCoordinationStore {
    pool: Arc<PgPool>,
    /// End-to-end write bound (config-set, not a const — two-tier config lock +
    /// CI-speed AC testability). The `tokio::time::timeout` bound around the
    /// whole of [`Self::run_in_txn`]'s transaction (R-0074-b).
    write_timeout: Duration,
    /// Attachment idle-expiry TTL (R-0064-d): every committed operation moves
    /// the acting session's attachment expiry to at least this far past the
    /// store clock.
    attachment_ttl: Duration,
    /// Injected write-path fault (test seam), consulted by the fault
    /// check-sites in [`Self::run_in_txn`].
    #[cfg(feature = "test-hooks")]
    injected_fault: Option<CoordinationFault>,
}

/// One workspace-visible live lease, as surfaced in a `poll` response's
/// `live_leases` listing (R-0072-a, spec §API Contract lease object). Read
/// post-commit by [`PgCoordinationStore::live_leases_for_workspace`] and
/// rendered into the documented `{ lease_id, resource, holder, acquired_at,
/// expires_at }` shape by the session plane. The reserved `actor:`-family
/// attachment rows are excluded at the query (R-0067-c), so this type only ever
/// carries a genuine (non-attachment) resource lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LiveLeaseRow {
    /// The lease row id.
    pub lease_id: Uuid,
    /// The (non-`actor:`-family) resource under hold.
    pub resource: String,
    /// The holding actor's id.
    pub holder_actor_id: Uuid,
    /// The holding actor's role-instance (the `actors.name`).
    pub holder_role_instance: String,
    /// When the lease was acquired.
    pub acquired_at: DateTime<Utc>,
    /// When the lease expires (live means `now() < expires_at`).
    pub expires_at: DateTime<Utc>,
}

/// The raw column tuple read by
/// [`PgCoordinationStore::live_leases_for_workspace`] before mapping into a
/// [`LiveLeaseRow`]: `(lease_id, resource, holder_actor_id,
/// holder_role_instance, acquired_at, expires_at)`. Aliased to satisfy
/// `clippy::type_complexity` at the query site.
type LiveLeaseColumns = (Uuid, String, Uuid, String, DateTime<Utc>, DateTime<Utc>);

/// Escape the LIKE metacharacters (`%`, `_`) and the escape character itself
/// (`\`) in a caller-supplied string, so it matches only as a LITERAL
/// substring once bound ahead of a `%`-suffixed `LIKE ... ESCAPE '\'`
/// pattern (b2 review L-1) — used by [`PgCoordinationStore::list_leases`] for
/// both its `family` and `resource_prefix` filters, each documented as a
/// literal-prefix string. Without this, a caller's own `%`/`_` acted as a SQL
/// wildcard rather than a literal character, contradicting that contract (no
/// security impact either way: the `actor:`-exclusion and workspace scope in
/// `list_leases`'s query stay literal/unconditional regardless of this
/// escaping).
fn escape_like_literal(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '\\' || ch == '%' || ch == '_' {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

impl PgCoordinationStore {
    /// Construct a store over `pool` with the end-to-end write bound
    /// `write_timeout` (default 10 s; §Numeric calibrations). The attachment
    /// TTL is the [`CoordinationConfig`] default until
    /// [`Self::with_attachment_ttl`] overrides it.
    pub fn new(pool: Arc<PgPool>, write_timeout: Duration) -> Self {
        PgCoordinationStore {
            pool,
            write_timeout,
            attachment_ttl: CoordinationConfig::default().attachment_ttl,
            #[cfg(feature = "test-hooks")]
            injected_fault: None,
        }
    }

    /// Set the configured attachment TTL that renewal extends to.
    pub(crate) fn with_attachment_ttl(mut self, attachment_ttl: Duration) -> Self {
        self.attachment_ttl = attachment_ttl;
        self
    }

    /// Read the workspace's live, non-`actor:`-family leases for a `poll`
    /// response's `live_leases` listing (R-0072-a / R-0067-c / R-0076-b).
    ///
    /// This is the delivery-half READ, run after the bind write commits — not a
    /// privileged write, so it needs neither the outbox nor the end-to-end write
    /// bound; it goes direct to the pool. Scope is the machinery-authoritative
    /// `ctx.workspace_id()` (never caller input — R-0076-b, the cross-tenant
    /// leak surface); "live" is non-terminal AND unexpired at the store clock
    /// (`now() < expires_at`); the reserved `actor:` attachment family is
    /// excluded so the attachment-as-lease realization stays invisible on the
    /// tool surface (R-0067-c). A read failure surfaces as [`Unavailable::Store`]
    /// — fail-closed, consistent with the write path (R-0074-a).
    pub(crate) async fn live_leases_for_workspace(
        &self,
        ctx: &WorkspaceCtx,
    ) -> Result<Vec<LiveLeaseRow>, Unavailable> {
        let rows: Vec<LiveLeaseColumns> = sqlx::query_as(
            "SELECT l.id, l.resource, l.holder_actor_id, a.name, l.acquired_at, l.expires_at
                   FROM leases l
                   JOIN actors a
                     ON a.id = l.holder_actor_id
                    AND a.workspace_id = l.workspace_id
                  WHERE l.workspace_id = $1
                    AND l.terminal_state IS NULL
                    AND l.expires_at > now()
                    AND l.resource NOT LIKE 'actor:%'
                  ORDER BY l.acquired_at, l.id",
        )
        .bind(ctx.workspace_id())
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(|e| Unavailable::Store(Box::new(e)))?;

        Ok(rows
            .into_iter()
            .map(
                |(
                    lease_id,
                    resource,
                    holder_actor_id,
                    holder_role_instance,
                    acquired_at,
                    expires_at,
                )| {
                    LiveLeaseRow {
                        lease_id,
                        resource,
                        holder_actor_id,
                        holder_role_instance,
                        acquired_at,
                        expires_at,
                    }
                },
            )
            .collect())
    }

    /// Read the workspace's live, non-`actor:`-family leases for `claim list`
    /// (R-0073-a/R-0067-c), with optional `family`/`resource_prefix` filters
    /// (§API Contract `list`) — a sibling to
    /// [`Self::live_leases_for_workspace`] (the `poll` path's zero-arg
    /// reader, kept untouched so `list`'s filters never ripple into `poll`).
    ///
    /// `family` matches leases whose `resource` starts with `"<family>:"`;
    /// `resource_prefix` matches leases whose `resource` starts with the
    /// literal prefix string. Either or both `None` means no filter on that
    /// axis. An unrecognized `family` string (outside the closed
    /// [`crate::coordination::resource_id::Family`] set) is not specially
    /// rejected here — it simply matches no `resource` and returns an empty
    /// list (dogfooder-default: spec-silent choice, revisit-trigger a real
    /// external consumer surfacing a need for `invalid_resource` on an
    /// unknown filter value; see this dispatch's completion report). The
    /// reserved `actor` family is barred by the CALLER before this is ever
    /// invoked (`family == "actor"` refuses `reserved_family`, R-0067-c) —
    /// this reader's own `resource NOT LIKE 'actor:%'` exclusion is a second,
    /// unconditional backstop so no `actor:` row can surface here regardless
    /// of caller ordering.
    ///
    /// Both filters are escaped via [`escape_like_literal`] before binding
    /// (b2 review L-1) so the "literal-prefix" contract above actually holds
    /// — a caller's own `%`/`_` no longer acts as a SQL wildcard. `family`
    /// still resolves to "matches no resource" for any unrecognized string
    /// (the dogfooder-default two sentences up): escaping only strips a raw
    /// value's ability to act as a wildcard, it does not validate the value
    /// against [`crate::coordination::resource_id::Family`]'s closed set —
    /// deliberately: that `Family` enum's constructor (`Family::parse`, in
    /// `resource_id.rs`) is module-private, and resolving through it would
    /// require widening that visibility in a file outside this fix's
    /// `touch_scope`. Escaping both filters uniformly reaches the same
    /// end state (no metacharacter can widen a match) without that
    /// cross-file change; a literal, non-metacharacter `family` string that
    /// isn't one of the four known tokens still matches zero rows because no
    /// such `resource` prefix exists in the table — unchanged from before
    /// this fix.
    pub(crate) async fn list_leases(
        tx: &mut CoordinationTxn,
        family: Option<&str>,
        resource_prefix: Option<&str>,
    ) -> Result<Vec<LiveLeaseRow>, StorageFailure> {
        // Literal-prefix escaping (b2 review L-1): both filters are
        // documented as literal-prefix strings, but the raw caller value was
        // bound directly ahead of a `%`-suffixed LIKE pattern — a `%`/`_` in
        // the caller's own string acted as a SQL wildcard, contradicting
        // that contract (no security impact: the `actor:`-exclusion and
        // workspace scope above stay literal/unconditional regardless).
        // Escaping here + `ESCAPE '\'` below restores the literal-prefix
        // semantics for both `family` and `resource_prefix` while keeping
        // each value a bound parameter (never interpolated).
        let family_escaped = family.map(escape_like_literal);
        let resource_prefix_escaped = resource_prefix.map(escape_like_literal);

        let rows: Vec<LiveLeaseColumns> = sqlx::query_as(
            "SELECT l.id, l.resource, l.holder_actor_id, a.name, l.acquired_at, l.expires_at
                   FROM leases l
                   JOIN actors a
                     ON a.id = l.holder_actor_id
                    AND a.workspace_id = l.workspace_id
                  WHERE l.workspace_id = $1
                    AND l.terminal_state IS NULL
                    AND l.expires_at > now()
                    AND l.resource NOT LIKE 'actor:%'
                    AND ($2::text IS NULL OR l.resource LIKE $2::text || ':%' ESCAPE '\\')
                    AND ($3::text IS NULL OR l.resource LIKE $3::text || '%' ESCAPE '\\')
                  ORDER BY l.acquired_at, l.id",
        )
        .bind(tx.workspace_id())
        .bind(family_escaped)
        .bind(resource_prefix_escaped)
        .fetch_all(tx.conn())
        .await
        .map_err(|e| StorageFailure(Box::new(e)))?;

        Ok(rows
            .into_iter()
            .map(
                |(
                    lease_id,
                    resource,
                    holder_actor_id,
                    holder_role_instance,
                    acquired_at,
                    expires_at,
                )| {
                    LiveLeaseRow {
                        lease_id,
                        resource,
                        holder_actor_id,
                        holder_role_instance,
                        acquired_at,
                        expires_at,
                    }
                },
            )
            .collect())
    }

    /// Inject a coordination fault (test seam). Mirrors
    /// [`crate::RunConfig::with_injected_failure`].
    #[cfg(feature = "test-hooks")]
    pub fn with_injected_fault(mut self, fault: CoordinationFault) -> Self {
        self.injected_fault = Some(fault);
        self
    }

    /// Run a privileged coordination write end-to-end.
    ///
    /// `op` names the operation (op-log + timeout label). `body` performs the
    /// state transition on the handed-in txn and returns a [`WriteResult`],
    /// staging any audit rows via [`CoordinationTxn::stage_audit`].
    ///
    /// Shape: `{ begin → session lock → body → renew attachment → flush staged
    /// audit → commit }` ([`Self::run_in_txn`]), the whole
    /// thing wrapped in one `tokio::time::timeout(self.write_timeout, …)` —
    /// pool-acquire (`begin`) is INSIDE the bound, so the coordination path's
    /// own timeout dominates a slow/unreachable storage pool rather than
    /// inheriting the pool's own (possibly much longer) acquire timeout
    /// (R-0074-b). Outcomes:
    /// - `Commit`: the calling session's live attachment is renewed on the
    ///   SAME txn (R-0064-d; see
    ///   [`CoordinationTxn::renew_session_attachment`]), staged audit flushed
    ///   into the `coordination_audit` outbox
    ///   on the SAME txn, then ONE commit (R-0075-c outbox composition). A
    ///   flush failure (real, or the injected `AuditEmitFail` fault) means the
    ///   txn is never committed — it rolls back on drop, so the state
    ///   transition and the audit are both absent (the emit-guarantee).
    /// - `Refuse`: rolled back (txn drop), no audit — a refusal is a
    ///   completed, understood decision, distinct from [`Unavailable`].
    /// - A body [`StorageFailure`], a `begin`/commit/flush storage error, the
    ///   injected `StoreUnavailable` fault (short-circuits before `begin` —
    ///   nothing is ever committed), or an elapsed bound: surfaces as a
    ///   structured [`Unavailable`], never silent (R-0074-a). An elapsed bound,
    ///   or a lock wait the server ended (`lock_timeout`, SQLSTATE 55P03), is
    ///   `Unavailable::Timeout`; every other path maps to `Unavailable::Store`.
    ///
    /// Every outcome (commit, refusal, unavailable) emits one op-log entry via
    /// [`log_outcome`] before returning (R-0075-a, refusals included).
    pub async fn run_write<T, F>(
        &self,
        ctx: &WorkspaceCtx,
        op: CoordinationOp,
        body: F,
    ) -> Result<WriteResult<T>, Unavailable>
    where
        F: for<'t> FnOnce(
            &'t mut CoordinationTxn,
        ) -> BoxFuture<'t, Result<WriteResult<T>, StorageFailure>>,
    {
        let (result, acting_actor) = self.run_in_txn(ctx, op, body).await;
        log_outcome(op, ctx.workspace_id(), ctx.token_id, acting_actor, &result);
        result
    }

    /// As [`Self::run_write`] for an operation with no state transition of its
    /// own (`claim list`): the same transaction, bound and attachment renewal,
    /// op-logged as a read.
    pub(crate) async fn run_read<T, F>(
        &self,
        ctx: &WorkspaceCtx,
        op: CoordinationOp,
        body: F,
    ) -> Result<WriteResult<T>, Unavailable>
    where
        F: for<'t> FnOnce(
            &'t mut CoordinationTxn,
        ) -> BoxFuture<'t, Result<WriteResult<T>, StorageFailure>>,
    {
        let (result, acting_actor) = self.run_in_txn(ctx, op, body).await;
        log_read_outcome(op, ctx.workspace_id(), ctx.token_id, acting_actor, &result);
        result
    }

    /// The one path every transactional coordination operation commits through,
    /// so no action can skip the attachment renewal. Returns the outcome and
    /// the acting actor the body recorded; the caller op-logs it.
    async fn run_in_txn<T, F>(
        &self,
        ctx: &WorkspaceCtx,
        op: CoordinationOp,
        body: F,
    ) -> (Result<WriteResult<T>, Unavailable>, Option<Uuid>)
    where
        F: for<'t> FnOnce(
            &'t mut CoordinationTxn,
        ) -> BoxFuture<'t, Result<WriteResult<T>, StorageFailure>>,
    {
        let workspace_id = ctx.workspace_id();
        // The V0 session identity is the calling token's id.
        let session_id = ctx.token_id;
        let attachment_ttl = self.attachment_ttl;
        // Below the end-to-end bound, so the server ends a lock wait before the
        // client gives up on it (see `lock_session`).
        let lock_timeout = self.write_timeout * 4 / 5;

        // Fault check-site: force the store unavailable BEFORE any txn begins
        // — nothing is ever committed, no audit row lands. Mirrors the
        // `RunConfig`/`InjectedFailure` check-site style in `mnemra_host.rs`
        // (an early-return `Box<dyn Error + Send + Sync>` built from a `&str`,
        // gated identically to the seam it consults).
        #[cfg(feature = "test-hooks")]
        if self.injected_fault == Some(CoordinationFault::StoreUnavailable) {
            let injected: Box<dyn Error + Send + Sync> =
                "test-hooks: injected coordination store-unavailable fault \
                 (CoordinationFault::StoreUnavailable) — no txn was opened"
                    .into();
            // No `tx` was ever opened here — nothing for a body to have
            // recorded an actor into.
            return (Err(Unavailable::Store(injected)), None);
        }

        #[cfg(feature = "test-hooks")]
        let audit_fail_injected = self.injected_fault == Some(CoordinationFault::AuditEmitFail);

        // Alongside the write's Result, the wrapped future also surfaces the
        // acting actor the body recorded via `CoordinationTxn::record_acting_actor`
        // (R-0075-a) — read back from `tx` after the body returns, before `tx`
        // is (possibly) partially consumed by `flush_staged_audit`/`commit`.
        // `None` when the body never recorded one (pre-resolution refusal) OR
        // when the bound elapsed / the store was unavailable before `begin`
        // ever produced a `tx` to record into.
        let attempt = tokio::time::timeout(self.write_timeout, async move {
            // The session lock followed by a plain read is only sound where
            // each statement takes a fresh snapshot, so the level is stated
            // here and not left to the server's default.
            let mut tx = match self
                .pool
                .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                .await
            {
                Ok(txn) => CoordinationTxn {
                    txn,
                    workspace_id,
                    staged_audit: Vec::new(),
                    acting_actor: None,
                },
                Err(e) => return (Err(Unavailable::Store(Box::new(e))), None),
            };

            if let Err(e) = CoordinationTxn::lock_session(&mut tx, session_id, lock_timeout).await {
                return (Err(Unavailable::Store(Box::new(e))), None);
            }

            match body(&mut tx).await {
                Ok(WriteResult::Commit(value)) => {
                    let acting_actor = tx.acting_actor;
                    // Fault check-site: force the outbox flush to fail — the
                    // whole txn (state transition included) rolls back on
                    // drop, never flushed, never committed (R-0075-c
                    // emit-guarantee).
                    #[cfg(feature = "test-hooks")]
                    if audit_fail_injected {
                        let injected: Box<dyn Error + Send + Sync> =
                            "test-hooks: injected coordination audit-emit failure \
                             (CoordinationFault::AuditEmitFail) — outbox flush forced \
                             to fail, whole txn rolled back"
                                .into();
                        return (Err(Unavailable::Store(injected)), acting_actor);
                    }
                    if let Err(e) = CoordinationTxn::renew_session_attachment(
                        &mut tx,
                        session_id,
                        attachment_ttl,
                    )
                    .await
                    {
                        return (Err(Unavailable::Store(Box::new(e))), acting_actor);
                    }
                    match tx.flush_staged_audit().await {
                        Ok(_flushed) => match tx.txn.commit().await {
                            Ok(()) => (Ok(WriteResult::Commit(value)), acting_actor),
                            Err(e) => (Err(Unavailable::Store(Box::new(e))), acting_actor),
                        },
                        // Flush failed: DO NOT commit. `tx` drops here — the
                        // txn rolls back, taking the state transition with it.
                        Err(e) => (Err(Unavailable::Store(Box::new(e))), acting_actor),
                    }
                }
                // A refusal is a completed, understood decision the substrate
                // declined — rollback (implicit txn drop), no audit (refusals
                // are not in the R-0075-b privileged subset), NOT
                // `Unavailable`. Still surfaces `acting_actor` if the body
                // resolved one before refusing (R-0075-a: refusals logged).
                Ok(WriteResult::Refuse(refusal)) => {
                    (Ok(WriteResult::Refuse(refusal)), tx.acting_actor)
                }
                // A body storage failure maps to `Unavailable::Store`, or
                // below to `Timeout` for a lock wait the server ended (55P03)
                // — rollback (implicit txn drop).
                Err(failure) => (Err(Unavailable::Store(failure.0)), tx.acting_actor),
            }
        })
        .await;

        match attempt {
            Ok((result, acting_actor)) => (
                result.map_err(|u| u.lock_timeout_as_timeout(op, self.write_timeout)),
                acting_actor,
            ),
            // The end-to-end bound elapsed (pool-acquire included, since
            // `begin` runs inside the wrapped future) — the coordination
            // path's own timeout, never the storage pool's. The whole
            // in-flight future (any `tx` it held) was cancelled, so whatever
            // the body may have recorded is unrecoverable — `None` is the
            // honest attribution here.
            Err(_elapsed) => (
                Err(Unavailable::Timeout {
                    op,
                    bound: self.write_timeout,
                }),
                None,
            ),
        }
    }
}

/// Op-log emission (R-0075-a): every coordination operation — including every
/// refusal — emits one structured event on the [`COORDINATION_TARGET`] stream
/// carrying `op`, `workspace_id`, `token_id`, `actor_id`, `outcome`, and (for
/// refusals and unavailability) a machine-readable `reason_code`. The event's
/// timestamp rides the subscriber layer, per the rest of this crate's
/// `tracing` call sites (P-0011 facade; no manual timestamp field).
///
/// `token_id` is the calling admin token's id ([`WorkspaceCtx::token_id`]) —
/// the session/token context, retained on every entry regardless of actor
/// resolution. `actor_id` is the **acting coordination actor**
/// (maintainer-adjudicated R-0075-a reading, decision brief
/// `brain/projects/mnemra/2026-07-12-r0075a-oplog-actor-attribution-decision.md`):
/// an `Option<Uuid>`, `Some` when the body recorded one via
/// [`CoordinationTxn::record_acting_actor`] before this call, `None` when it
/// did not (a body often MINTS the coordination-specific actor mid-write,
/// e.g. registration, so that identity cannot be known before the body runs
/// — and a pre-resolution refusal never resolves one at all). Per-actor
/// attribution for the R-0075-b privileged subset ALSO rides the
/// [`AuditRecord`] staged via [`CoordinationTxn::stage_audit`] — a DIFFERENT,
/// narrower mechanism (privileged writes only, in-txn outbox) from this
/// op-log (every operation, fire-and-forget after the txn resolves, R-0075-a
/// vs R-0075-b/-c).
///
/// Every call site below uses a static string literal as the `tracing`
/// message and carries all dynamic content as separate `field = value`
/// arguments (R-0075-e log-field hygiene) — never `format!`/positional
/// interpolation of payload or error content into the message text.
fn log_outcome<T>(
    op: CoordinationOp,
    workspace_id: Uuid,
    token_id: Uuid,
    acting_actor: Option<Uuid>,
    result: &Result<WriteResult<T>, Unavailable>,
) {
    match result {
        Ok(WriteResult::Commit(_)) => {
            tracing::info!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "commit",
                "coordination write committed"
            );
        }
        Ok(WriteResult::Refuse(refusal)) => {
            tracing::info!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "refused",
                reason_code = refusal.reason_code(),
                "coordination write refused"
            );
        }
        Err(Unavailable::Timeout { bound, .. }) => {
            tracing::warn!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "unavailable",
                reason_code = "timeout",
                bound = ?bound,
                "coordination write unavailable: end-to-end bound elapsed"
            );
        }
        Err(Unavailable::Store(e)) => {
            tracing::warn!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "unavailable",
                reason_code = "store",
                error = %e,
                "coordination write unavailable: storage failure"
            );
        }
    }
}

/// Op-log emission for a coordination READ
/// ([`PgCoordinationStore::run_read`], R-0075-a) — `claim list` is the first
/// consumer.
///
/// Same structured fields and [`COORDINATION_TARGET`] stream as
/// [`log_outcome`], with read-appropriate message text ("coordination read …",
/// never "coordination write …"). The acceptance tests assert `op=ClaimList`
/// co-occurring with `actor_id`/`reason_code` on the same line, never the
/// message text.
fn log_read_outcome<T>(
    op: CoordinationOp,
    workspace_id: Uuid,
    token_id: Uuid,
    acting_actor: Option<Uuid>,
    result: &Result<WriteResult<T>, Unavailable>,
) {
    match result {
        Ok(WriteResult::Commit(_)) => {
            tracing::info!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "commit",
                "coordination read completed"
            );
        }
        Ok(WriteResult::Refuse(refusal)) => {
            tracing::info!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "refused",
                reason_code = refusal.reason_code(),
                "coordination read refused"
            );
        }
        Err(Unavailable::Timeout { bound, .. }) => {
            tracing::warn!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "unavailable",
                reason_code = "timeout",
                bound = ?bound,
                "coordination read unavailable: end-to-end bound elapsed"
            );
        }
        Err(Unavailable::Store(e)) => {
            tracing::warn!(
                target: COORDINATION_TARGET,
                op = ?op,
                workspace_id = %workspace_id,
                token_id = %token_id,
                actor_id = ?acting_actor,
                outcome = "unavailable",
                reason_code = "store",
                error = %e,
                "coordination read unavailable: storage failure"
            );
        }
    }
}

/// The transaction handle a [`PgCoordinationStore::run_write`] body writes
/// through. Owns the live Postgres txn; audit rows staged here are flushed by
/// the machinery inside the commit txn (green) and discarded on rollback.
///
/// The txn is `'static` because `PgPool::begin` hands back an owned pooled
/// connection — so the handle needs no lifetime parameter.
pub struct CoordinationTxn {
    // §Q2: Postgres-coupled at V0 (tripwired at the store seam above).
    txn: sqlx::Transaction<'static, Postgres>,
    workspace_id: Uuid,
    staged_audit: Vec<AuditRecord>,
    /// The acting coordination actor, recorded by the body once
    /// resolved/minted (via [`Self::record_acting_actor`]). Read by
    /// [`PgCoordinationStore::run_in_txn`] and surfaced on the op-log entry
    /// (R-0075-a actor attribution). `None` when the body never resolved an
    /// actor (e.g. a pre-resolution refusal) — see `record_acting_actor` doc.
    acting_actor: Option<Uuid>,
}

impl CoordinationTxn {
    /// Buffer an audit row for the machinery to flush inside the commit txn
    /// (outbox composition, R-0075-c). Staged rows are discarded on rollback.
    pub fn stage_audit(&mut self, record: AuditRecord) {
        self.staged_audit.push(record);
    }

    /// Record the acting coordination actor for this write, once the body has
    /// resolved or minted it (R-0075-a actor attribution, maintainer-adjudicated
    /// — decision brief `brain/projects/mnemra/2026-07-12-r0075a-oplog-actor-attribution-decision.md`).
    ///
    /// The machinery cannot know the acting actor at op-log time
    /// — the body often mints it mid-write (e.g. registration) — so this is an
    /// additive seam: the body calls it once the actor is known, and
    /// [`PgCoordinationStore::run_in_txn`] reads it back after the body returns
    /// so the caller can put it on the op-log entry. DISTINCT from [`Self::stage_audit`]'s
    /// `AuditRecord.actor_id`: that is the R-0075-b/-c privileged-subset
    /// outbox; this is the R-0075-a op-log surface, required on every
    /// operation (successes AND refusals).
    ///
    /// Not called (actor stays `None`) for ops with no resolved acting actor —
    /// pre-resolution refusals (e.g. `invalid_role_instance` before any row is
    /// minted, `not_attached` with no attached actor). R-0075-a cannot require
    /// an actor that does not exist; `None` plus the machinery-retained
    /// `token_id` is the honest attribution for those. Last call wins if
    /// invoked more than once in one write.
    pub fn record_acting_actor(&mut self, actor_id: Uuid) {
        self.acting_actor = Some(actor_id);
    }

    /// Raw parameterized-SQL access for the state transition (the body's
    /// lease/message/attachment INSERT/UPDATE — Tasks 4/5/7 own the SQL).
    pub fn conn(&mut self) -> &mut PgConnection {
        &mut self.txn
    }

    /// The owning workspace (tenant scope, R-0076-b).
    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    /// Serialize `session_id`'s coordination transactions until this one ends.
    ///
    /// One session holds at most one live attachment (R-0064-e), and the
    /// attach body checks that with a plain read. The lock makes the check,
    /// and the renewal below, see everything an earlier transaction of the
    /// same session committed.
    ///
    /// Lock order: taken first, while the transaction holds nothing else, so
    /// waiting on it cannot close a deadlock cycle.
    ///
    /// `lock_timeout` bounds this wait and every later lock wait of the
    /// transaction (row locks, a conflicting uncommitted insert). Dropping the
    /// client future does not stop a blocked statement: the connection stays
    /// out of the pool until the server ends the wait, which holds for row
    /// waits too. It limits each wait separately, so a later one now fails at
    /// this shorter bound, and one that starts late can outlive the end-to-end
    /// bound by up to `lock_timeout`.
    ///
    /// The store clock `now()` is still the transaction start, which a waiter
    /// reaches BEFORE the wait: see the second guard on
    /// [`Self::renew_session_attachment`].
    async fn lock_session(
        tx: &mut CoordinationTxn,
        session_id: Uuid,
        lock_timeout: Duration,
    ) -> Result<(), sqlx::Error> {
        // `0` would disable the bound; the upper end is the setting's range.
        let millis = lock_timeout.as_millis().clamp(1, i32::MAX as u128);
        // Transaction-local (`SET LOCAL`), so nothing leaks to the pool.
        sqlx::query("SELECT set_config('lock_timeout', $1, true)")
            .bind(format!("{millis}ms"))
            .execute(tx.conn())
            .await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(
                 hashtextextended('mnemra.coordination.session:' || $1::text || ':' || $2::text, 0))",
        )
        .bind(tx.workspace_id())
        .bind(session_id)
        .execute(tx.conn())
        .await?;
        Ok(())
    }

    /// Renew `session_id`'s live attachment to at least `ttl` past the store
    /// clock (R-0064-d). Only a non-terminal, unexpired row held by this
    /// session matches, so an expired attachment is never revived and a
    /// successor's is never touched; `GREATEST` never shortens an expiry.
    ///
    /// A row is also skipped while the session holds another live attachment.
    /// A transaction that waited in [`Self::lock_session`] judges `expires_at`
    /// by a clock from before the wait, so an attachment that lapsed and was
    /// replaced during the wait still looks live to it; the replacement's
    /// presence is what stops the lapsed one being renewed.
    ///
    /// Matching no row is not an error: the caller holds no live attachment to
    /// renew (a successor superseded it after this operation's attach gate).
    ///
    /// Row lock order: this is the last row lock a coordination transaction takes,
    /// after any resource-lease or message row. Keep it last — no transaction
    /// waits on such a row while holding an attachment row.
    async fn renew_session_attachment(
        tx: &mut CoordinationTxn,
        session_id: Uuid,
        ttl: Duration,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE leases AS l
                SET expires_at = GREATEST(l.expires_at, now() + $3::bigint * interval '1 second')
              WHERE l.workspace_id = $1
                AND l.session_id = $2
                AND l.resource LIKE 'actor:%'
                AND l.terminal_state IS NULL
                AND l.expires_at > now()
                AND NOT EXISTS (
                    SELECT 1 FROM leases o
                     WHERE o.workspace_id = l.workspace_id
                       AND o.session_id = l.session_id
                       AND o.id <> l.id
                       AND o.resource LIKE 'actor:%'
                       AND o.terminal_state IS NULL
                       AND o.expires_at > now())",
        )
        .bind(tx.workspace_id())
        .bind(session_id)
        .bind(ttl.as_secs() as i64)
        .execute(tx.conn())
        .await?;
        Ok(())
    }

    /// Flush every staged audit row into the `coordination_audit` outbox
    /// table on THIS txn's own connection (R-0075-c outbox composition — the
    /// same txn as the state transition, so a flush failure and a state-write
    /// failure share one rollback). Drains `staged_audit`; returns the
    /// flushed count. Called by [`PgCoordinationStore::run_in_txn`]
    /// immediately before the one COMMIT — an `Err` here means it
    /// does NOT commit (the txn is dropped instead, rolling back the state
    /// transition along with the failed audit).
    async fn flush_staged_audit(&mut self) -> Result<usize, sqlx::Error> {
        let staged = std::mem::take(&mut self.staged_audit);
        let count = staged.len();
        for record in &staged {
            debug_assert_eq!(
                record.workspace_id, self.workspace_id,
                "AuditRecord.workspace_id must match the machinery-authoritative \
                 CoordinationTxn.workspace_id (tenant scope) — a mismatch here \
                 means a body staged an audit row for the wrong workspace"
            );
            sqlx::query(
                "INSERT INTO coordination_audit \
                 (workspace_id, event_type, event_version, actor_id, payload) \
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(self.workspace_id)
            .bind(record.event_type.as_str())
            .bind(i32::from(record.event_version))
            .bind(record.actor_id)
            .bind(&record.payload)
            .execute(&mut *self.txn)
            .await?;
        }
        Ok(count)
    }
}

// ---------------------------------------------------------------------------
// Tests (Task 3 sub-run c-green): the invariants the red fault-injection
// tests in `tests/coordination_failclosed.rs` do not cover.
// ---------------------------------------------------------------------------
//
// Scope note (this dispatch is forbid-scoped from `libs/mnemra-host/tests/`):
// everything below that needs NO live Postgres (reason-code mapping, the
// op-log shape incl. refusals, the target tag) is self-tested here as an
// in-module `#[cfg(test)]` unit test. ONE exception boots a real embedded
// engine directly (`crate::storage::postgres::engine::EmbeddedEngine`, always
// compiled — not a `tests/common/` fixture) for the happy-path commit + audit
// round-trip: it is the ONLY thing that proves the `INSERT INTO
// coordination_audit` in `flush_staged_audit` above actually runs and is
// well-formed — none of AC1 (skips the flush by design)/AC2 (short-circuits
// before `begin`, body never runs)/AC3 (times out on `begin`) execute it. A
// single, non-concurrent engine boot added to `cargo test -p mnemra-host
// --lib` does not interact with the `--test-threads 1` PG-group race
// (#1852) that motivates that directive — no other `--lib` test boots an
// engine, so there is nothing for it to race with.
//
// NOT self-tested here, flagged for Warden's #2290 review: the refusal path's
// rollback (`WriteResult::Refuse` → no state, no audit) against a REAL txn —
// unlike the happy path above, this is pure control-flow already visible by
// construction in `run_write` above (the `Ok(WriteResult::Refuse(refusal)) =>
// Ok(WriteResult::Refuse(refusal))` arm never calls `flush_staged_audit` or
// `commit`, so the txn only ever drops), so the residual risk is lower than
// the untested-INSERT risk the happy-path test closes.
#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> Uuid {
        Uuid::new_v4()
    }

    fn some_actor() -> Uuid {
        Uuid::new_v4()
    }

    // -----------------------------------------------------------------
    // Refusal::reason_code — exhaustive, pinned to the spec's closed
    // `reason_code` enum (§API Contract) verbatim.
    // -----------------------------------------------------------------

    #[test]
    fn refusal_reason_code_matches_spec_closed_enum_verbatim() {
        let now = Utc::now();
        let cases: &[(Refusal, &str)] = &[
            (
                Refusal::ResourceHeld {
                    holder_actor_id: some_actor(),
                    expires_at: now,
                },
                "resource_held",
            ),
            (Refusal::NotHolder, "not_holder"),
            (Refusal::NotExpired, "not_expired"),
            (Refusal::LeaseNotFound, "lease_not_found"),
            (Refusal::InvalidDuration, "invalid_duration"),
            (Refusal::InvalidResource, "invalid_resource"),
            (Refusal::ReservedFamily, "reserved_family"),
            (Refusal::NotAttached, "not_attached"),
            (Refusal::ActorLiveAttached, "actor_live_attached"),
            (Refusal::AttachmentMismatch, "attachment_mismatch"),
            (Refusal::WrongActorType, "wrong_actor_type"),
            (Refusal::InvalidRoleInstance, "invalid_role_instance"),
            (Refusal::NotAddressee, "not_addressee"),
            (Refusal::InvalidTransition, "invalid_transition"),
            (Refusal::InvalidDisposition, "invalid_disposition"),
            (Refusal::SchemaViolation, "schema_violation"),
            (Refusal::UnknownType, "unknown_type"),
            (Refusal::MessageNotFound, "message_not_found"),
        ];
        assert_eq!(
            cases.len(),
            18,
            "spec §API Contract's reason_code enum has exactly 18 codes — a case was \
             added/removed without updating this pin"
        );
        for (refusal, expected) in cases {
            assert_eq!(refusal.reason_code(), *expected);
        }
    }

    // -----------------------------------------------------------------
    // log_outcome — AC5 (R-0075-d target tag), R-0075-a (op-log incl.
    // refusals, machine-readable reason code), R-0075-e (structured fields,
    // never string-interpolated into the message). No live DB — `log_outcome`
    // takes an already-computed `Result`, decoupled from `run_write`'s
    // Postgres-coupled orchestration.
    // -----------------------------------------------------------------

    #[tracing_test::traced_test]
    #[test]
    fn log_outcome_commit_carries_target_and_outcome_field() {
        let result: Result<WriteResult<()>, Unavailable> = Ok(WriteResult::Commit(()));
        log_outcome(
            CoordinationOp::AttachBind,
            ws(),
            some_actor(),
            None,
            &result,
        );

        assert!(
            logs_contain("coordination write committed"),
            "commit must emit the static op-log message"
        );
        assert!(
            logs_contain(COORDINATION_TARGET),
            "AC5 / R-0075-d: the coordination op-log entry must carry the \
             {COORDINATION_TARGET} target tag on the unified stream"
        );
    }

    #[tracing_test::traced_test]
    #[test]
    fn log_outcome_refusal_carries_reason_code_and_outcome_refused() {
        // Spot-check a family spanning the grammar (lease / attachment /
        // message) rather than all 18 — reason_code's own mapping is already
        // pinned exhaustively above; this test is about the op-log SHAPE.
        for refusal in [
            Refusal::NotHolder,
            Refusal::AttachmentMismatch,
            Refusal::MessageNotFound,
        ] {
            let expected_code = refusal.reason_code();
            let result: Result<WriteResult<()>, Unavailable> = Ok(WriteResult::Refuse(refusal));
            log_outcome(CoordinationOp::Renew, ws(), some_actor(), None, &result);

            assert!(
                logs_contain("coordination write refused"),
                "refusal must emit the static op-log message (R-0075-a: refusals logged)"
            );
            assert!(
                logs_contain(expected_code),
                "refusal op-log entry must carry its machine-readable reason_code \
                 ({expected_code})"
            );
        }
    }

    #[tracing_test::traced_test]
    #[test]
    fn log_outcome_unavailable_variants_carry_outcome_and_reason_code() {
        let timeout_result: Result<WriteResult<()>, Unavailable> = Err(Unavailable::Timeout {
            op: CoordinationOp::Acquire,
            bound: Duration::from_secs(1),
        });
        log_outcome(
            CoordinationOp::Acquire,
            ws(),
            some_actor(),
            None,
            &timeout_result,
        );
        assert!(logs_contain(
            "coordination write unavailable: end-to-end bound elapsed"
        ));
        assert!(logs_contain("timeout"));

        let store_err: Box<dyn Error + Send + Sync> = "synthetic store failure".into();
        let store_result: Result<WriteResult<()>, Unavailable> = Err(Unavailable::Store(store_err));
        log_outcome(
            CoordinationOp::Release,
            ws(),
            some_actor(),
            None,
            &store_result,
        );
        assert!(logs_contain(
            "coordination write unavailable: storage failure"
        ));
        // The error's own Display text is the field value (`error = %e`), not
        // spliced into the message — confirms R-0075-e hygiene: dynamic
        // content rides a field, and the static message text above is
        // unchanged regardless of the error's content.
        assert!(logs_contain("synthetic store failure"));
    }

    // -----------------------------------------------------------------
    // log_outcome — actor_id attribution (R-0075-a, maintainer-adjudicated:
    // decision brief
    // `brain/projects/mnemra/2026-07-12-r0075a-oplog-actor-attribution-decision.md`).
    // `token_id` is the session/token context, always retained; `actor_id` is
    // the additive, body-recorded acting-actor field — `Some` when
    // `CoordinationTxn::record_acting_actor` was called, `None` otherwise
    // (honest attribution for pre-resolution refusals / no-actor ops). These
    // assert the actual field VALUE (not just line presence), per each of the
    // three required shapes: recorded on commit, absent-with-token-retained,
    // and recorded on a refusal.
    // -----------------------------------------------------------------

    #[tracing_test::traced_test]
    #[test]
    fn log_outcome_commit_carries_actor_id_when_body_recorded_it() {
        let actor = some_actor();
        let result: Result<WriteResult<()>, Unavailable> = Ok(WriteResult::Commit(()));
        log_outcome(
            CoordinationOp::AttachBind,
            ws(),
            some_actor(),
            Some(actor),
            &result,
        );

        assert!(
            logs_contain(&format!("actor_id=Some({actor})")),
            "R-0075-a: when the body recorded an acting actor, the op-log entry's \
             actor_id field must carry that exact id — got a log line missing \
             'actor_id=Some({actor})'"
        );
    }

    #[tracing_test::traced_test]
    #[test]
    fn log_outcome_actor_id_absent_when_not_recorded_but_token_id_retained() {
        let token = some_actor();
        let result: Result<WriteResult<()>, Unavailable> = Ok(WriteResult::Commit(()));
        log_outcome(CoordinationOp::AttachBind, ws(), token, None, &result);

        assert!(
            logs_contain("actor_id=None"),
            "when the body never called record_acting_actor, the op-log entry's \
             actor_id field must be None, not defaulted to some other value"
        );
        assert!(
            logs_contain(&format!("token_id={token}")),
            "token_id must remain on the entry as the retained session/token \
             context field even when no actor was recorded (option 1: additive, \
             token_id NOT removed)"
        );
    }

    #[tracing_test::traced_test]
    #[test]
    fn log_outcome_refusal_also_carries_actor_id_field() {
        // R-0075-a: refusals are logged too, and a refusal fired AFTER the
        // body resolved an actor (e.g. NotHolder — the actor exists, it's
        // just not the lease holder) must still attribute that actor.
        let actor = some_actor();
        let result: Result<WriteResult<()>, Unavailable> =
            Ok(WriteResult::Refuse(Refusal::NotHolder));
        log_outcome(
            CoordinationOp::Renew,
            ws(),
            some_actor(),
            Some(actor),
            &result,
        );

        assert!(
            logs_contain("coordination write refused"),
            "must still emit the refusal op-log message"
        );
        assert!(
            logs_contain(&format!("actor_id=Some({actor})")),
            "R-0075-a: a refusal op-log entry must also carry the actor_id field \
             when the body had resolved an actor before refusing"
        );
    }

    // -----------------------------------------------------------------
    // Happy path (mirrors AC2's shape, no fault injected) — the ONLY test
    // (self- or red-) that exercises `flush_staged_audit`'s real INSERT.
    // Boots its own embedded engine directly (not `tests/common/`) — see the
    // module-level scope note above for why this one live-DB test lives here.
    // (Deliberately still the ONLY `--lib` test that boots an engine — see
    // that same scope note re: the #1852 PG-group race — so the R-0075-a
    // `record_acting_actor` end-to-end wiring check below is folded into
    // THIS test rather than added as a second live-DB test.)
    // -----------------------------------------------------------------

    #[tracing_test::traced_test]
    #[tokio::test]
    async fn clean_write_commits_state_and_flushes_exactly_one_audit_row() {
        use crate::auth::role::Role;
        use crate::storage::postgres::engine::EmbeddedEngine;

        let engine = EmbeddedEngine::start()
            .await
            .expect("embedded engine must start");
        let db = engine
            .provision_test_database()
            .await
            .expect("provision_test_database should succeed");

        let workspace_id = Uuid::new_v4();
        let actor_name = format!("coord-green-happy-{}", Uuid::new_v4());
        let body_name = actor_name.clone();
        let ctx = WorkspaceCtx::new(workspace_id, Role::Admin, Uuid::new_v4());

        let store = PgCoordinationStore::new(Arc::new(db.pool.clone()), Duration::from_secs(10));

        let result = store
            .run_write(
                &ctx,
                CoordinationOp::AttachBind,
                move |tx: &mut CoordinationTxn| {
                    Box::pin(async move {
                        let ws = tx.workspace_id();
                        let row: (Uuid,) = sqlx::query_as(
                            "INSERT INTO actors (workspace_id, actor_type, name) \
                             VALUES ($1, 'agent', $2) RETURNING id",
                        )
                        .bind(ws)
                        .bind(&body_name)
                        .fetch_one(tx.conn())
                        .await
                        .map_err(|e| StorageFailure(Box::new(e)))?;
                        tx.stage_audit(AuditRecord::registration(ws, row.0, &body_name));
                        // R-0075-a: record the freshly-minted actor as the
                        // acting actor for this write — this is the real
                        // `run_write` wiring under test below (not just
                        // `log_outcome`'s own field-emission behavior, which
                        // the decoupled unit tests above already cover).
                        tx.record_acting_actor(row.0);
                        Ok(WriteResult::Commit(row.0))
                    })
                },
            )
            .await;

        assert!(
            matches!(result, Ok(WriteResult::Commit(_))),
            "a clean write with no fault injected must commit: {result:?}"
        );
        let minted_actor_id = match &result {
            Ok(WriteResult::Commit(id)) => *id,
            _ => unreachable!("checked above"),
        };

        assert!(
            logs_contain(&format!("actor_id=Some({minted_actor_id})")),
            "R-0075-a end-to-end: `run_write` must read back the actor the body \
             recorded via `record_acting_actor` and surface it on the op-log \
             entry as actor_id — not just when `log_outcome` is called directly, \
             but through the machinery's own tx-read-after-body wiring"
        );

        let present: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM actors WHERE workspace_id = $1 AND name = $2")
                .bind(workspace_id)
                .bind(&actor_name)
                .fetch_optional(&db.pool)
                .await
                .expect("actor read-back query must execute");
        assert!(
            present.is_some(),
            "the committed actor must be present on read-back"
        );

        let audit_rows: (i64,) =
            sqlx::query_as("SELECT count(*) FROM coordination_audit WHERE workspace_id = $1")
                .bind(workspace_id)
                .fetch_one(&db.pool)
                .await
                .expect("coordination_audit count query must execute");
        assert_eq!(
            audit_rows.0, 1,
            "a clean privileged write must flush exactly the one staged audit row \
             (R-0075-c: audited-or-failed — this is the audited-and-succeeded half)"
        );
    }
}
