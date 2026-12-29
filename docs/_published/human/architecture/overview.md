---
title: "Architecture Overview: Mnemra Core"
summary: "Constraint inventory, quality-attribute utility tree, data-flow diagram, and threat-modeling scaffold for mnemra-core. Companion to the Frame doc."
primary-audience: agent
---

# Architecture Overview — Mnemra Core

**Date:** 2026-05-22 · **Status:** draft (companion to Stage 2 Frame) · **Altitude:** component

> This artifact carries over four things from the V0 architecture constraints record (draft
> 2026-05-03): the constraint inventory, the quality-attribute utility tree, the data-flow
> diagram and the threat-modeling scaffold. V0 is the first version of Mnemra. The material
> has been reconciled to the locked product brief (which passed the exit gate of
> [intake](../glossary.md#intake), the intent-capture stage, on 2026-05-20) and to the companion
> [Frame](../glossary.md#frame) document, the Stage 2 output that summarizes constraints and
> their rationale. Where the older framing was stale, the corrected framing appears here. The
> companion [Frame](../intent/mnemra-core-frame.md) section "Framing corrections" has the full
> provenance.
>
> This overview is **agent-primary**. It's structured so that agents can parse it and address
> parts of it by identifier, following the workspace-wide decision on agent-primary source
> artifacts (locked 2026-05-11).

## Provenance

| Artifact | Reference |
|---|---|
| Companion Frame doc (Stage 2 of `/brief`) | [Frame: Mnemra Core](../intent/mnemra-core-frame.md), draft 2026-05-22 |
| Locked product brief (Stage 1, passed the intake exit gate) | [Product Brief: Mnemra Core](../intent/mnemra-core.md), locked 2026-05-20 |
| V0 architecture discovery | "V0 discovery" decision record, locked 2026-05-02 |
| V0 architecture constraints (the source carried over here) | "V0 constraints" decision record, draft 2026-05-03 |
| Architecture alignment mental model (round-6) | "Architecture alignment R6" decision record, agreed 2026-04-27 |

## Threat-modeling trigger

The workspace security-layered principle names four triggers for threat modeling at design
time. Mnemra-core V0 hits all of them.

- **Authentication.** Each deployment has its own OIDC (OpenID Connect) authorization server
  (AS), discovered through RFC 9728 protected-resource-metadata. V0 uses a static admin token.
- **Personally-identifiable-information-adjacent data.** Workspace artifact content includes
  operational data and dispatch metadata.
- **Network surface.** The transport for MCP (Model Context Protocol) is stdio at V0.
  Streamable-HTTP comes in V0.1+.
- **Multi-tenancy.** `workspace_id` is structural from V0. The column shape for Row-Level
  Security (RLS) ships at V0, and policy enforcement comes in V0.1+.

Threat modeling runs at the Stage 2 terminal review, where a security-mode reviewer is
dispatched with the threat-modeling skill loaded. Its threat callouts annotate the data-flow
diagram below, and the mitigations become proposals for Architecture Decision Records
([ADRs](../glossary.md#adr)) at the [Spec](../glossary.md#spec) stage, which is Stage 3. The
threats-by-element and trust-boundaries sections below are placeholders that the
terminal-review pass fills in.

## Constraint inventory

### Hard-locked

Three sources lock the constraints below: the Hard constraints section of the product brief,
the locked V0 discovery and the workspace architecture canon. They're inputs to the Spec
stage and aren't being re-derived.

| Constraint | Source |
|---|---|
| PostgreSQL is the storage substrate, ratified on its merits. It sits behind a `Storage` trait that is engine-agnostic and swappable, with Postgres the only implementation. The V0 engine is **embedded Postgres** (`postgresql_embedded` plus bundled `pgvector`). The V0 stack is A1-clean (pgvector HNSW, native full-text search, recursive CTEs and JSONB). TimescaleDB is **demoted** off the V0 stack to a trip-wire (a named condition that reopens the choice). | [P-0010-storage-substrate-engine](../adrs/P-0010-storage-substrate-engine.md), a [P-* ADR](../glossary.md#p--adr) (project-scoped decision). It folds in the 2026-06-07 storage-engine evaluation, ratified after the spec lock. It supersedes the earlier hard lock, "single-process Postgres + `pgvector` + `timescaledb` extensions present" (brief Hard constraints; architecture alignment R4). |
| **(Amended 2026-10-19, #4018, approved 2026-10-19 (#4018 activity 7800). Supersedes the engine clause of the row above.)** The V0 engine is a **separate, vanilla PostgreSQL 16 instance that the operator installs and runs**, with `pgvector` installed by the operator. The host reaches it through connection configuration and owns no cluster (no download, `initdb`, `pg_ctl`, data directory or `CREATE EXTENSION`). It **verifies its requirements on the instance before serving, and fails closed**. The requirements are: a server major and minor floor; a pgvector floor; a serving role that isn't superuser and has no `BYPASSRLS`, no `CREATEROLE`, no `CREATEDB` and no `REPLICATION`; `FORCE ROW LEVEL SECURITY` on tenant-scoped tables; `fsync`, `full_page_writes`, `synchronous_commit` and `data_sync_retry` safe on the sessions that writers use; `verify-full` TLS on every TCP connection (loopback included), with a password only ever sent over it; peer authentication with a peer-uid check on sockets; `scram-sha-256` password hashing; server-side parameter logging off; UTF8; a minor-version floor; the schema version; and reachability. (r2: there are two roles, an owner for `init` and a serving role for the host. The serving role owns nothing and is a member of nothing.) What the host can't verify (that data is on persistent storage, backups, the install supply chain, `max_connections`, the ident map) it names in a list that it emits and that the deployment document carries verbatim. *(Amended 2026-10-29, #4291: "PostgreSQL 16 instance" reads: PostgreSQL instance, 16 or later, on a major the host supports, at most two. The supported majors, their floors and the pgvector floor are one host code constant, and the host refuses a major nobody has tested. See V0 substrate spec R-0117-a and R-0117-b as amended.)* *(Amended 2026-10-31, #4484, approved 2026-10-31 (#4484 activity 9823) with the #4484 amendment to the V0 substrate spec: "the host refuses a major nobody has tested" is read with V0 substrate spec R-0117-a as amended 2026-10-31. That requirement carries a named interim exception to its item (4) for key `16` until the change that lands the spec's R-0120-g fresh-machine job. Until then key `16` is admitted although it isn't tested in item (4)'s sense (maintainer rulings 2026-10-31, #4484 activities 9744, 9760 and 9766).)* | [P-0010](../adrs/P-0010-storage-substrate-engine.md) §Amendment 2026-10-19 (DE1, DE2); V0 substrate spec R-0117, R-0119 ([R-codes](../glossary.md#r-codes) are numbered requirement identifiers); maintainer rulings 2026-10-16/18 (#4018) |
| The plugin runtime is the WebAssembly Component Model, run by Wasmtime. Plugin core logic does no IO, and the host mediates all plugin IO. Plugins are leaves, with no sideways linkage between them. | Brief Hard constraints; architecture alignment R2 + R4 |
| There is one MCP server with namespaced plugin verbs. It uses stdio at V0 and follows MCP specification 2025-06-18. Streamable-HTTP is activated in V0.1+. | Brief Hard constraints; architecture alignment R1 |
| Mnemra is a Resource Server only. Each deployment has its own OIDC AS, discovered through RFC 9728 protected-resource-metadata. | Architecture alignment R5 + R6 |
| V0 uses a static admin token, stored on the filesystem with mode 600. | V0 discovery; architecture alignment R6 |
| Plugins marked `core: true` are signed by the mnemra root and are structurally non-uninstallable. | Architecture alignment R2 + R4 |
| There are four storage shapes (content, timeseries, log and state-config). The design is content-first, with CQRS-real projections. | Architecture alignment R3 + R4 |
| Multi-tenancy is structural. `workspace_id` is NOT NULL on every artifact table. The RLS column shape ships at V0 and policy enforcement in V0.1+. | Brief Hard constraints; architecture alignment R5 |
| The admin CLI is for destructive and control-plane operations only. Agent-facing CRUD is on MCP. | V0 discovery |
| Admin CLI subcommands are generated dynamically, driven by schemas in plugin manifests. | Architecture alignment R1 |
| The license is Apache-2.0 with a future-relicense clause. | Brief Hard constraints (license lock 2026-05-20) |
| Deployment is self-hosted first, as a single binary. An immutable image is valid packaging. | Brief Hard constraints; architecture alignment R6 |
| Stored context survives a host stop and restart, including a hard kill of the host or of the embedded engine. Data lives outside the executable and its image, at a location the operator configures (by default the OS per-user app-data directory for a bare binary, which can be overridden; for a container, a volume the operator mounts at the configured location, which the host can be told to require). It's never a temporary directory or a container's writable layer. Whether the location is local or network-backed is the operator's choice. The host reaches the cluster only over a private unix socket by peer authentication, so no cluster credential is held at rest. | Brief Success criteria "Durable across restart" and Hard constraints "Data lives outside the executable and its image" (maintainer ruling 2026-09-15); V0 substrate spec R-0116; the Reliability / durability axis below |
| **(Amended 2026-10-19, #4018, approved 2026-10-19 (#4018 activity 7800). Supersedes the row above.)** Stored context survives a host stop and restart, whether a clean stop or a hard kill (spec R-0121-a, verified out-of-process, R-0121-c). The instance's data directory, its placement, locking and version belong to the operator and PostgreSQL. Placing it on persistent storage (never a container's writable layer or a temporary directory) is a **named operator obligation** (R-0117-j item 1), and the durable-commit settings are **requirements that the host verifies on every start and retry** (R-0117-d). Surviving a crash of the instance itself is PostgreSQL's write-ahead log (WAL) guarantee under those settings. The host names that reliance and doesn't test it (R-0121-b). The persistence fix is a **correction** of mnemra's own `.temporary(true)` (maintainer 2026-10-18), not a benefit of the move. Where a credential is held at rest, it's a `0600` file under the host uid, never in the URL or environment. Peer authentication over a socket is the recommended local shape (R-0119). | [P-0010](../adrs/P-0010-storage-substrate-engine.md) §Amendment 2026-10-19 (DE5, DE7); V0 substrate spec R-0117-d/-j, R-0119, R-0121; maintainer ruling 2026-10-18 (#4018 activity 7472) |
| **The startup check, readiness and liveness are three contracts on three surfaces (Amended 2026-10-19, #4018).** An unmet hard requirement on the instance never exits the process. The host stays up, serves nothing, reports why on `GET /ready`, and retries with backoff (1 s → 30 s cap) and on `SIGHUP`. `GET /health` reports only process liveness and never depends on the instance. `mnemra check-db` runs the check out-of-process. Probes map this way: liveness → `/health`, readiness → `/ready`, startup → `/health` or none. | [P-0010](../adrs/P-0010-storage-substrate-engine.md) §Amendment 2026-10-19 (DE3, DE4); spec R-0118; maintainer ruling 2026-10-19 (#4018 activity 7749). The split into three contracts was RULED 2026-10-19 (activity 7787; `ready` ⇒ `alive`, never the reverse; AE1). There is no soft class at V0 (ruling 7771). |
| V0 cuts the workspace over from the prior tooling. The prior task-store binary stays available as a rollback path. | V0 discovery |
| The toolchain is Rust by default, with tooling that fits the Rust ecosystem. Anything non-Rust is adopted only when no viable path exists within the stack. | Brief Hard constraints; workspace stack-discipline principle |
| Non-trivial work pairs with Test-Driven Development. Worktrees are mandatory, and main is protected. | Workspace principles on tests, worktrees and main protection |
| The migration covers the prior structured task-store tables (content, timeseries, log and state partitions) and a fixed subset of the prior content-corpus subdirectories. | V0 discovery (Migration scope) |
| Workspace-level operational tooling (skill files, team profiles, the internal memory store, inboxes, scratch and agent-harness state) is V0.1+ scope. It's the brief's internal-workspace-absorption entry, at the [idea](../glossary.md#idea) tier (a captured direction with no pipeline artifact yet). | V0 discovery (Migration scope); brief idea-tier |
| Architecture MUST NOT be schedule-pressured. Marketing-tier dates aren't architectural inputs. | Brief Hard constraints |
| The system MUST NOT host a **generative** LLM. Generative work (query rewrite, chunk-context, tag generation, synthesis) calls out to an external model at V0. Local **non-generative** inference (embedding and reranking, using encoder models behind the host-function seam) is permitted on the host side. *(MODIFIED 2026-07-02 per RC-1, retrieval-cluster intake; was: "MUST NOT host a language model; embeddings call out to an external model")* | Brief Hard constraints and Non-goals, as amended 2026-07-02 (RC-1) |

### Reframed 2026-06-08 — storage substrate re-opened on merits

The storage substrate started as a hard-locked constraint carried forward without
examination. A storage-engine evaluation (ratified 2026-06-07, after the 2026-05-24 substrate
spec lock) re-opened it on its merits, and the result is folded in here:

- PostgreSQL is ratified on merits, behind an engine-agnostic swappable `Storage` trait with
  one implementation.
- V0 uses embedded Postgres.
- The V0 stack is A1-clean.
- TimescaleDB is demoted off the V0 stack to a latency and storage trip-wire. The V0 *storage
  shape* for time series is plain timestamped Postgres tables.

The substrate constraint row above reflects this, and the decision itself lives in
[P-0010-storage-substrate-engine](../adrs/P-0010-storage-substrate-engine.md).

**Observability re-derived 2026-06-09 (E1 dispositioned = re-derive now).** The demotion of
TimescaleDB (D8) reached the surfaces for observability metrics and events, which P-0004 had
committed to TimescaleDB hypertables in the app's own Postgres. That collision was escalation
E1 in P-0010. The maintainer resolved it by separating observability **generation** from
**storage**.

The server EMITS telemetry (structured logs on stdout, OTel (OpenTelemetry) metrics and
events, and a health endpoint first) from the bare shell, independently of storage. It does
NOT own where telemetry lands. The observability storage backend is deferred behind that
separation and isn't locked. The options are {Prometheus, InfluxDB, TimescaleDB, plain
Postgres tables}, with a named trip-wire. The standalone binary survives, because
observability storage is external operator infrastructure.

This was also **moved up out of the project-ADR layer**. Observability is a theory trait (the
host emits its event stream for infrastructure and never owns the service's own
observability store) plus chassis mechanics. It isn't a per-project ADR. The decision lives
as the **[observability baseline](#observability) in this overview**, a theory-trait
baseline. The original observability ADR, [P-0004](../adrs/P-0004-observability-shape.md), is
`deprecated`: D8 falsified its storage core, and there's no successor ADR.

Three things are re-derived around emission below: the data-flow diagram (the former
`DS-ts-*` and `DS-pg-logs` nodes become a telemetry-egress sink), the observability
scenarios among the quality attributes, and the observability threat rows. There is no in-app
observability store at V0.

### Reframed since 2026-05-03

The constraints draft of 2026-05-03 had a separate "External" block. It listed pre-announce
target dates, a target date for an invite-only alpha, time-budget figures, a $0 budget figure
and a kill criterion. Those are removed from the constraint inventory for two reasons.

First, the brief's Hard constraints state that architecture **MUST NOT** be schedule-pressured
and that dates in marketing or landing material aren't architectural inputs. Second, the kill
criterion and time budget are commercial inputs. The brief puts commercial validation
thresholds in a separate internal record and explicitly doesn't inline them. If any of these
turns up as an architectural input at the Spec stage (as a trip-wire, say), it comes back with
the trip-wire specifically named, following the workspace discipline for deferrals.

### Negotiable

Constraints that the Spec stage is still breaking down are in the Frame's "Open ADR slots"
section. Each candidate ADR is named with a `{{P-XXX}}` placeholder. The Spec stage writes
them in tiers: first the ones that unblock the substrate, then migration mechanics, then
operational hardening.

## Quality-attribute utility tree

There are seven axes. Four are workspace core values. One is Reliability, a workspace
supporting value that got its own scored axis once the brief defined what "persistent" means
(brief Success criteria "Durable across restart", maintainer ruling 2026-09-15). The other two
are non-functional requirements specific to mnemra that V0 discovery showed the design
depends on. Reversibility isn't scored as its own axis. It's folded into the discipline for
resolving conflicts, and the cutover rollback path is preserved per V0 discovery WC.x.

### Security (load-bearing — multi-tenancy is structural)

| Refinement | Scenario |
|---|---|
| Tenant isolation | A workspace-A token that issues `task.list` gets zero workspace-B rows, even when query construction is buggy. |
| Plugin sandbox | The host denies a plugin that tries to connect to Postgres directly. A plugin that panics doesn't crash the core. A plugin stuck in an infinite loop is killed and replaced from the pool. |
| Telemetry non-leak | An audit script runs over the logs, traces, dispatch events and session events from a day of dogfooding (using the product on its own work). It finds zero matches for artifact bodies against the known-content corpus. |
| Signed plugins | A `core: true` plugin with a missing or invalid signature fails to load, with a structured error that names the plugin. |
| Authentication-failure shape | The JSON-RPC error code for an invalid token is distinguishable from "verb not found" and "parameter invalid", even while integration with an external authorization server is deferred. |

### Simplicity

| Refinement | Scenario |
|---|---|
| Migration parsimony | A smoke test creates a `pgvector` index on existing artifacts without rebuilding the table. |
| Single-binary deployment | `mnemra init` against a fresh Postgres bootstraps a working deployment in one command, and `mnemra workspace list` returns `[default]`. |
| Plugin contract | A `projects` plugin manifest declares `content_types`, `state_scopes` and the host-function surface it requires. The plugin ships zero SQL and no database schema. |

### Quality (production-grade — no personal-project discount)

| Refinement | Scenario |
|---|---|
| Migration safety | `mnemra restore --verify <snapshot>` round-trips identity-clean before any destructive operation runs. |
| Idempotency and resumability | A migration is killed with SIGKILL partway through. The rerun consults a per-record progress manifest, skips completed records and resumes in-progress ones. Output IDs match those of the earlier partial run. |
| Round-trip equivalence | Read the source frontmatter, write the artifact, read it back and compare bytes. They're equal apart from system-generated fields (`migrated_from`, `migrated_at`, `frontmatter_version`). |
| Foreign-key preservation | After migration, task artifacts reference valid migrated project artifacts across the content and state-config partitions. *(Re-derived 2026-06-09 per the [observability baseline](#observability): the former timeseries and log partitions are now surfaces where observability data is emitted, not in-app storage. Dispatch metrics and events are emitted and aren't stored as in-app rows that carry foreign keys.)* |

### Observability

**Observability baseline (theory trait; re-altituded 2026-06-09, E1 dispositioned).** Observability is a base-platform **theory trait plus chassis mechanics, not a per-project ADR**. The host emits its event stream for infrastructure (structured logs on stdout, OTel metrics and events, and a health endpoint), independently of storage and from the bare shell. It **never owns the service's own observability store**. Generation is separated from storage: the server emits, and *where* telemetry lands is the operator's choice. That choice (options {Prometheus, InfluxDB, TimescaleDB, plain Postgres tables}, with a named trip-wire) is deferred and isn't in the binary at V0. This baseline is where the V0 decisions about observability generation live. The original observability ADR, [P-0004](../adrs/P-0004-observability-shape.md), is `deprecated`, with no successor ADR, because D8 falsified its storage core. The scenarios below are about generation, so they hold for whatever sink the operator chooses, if any.

> **Storage-backend tripwire (named instrument, P-Defer/DF1).** [P-Defer](../glossary.md#p-defer) means deferring a mechanism choice until evidence forces it, and DF1 is its rule that a deferral names what fires it. A persistent observability store is adopted when persistent observability storage becomes load-bearing for a real operator deployment: telemetry must survive a process restart, or be queried historically beyond what stdout retention plus the scrape target already provide. Until then the bare shell carries none. The *generation mechanism* (the emission call sites and the floor for metrics, events and logs) moves to the chassis when `chassis new` lands. Until then it's a documented invariant on the build.

> **Capability-manifest invariant (settled: generated-from-WIT, never hand-maintained).** The host's capability manifest is the machine-readable description of the host functions and verbs that the host exposes. It's **generated from the WIT (WebAssembly Interface Types) interface definitions and never hand-maintained**, so it can't drift from the actual ABI. This invariant is settled at V0 and isn't a live fork. Its *generation mechanism* (the build-time step from WIT to manifest) moves to the chassis with a named trip-wire: when `chassis new` exists, the manifest-generation step lands there. Until then it's a documented invariant on the build. (This is distinct from the signed per-plugin manifest at [P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md). That one is a plugin's *declaration* of the surface it requires. This one is the host's *generated* description of the surface it offers.)

| Refinement | Scenario |
|---|---|
| Per-verb metrics (emitted) | After a dogfood session, the per-verb metric records emitted on the OTel/stdout surface carry `workspace_id`, `verb`, `outcome` and `duration_ms`. p50, p95 and p99 per verb can be derived from the emitted `duration_ms` values. They're computed at whatever sink the operator chose, since there's no in-app metrics hypertable. |
| Storage-independent emission | With no persistent observability backend configured, N MCP verb calls produce N observable metric emissions on the OTel/stdout surface. `\d+` shows no metrics or events hypertable, and `\dx` doesn't list `timescaledb`. |
| Generation at the bare shell | A structured log line appears on stdout, and `GET /health` returns a response, *before* the embedded Postgres is initialized (the health endpoint is the first API). *(Amended 2026-10-19, #4018: "before the embedded Postgres is initialized" → "before the first connection to the operator's instance is attempted, and regardless of whether that instance is reachable".)* |
| Health-endpoint shape | A request to `/health` returns a structured detail body that identifies which dependency failed (Postgres reachable, `pgvector` loaded, workspace=default exists), for example with a 503 when a dependency is down. At V0 the listener binds only to loopback (`127.0.0.1`), so **loopback IS the gate**. Every caller is necessarily on loopback and gets the detail body, and there's no admin-token gating at V0. *(Named tripwire: if the `/health` listener ever binds non-loopback, admin-token gating on the detail body becomes required.)* *(Amended 2026-10-19, #4018: superseded by the two rows below. The loopback gate and its trip-wire carry over to both routes.)* *(Amended 2026-10-29, #4412, ruling 9279: the listener is now an owner-only unix socket. The gate is the host's uid rather than the loopback bind, and the trip-wire is spec R-0004-g's HS-6.)* |
| Liveness is independent of the instance (Amended 2026-10-19) | *Stimulus:* the operator's Postgres is stopped for ten minutes while an orchestrator probes `GET /health` every 10 s. *Environment:* the host runs under a liveness probe that restarts it after three failures. *Response:* every probe returns `200 { "alive": true }`, and the handler issues no SQL. *Measure:* zero restarts over the ten minutes. `GET /ready` returns `503` with `reasons[0].reason = "unreachable"` throughout. (Spec R-0118-e/-f.) |
| Readiness carries the reason and recovers without a restart (Amended 2026-10-19) | *Stimulus:* the instance is started after the host. *Environment:* the host came up against a stopped instance, and an MCP client already connected over stdio received `host_not_ready` on its first call. *Response:* the host's scheduled check succeeds, readiness flips to `200`, and the same client succeeds on its next call. *Measure:* the host pid is unchanged. The gap between instance start and `ready: true` is ≤ the current backoff interval (≤ 30 s) plus one check duration, and a `SIGHUP` closes it within 1 s. (Spec R-0118-b/-c/-d/-h.) |
| Measured 2026-10-19 at `57cfeca`: one route serves all three questions | `libs/mnemra-host/health.rs:623-639` answers `503 {"ready": false}` until `mark_ready`, then serves `schema::init::health_snapshot` (`schema/init.rs:757`). That function runs `SELECT 1`, reports `overall: "down"` when the instance is unreachable, and returns HTTP `200` for it (`health.rs:627-629`). So a liveness probe on this route restarts the process when the database is out. This is recorded as the measured starting point that the amendment's split corrects. |

### Reliability / durability (workspace supporting value — restart survival)

The product-level inputs are the brief's success criterion "Durable across restart" and its
hard constraint "Data lives outside the executable and its image" (maintainer ruling
2026-09-15). The requirement is R-0116 in the V0 substrate spec. Scenarios are written as
`[stimulus, environment, response, measure]`.

The stated reliability target for this axis has three parts:

- **Indicator:** the fraction of writes acknowledged to a caller before a stop that read back
  with identical content after the next start, read from the caller's side over the MCP
  surface.
- **Objective:** 100% on every restart. There's no window, because the property holds per
  restart and isn't a rate.
- **Breach:** the restart acceptance gate (`verify-smoke`) fails and blocks the merge. In
  operation, a start that can't honor the invariant (version mismatch, data directory in use)
  refuses to serve. It doesn't serve a partial or empty store.

No availability (uptime) target is stated for the host at V0. That absence is a recorded
decision, not a blank.

| Refinement | Scenario |
|---|---|
| Clean stop, then restart | *Stimulus:* SIGTERM to a host that holds N acknowledged artifact writes. *Environment:* the production binary against a data directory the operator configured (`MNEMRA_DATA_DIR`), not a temporary one. *Response:* the host drains, stops the embedded postmaster and exits. A new host process starts against the same directory without re-initializing the cluster. *Measure:* each of the N artifacts reads back via `artifact.get` with `frontmatter` and `body` equal to the read before the stop, and the cluster's `system_identifier` is the same across the two starts. |
| Hard kill of the host | *Stimulus:* SIGKILL to the host process. *Environment:* as above. The embedded postmaster, daemonized by `pg_ctl`, survives the host and holds `postmaster.pid` against the data directory. *Response:* the next host start reclaims ownership from the dead same-boot holder recorded in `host.lock`. It identifies the orphan as a live postmaster only on a full match (host uid, `-D <data_dir>/pg` in argv, start time matching the pidfile), stops it cleanly and starts its own. A pid that fails the match is never signalled, and the start refuses instead. *Measure:* every write acknowledged before the kill reads back equal. Exactly one postmaster runs against the directory afterwards. The second start doesn't re-initialize. An unrelated process holding a reused pid survives. |
| Hard kill of the storage engine | *Stimulus:* SIGKILL to the embedded postmaster, which leaves a stale `postmaster.pid` (dead PID) and unflushed OS buffers. *Environment:* Postgres durability defaults are intact (`fsync`, `synchronous_commit` and `full_page_writes` all `on`). *Response:* the next host start runs WAL crash recovery and serves. *Measure:* every write acknowledged before the kill reads back equal, and no acknowledged write is missing. |
| Engine major-version mismatch | *Stimulus:* the host's pinned engine major differs from the `PG_VERSION` of an existing data directory. *Environment:* an operator upgrades the binary in place. *Response:* the host refuses to start before any postmaster starts, with a structured error naming the directory, the major it found and the engine major. It touches nothing under the directory. *Measure:* the refusal is the host's own error, the directory's bytes are unchanged, and no second (empty) cluster is initialized beside the old one. |
| Two hosts, one directory | *Stimulus:* a second host starts against a data directory that a live host already owns, on the same machine or on another machine sharing a network mount. *Environment:* any deployment shape. On a network mount the lock semantics may be local only, so the lock alone isn't the fence. *Response:* the second host exits with a structured `data_dir_in_use` error. On the same machine that's because the lock is held. On another machine it's because the `host.lock` holder record carries a foreign hostname and boot id, which is refused without any liveness test. The first host and its postmaster are undisturbed. *Measure:* the first host's writes still read back, exactly one postmaster runs against the directory, and the holder record is unchanged. |
| Replace the executable | *Stimulus:* between the stop and the start, the executable is replaced. The minimal case is the same binary run from a different filesystem path. *Environment:* a bare-binary deployment. The container form (recreate from a different image, same volume) is parked with the image contract in the spec's Out of Scope until an image exists. *Response:* the new host starts against the same data location. *Measure:* every write acknowledged before the stop reads back equal (spec R-0116-j, locked in the bare-binary form by maintainer ruling 2026-09-17). |

**Amended 2026-10-19 (#4018, approved 2026-10-19 (#4018 activity 7800)): re-derived against the operator-run instance.** The reliability target above stands, with one change to its breach clause. In operation, a host that can't honour the invariant **refuses to serve and reports why on `GET /ready`**, where before it refused to start. The six scenarios above change as follows:

- "Clean stop, then restart" and "Hard kill of the host" carry over, with the response rewritten below.
- "Hard kill of the storage engine" is **dropped with reason**. The host can't kill an instance it doesn't own, and the guarantee is PostgreSQL's under settings the host verifies (spec R-0121-b).
- "Engine major-version mismatch", "Two hosts, one directory" and "Replace the executable" have no object, because there's no host-owned directory. The version guard becomes R-0117-a/-h. Two hosts on one database is superseded by the ruling on a shared service over HTTPS (the next amendment, #4127), and is unsupported meanwhile (P-0010 §Amendment AE9).

The rows above are kept as the record for the embedded engine.

| Refinement (Amended 2026-10-19) | Scenario |
|---|---|
| Clean stop, then restart | *Stimulus:* SIGTERM (or EOF on stdin) to a host that holds N acknowledged artifact writes. *Environment:* the production binary against the operator's instance, with `MNEMRA_DATABASE_URL` pointing at one database. *Response:* readiness goes to `503 { "draining" }`, and the host drains and exits. A new host starts against the same URL, its instance check reports every hard requirement met and no migration pending, and it serves. *Measure:* each of the N artifacts reads back via `artifact.get` with `frontmatter` semantically equal and `body` byte-equal to the read before the stop (spec R-0121-a/-c). |
| Hard kill of the host | *Stimulus:* SIGKILL to the host process. *Environment:* as above. *Response:* the next host start connects, checks and serves. Nothing on the instance needed reconciling, because the host owned no process there. *Measure:* every write acknowledged before the kill reads back equal. An unacknowledged write that was in flight may be absent (R-0121-a). |
| Durability setting drifts while serving | *Stimulus:* an operator (or a role-level default) sets `synchronous_commit = off` for the host's role. *Environment:* a serving host with the 30 s drift re-check. *Response:* within one interval the check reports `durability_off`, readiness goes to `503` naming the setting and value, and every MCP call answers `host_not_ready`. After the setting is restored and `SIGHUP` is sent, the host serves again. *Measure:* no write is acknowledged under the weakened setting for longer than 30 s plus one check duration, and the host pid is unchanged throughout (R-0117-d, R-0118-c/-d). |
| Over-privileged role or unforced RLS | *Stimulus:* the configured role is a superuser or holds `BYPASSRLS`, or a tenant-scoped table has `NO FORCE ROW LEVEL SECURITY`. *Environment:* any start or retry. *Response:* the host isn't ready, with `role_overprivileged { attribute }` or `rls_not_forced { table }`, and serves nothing. *Measure:* zero MCP verbs run while the condition holds, and `mnemra check-db` exits `1` naming the clause (R-0117-c/-e; this verifies #3591's RLS precondition instead of assuming it). |
| Unverifiable is unmet | *Stimulus:* the role is denied `SHOW fsync`. *Environment:* an instance that restricts which settings (GUCs) a role can see. *Response:* the clause reports `unverifiable`, which the host treats as unmet. It isn't ready, and the reason names the setting and the error. *Measure:* the host never serves on an assumed value, and a unit test over injected facts shows one failing case per clause (R-0118-a). |

The next two rows become load-bearing once third-party plugin install activates in V0.1+. The
V0 work that hardens them is the discipline of marking each host function with a stability
tier.

| Refinement | Scenario |
|---|---|
| Pre-1.0 freedom | A PR that changes the ABI causes all `core: true` plugins to recompile against the new ABI and pass their tests. |
| Stability-tier mark (WIT pattern) | A plugin that calls an `@unstable` host function writes a deprecation warning to the log. A plugin that calls a `@deprecated` host function gets a structured error. |

### Dogfood-cycle correctness (mnemra-NFR — V0 success criterion)

| Refinement | Scenario |
|---|---|
| Functional parity | After cutover, the workspace audit's cross-reference table shows zero remaining invocations of the prior task-store binary in operational tooling (skill files, slash commands, hook scripts, utility scripts). |
| Canonical-day fixture | A scripted day of dispatches, task CRUD, skill-run lifecycle and daily-log generation runs end to end against V0 mnemra-core. Every verb succeeds, with no fallback to the prior tooling. |

## Data-flow diagram

The data-flow diagram (DFD) below is written in D2, the graph format the project defaults
choose. The wiring for mdBook, D2 and Mermaid is recorded at `G-0026`, an entry from a
[workspace-wide ADR](../glossary.md#g--adr). Each element has a typed ID: `TB-*` for a trust
boundary, `EE-*` for an external entity, `P-*` for a process inside the host, `DS-*` for a
data store and `DF-*` for an edge label. The threat-modeling pass at terminal review can
attach annotations to each element using STRIDE (spoofing, tampering, repudiation,
information disclosure, denial of service, elevation of privilege).

```d2
direction: down

TB-agent-runtime: {
  label: "TB-agent-runtime\n(MCP client host process)"
  shape: rectangle
  style.stroke-dash: 3

  EE-orchestrator-agent: {
    label: "EE-orchestrator-agent"
    shape: oval
  }
  EE-specialist-agent: {
    label: "EE-specialist-agent"
    shape: oval
  }
}

TB-human: {
  label: "TB-human"
  shape: rectangle
  style.stroke-dash: 3

  EE-operator: {
    label: "EE-operator"
    shape: oval
  }
}

TB-build-pipeline: {
  label: "TB-build-pipeline (conceptual)"
  shape: rectangle
  style.stroke-dash: 3

  EE-mnemra-root: {
    label: "EE-mnemra-root\n(signing authority)"
    shape: oval
  }
}

TB-mnemra-host: {
  label: "TB-mnemra-host (single-process server)"
  shape: rectangle

  P-mcp-handler: {
    label: "P-mcp-handler (stdio)"
  }
  P-cli-handler: {
    label: "P-cli-handler"
  }
  P-host-fns: {
    label: "P-host-fns"
  }
  P-migration-handler: {
    label: "P-migration-handler"
  }
  P-backup-handler: {
    label: "P-backup-handler"
  }
  # Amended 2026-10-19 r2 (#4018): the single P-health-handler is split into liveness and
  # readiness, with the instance check as the one process that talks to the database.
  P-liveness-handler: {
    label: "P-liveness-handler\n(GET /health; non-runtime thread; never touches the DB)"
  }
  P-readiness-handler: {
    label: "P-readiness-handler\n(GET /ready; reads the last completed check)"
  }
  # Amended 2026-10-29 (#4412): GET /metrics, the listener's third route (spec R-0004-g, R-0118-j).
  P-metrics-handler: {
    label: "P-metrics-handler\n(GET /metrics; renders the snapshot /ready reads; no DB)"
  }
  P-instance-check: {
    label: "P-instance-check\n(facts probe + decision; serving role; bounded, supervised)"
  }
  P-cli-check-db: {
    label: "P-cli-check-db\n(mnemra check-db; second credential-holding client)"
  }
  P-plugin-runtime: {
    label: "P-plugin-runtime\n(Wasmtime)"
  }
  P-builtin-projects: {
    label: "P-builtin-projects\n(host-builtin, not plugin)"
  }
  P-builtin-agents: {
    label: "P-builtin-agents\n(host-builtin, not plugin)"
  }
  P-builtin-workspaces: {
    label: "P-builtin-workspaces\n(tenant boundary)"
  }
  P-builtin-auth: {
    label: "P-builtin-auth\n(OIDC RS + admin token)"
  }
  P-builtin-users: {
    label: "P-builtin-users\n(host-builtin, not plugin)"
  }
  P-builtin-sessions: {
    label: "P-builtin-sessions\n(per-MCP-connection)"
  }
  P-builtin-permissions: {
    label: "P-builtin-permissions\n(per-plugin permissions)"
  }
}

TB-plugin-sandbox: {
  label: "TB-plugin-sandbox (WASM, per plugin)"
  shape: rectangle

  P-plugin-instance: {
    label: "P-plugin-instance\n(WIT host-fn-only IO)"
  }
}

# Amended 2026-10-19 r2 (#4018): TB-postgres is RETYPED IN PLACE from "the single-process
# cluster the host owns" to "the operator-run instance — the operator's zone". No second
# boundary is added; the five typed flows into it are kept. The data stores are unchanged.
TB-postgres: {
  label: "TB-postgres (operator-run PostgreSQL instance; the operator's zone)"
  shape: rectangle

  DS-pg-content: {
    label: "DS-pg-content"
    shape: cylinder
  }
  DS-pg-state: {
    label: "DS-pg-state"
    shape: cylinder
  }
  DS-pg-projections: {
    label: "DS-pg-projections"
    shape: cylinder
  }
  EE-other-principals: {
    label: "EE-other-principals\n(other roles, apps or tenants on a shared or managed instance)"
    shape: oval
  }
}

# Observability telemetry is EMITTED, not stored in-app (observability baseline; generation⊥storage).
# The host emits structured logs (stdout) + OTel metrics/events; the sink is external,
# operator-chosen, and deferred behind the separation (not in the binary at V0).
TB-obs-sink: {
  label: "TB-obs-sink (external, operator-chosen; deferred — obs baseline)"
  shape: rectangle
  style.stroke-dash: 3

  EE-stdout-otel: {
    label: "EE-stdout-otel\n(stdout logs + OTel metrics/events egress)"
    shape: oval
  }
}

TB-fs-secrets: {
  label: "TB-fs-secrets (mode 600)"
  shape: rectangle
  style.stroke-dash: 3

  DS-admin-token: {
    label: "DS-admin-token"
    shape: cylinder
  }
  DS-mnemra-root-key: {
    label: "DS-mnemra-root-key\n(custody: open ADR slot)"
    shape: cylinder
  }
  # Amended 2026-10-19 r2 (#4018): the two database credentials, each a file under the host uid
  # (or a root-owned group-readable Secret mount), fstat-checked on every read (spec R-0119-b/-g).
  DS-db-password-serving: {
    label: "DS-db-password-serving\n(MNEMRA_DATABASE_PASSWORD_FILE)"
    shape: cylinder
  }
  DS-db-password-owner: {
    label: "DS-db-password-owner\n(MNEMRA_DATABASE_OWNER_PASSWORD_FILE; init only)"
    shape: cylinder
  }
}

TB-fs-source: {
  label: "TB-fs-source (read-only at migration)"
  shape: rectangle
  style.stroke-dash: 3

  DS-source-taskdb: {
    label: "DS-source-taskdb\n(prior task store, SQLite)"
    shape: cylinder
  }
  DS-source-corpus: {
    label: "DS-source-corpus\n(prior content corpus, markdown)"
    shape: cylinder
  }
}

TB-fs-backup: {
  label: "TB-fs-backup"
  shape: rectangle
  style.stroke-dash: 3

  DS-fs-backup: {
    label: "DS-fs-backup"
    shape: cylinder
  }
}

TB-external-llm: {
  label: "TB-external-llm"
  shape: rectangle
  style.stroke-dash: 3

  EE-llm-provider: {
    label: "EE-llm-provider\n(embeddings endpoint)"
    shape: oval
  }
}

# Agent → MCP handler (stdio)
TB-agent-runtime.EE-orchestrator-agent -> TB-mnemra-host.P-mcp-handler: "DF-mcp-stdio"
TB-agent-runtime.EE-specialist-agent -> TB-mnemra-host.P-mcp-handler: "DF-mcp-stdio"

# Operator → CLI handler
TB-human.EE-operator -> TB-mnemra-host.P-cli-handler: "DF-cli-invoke"

# MCP routing
TB-mnemra-host.P-mcp-handler -> TB-mnemra-host.P-builtin-auth: "DF-auth-check"
TB-mnemra-host.P-mcp-handler -> TB-mnemra-host.P-builtin-projects: "DF-builtin-call"
TB-mnemra-host.P-mcp-handler -> TB-mnemra-host.P-builtin-agents: "DF-builtin-call"
TB-mnemra-host.P-mcp-handler -> TB-mnemra-host.P-builtin-workspaces: "DF-builtin-call"
TB-mnemra-host.P-mcp-handler -> TB-mnemra-host.P-plugin-runtime: "DF-verb-dispatch"

# Plugin runtime → plugin instance (sandbox boundary)
TB-mnemra-host.P-plugin-runtime -> TB-plugin-sandbox.P-plugin-instance: "DF-plugin-invoke"

# Plugin → host functions (only path out of sandbox)
TB-plugin-sandbox.P-plugin-instance -> TB-mnemra-host.P-host-fns: "DF-host-fn-call"

# Builtins → host functions (uniform IO path)
TB-mnemra-host.P-builtin-projects -> TB-mnemra-host.P-host-fns: "DF-host-fn-call"
TB-mnemra-host.P-builtin-agents -> TB-mnemra-host.P-host-fns: "DF-host-fn-call"
TB-mnemra-host.P-builtin-workspaces -> TB-mnemra-host.P-host-fns: "DF-host-fn-call"
TB-mnemra-host.P-builtin-users -> TB-mnemra-host.P-host-fns: "DF-host-fn-call"
TB-mnemra-host.P-builtin-sessions -> TB-mnemra-host.P-host-fns: "DF-host-fn-call"
TB-mnemra-host.P-builtin-permissions -> TB-mnemra-host.P-host-fns: "DF-host-fn-call"

# Host functions → Postgres
TB-mnemra-host.P-host-fns -> TB-postgres.DS-pg-content: "DF-substrate-rw"
TB-mnemra-host.P-host-fns -> TB-postgres.DS-pg-state: "DF-substrate-rw"
TB-mnemra-host.P-host-fns -> TB-postgres.DS-pg-projections: "DF-projection-rebuild"

# Telemetry egress (generation⊥storage): host EMITS metrics/events/logs to the external
# operator-chosen sink (stdout + OTel). No in-app observability store at V0 (obs baseline).
TB-mnemra-host.P-host-fns -> TB-obs-sink.EE-stdout-otel: "DF-telemetry-emit"

# Host functions → external LLM (embeddings)
TB-mnemra-host.P-host-fns -> TB-external-llm.EE-llm-provider: "DF-embed-call"

# MCP sampling (LLM via agent's MCP client, not bundled)
TB-mnemra-host.P-host-fns -> TB-mnemra-host.P-mcp-handler: "DF-sampling-up"

# CLI handler → admin token + operations
TB-mnemra-host.P-cli-handler -> TB-fs-secrets.DS-admin-token: "DF-token-read"
TB-mnemra-host.P-cli-handler -> TB-mnemra-host.P-migration-handler: "DF-migration-trigger"
TB-mnemra-host.P-cli-handler -> TB-mnemra-host.P-backup-handler: "DF-backup-trigger"

# Migration handler → source filesystems → substrate writes
TB-mnemra-host.P-migration-handler -> TB-fs-source.DS-source-taskdb: "DF-migration-read"
TB-mnemra-host.P-migration-handler -> TB-fs-source.DS-source-corpus: "DF-migration-read"
TB-mnemra-host.P-migration-handler -> TB-postgres.DS-pg-content: "DF-migration-write"
TB-mnemra-host.P-migration-handler -> TB-postgres.DS-pg-state: "DF-migration-write"
# Migration emits progress/audit telemetry via the normal emission path (egress, not
# in-app storage). The former DS-ts-* / DS-pg-logs migration-write edges are removed
# (no in-app observability store at V0 — obs baseline).
TB-mnemra-host.P-migration-handler -> TB-obs-sink.EE-stdout-otel: "DF-telemetry-emit"

# Backup handler → backup filesystem
TB-mnemra-host.P-backup-handler -> TB-postgres.DS-pg-content: "DF-backup-read"
TB-mnemra-host.P-backup-handler -> TB-fs-backup.DS-fs-backup: "DF-backup-write"

# Signing (build-time → runtime signature verify)
TB-build-pipeline.EE-mnemra-root -> TB-mnemra-host.P-plugin-runtime: "DF-signing-attest"
TB-build-pipeline.EE-mnemra-root -> TB-fs-secrets.DS-mnemra-root-key: "DF-key-custody\n(open ADR slot)" {
  style.stroke-dash: 3
}
TB-mnemra-host.P-plugin-runtime -> TB-fs-secrets.DS-mnemra-root-key: "DF-signature-verify"

# Instance check (Amended 2026-10-19 r2, #4018): the facts probe is the one process that reaches
# the database for health; readiness reads its last completed result; liveness reaches nothing.
TB-mnemra-host.P-instance-check -> TB-postgres.DS-pg-content: "DF-health-probe"
TB-mnemra-host.P-readiness-handler -> TB-mnemra-host.P-instance-check: "DF-ready-read\n(last completed result; no DB)"
TB-mnemra-host.P-instance-check -> TB-fs-secrets.DS-db-password-serving: "DF-db-password-read"
TB-mnemra-host.P-host-fns -> TB-fs-secrets.DS-db-password-serving: "DF-db-password-read"

# Operator (Amended 2026-10-19 r2, #4018): forced retry by signal; the pre-flight CLI as a second
# credential-holding client; the one-time setup SQL as operator-privileged DDL into the zone;
# mnemra init (P-migration-handler) under the owner credential.
TB-human.EE-operator -> TB-mnemra-host.P-instance-check: "DF-sighup\n(forced retry; password reload)"
TB-human.EE-operator -> TB-mnemra-host.P-cli-check-db: "DF-cli-invoke"
TB-mnemra-host.P-cli-check-db -> TB-postgres.DS-pg-content: "DF-health-probe"
TB-mnemra-host.P-cli-check-db -> TB-fs-secrets.DS-db-password-serving: "DF-db-password-read"
TB-human.EE-operator -> TB-postgres: "DF-setup-sql\n(roles, grants, CREATE EXTENSION; operator's privilege)"
TB-mnemra-host.P-migration-handler -> TB-fs-secrets.DS-db-password-owner: "DF-db-password-read"
```

### Notes on the diagram

- **There is deliberately no REST surface.** Admin operations go through the admin CLI's local
  IPC, and agent operations go through MCP. V0 has neither the plugin-defined REST routes from
  the earlier alignment record (deferred in round 1) nor any admin REST from older specs. A
  REST surface lands in V0.1+ if and when the streamable-HTTP MCP transport activates (the
  microVM appliance trip-wire).
- **V0 has no external authorization server.** V0 dogfooding uses the static admin token at the
  filesystem secrets boundary. Integration with an OIDC AS is V0.1+ (an idea-tier entry in the
  brief).
- **Builtin components run inside the host process, not in the plugin sandbox.** The seven
  `P-builtin-*` nodes (`P-builtin-projects`, `P-builtin-agents`, `P-builtin-workspaces`,
  `P-builtin-auth`, `P-builtin-users`, `P-builtin-sessions`, `P-builtin-permissions`) execute
  as host code. This corrects the older framing, which drew projects and agents as plugins
  inside `TB-plugin-sandbox`. The correction matches the locked brief's description of the
  `0.1.0` substrate and the Frame's list of builtins (Workspace, Users, Agents, Authentication,
  Agent sessions, Per-plugin permissions, Projects).
- **The diagram shows the persisted storage shapes. Observability data is emitted, not stored
  in the app.** The content (`DS-pg-content`) and state (`DS-pg-state`) substrates are regular
  Postgres tables, and they're the two persisted shapes at V0. *(Re-derived 2026-06-09 per the
  [observability baseline](#observability): the former timeseries shapes (`DS-ts-metrics`,
  `DS-ts-events`) and log shape (`DS-pg-logs`) are surfaces for observability **emission**. The
  host writes structured logs to stdout and sends OTel metrics and events to a configurable
  export, drawn as the external telemetry-egress node `TB-obs-sink`. They are NOT in-app
  Postgres storage. Because generation is separated from storage, the backend is the operator's
  choice, deferred and not in the binary at V0.)*
- **The trust boundary `TB-build-pipeline` is conceptual.** The signing authority operates at
  build time, so the runtime sees the signature and never the key. Who holds the actual key
  material (whether it lives on the deployment node, sits in a hardware security module (HSM),
  is fetched at runtime or is never on the node at all) is the open ADR slot
  `{{P-SigningKeyCustodyHardening}}`. It's Tier C, and the multi-deployment trip-wire of
  `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` activates it.
- **The external LLM is for generative work only. Embeddings and reranking are local (MODIFIED
  2026-07-02 per RC-1, the model-hosting amendment from the retrieval-cluster intake. This
  bullet is the named lagging copy of the brief's external-embedding framing for ELT, reconciled
  here).** Under the amended Hard constraints, mnemra-core MUST NOT host a *generative* LLM.
  Local *non-generative* inference (BGE-M3 embedding and BGE-reranker reranking, which are
  encoder models behind the host-function seam) runs on the host side and never leaves it.

  What calls out to the external provider are the four generative placements of the retrieval
  cluster: chunk-context generation and tag generation at index time, and HyDE query rewrite
  and optional synthesis at query time. Each is gated by policy at the model-egress gate, can be
  disabled individually and is bounded. The zero-egress configuration (all four OFF) is a
  supported V0 configuration. The configuration surface for the API key stays folded into
  `0.1.0` (brief T-5 resolution) and now serves the generative call-outs.

  The DFD below still shows the `DF-embed-call` flow from before RC-1 and the
  `EE-llm-provider` label "(embeddings endpoint)". The retyped elements for the retrieval
  cluster are recorded in
  [P-0014's typed-DFD extension](../adrs/P-0014-retrieval-architecture.md): the four
  `DF-egress-4.x` flows crossing `TB-external-llm`, the `EE-model-artifact-source` entity and
  the new retrieval processes and stores. The diagram and threat tables get redrawn against it
  when that cluster's security review before implementation updates this overview (the named
  follow-up). The prose is reconciled now.

  MCP sampling (`DF-sampling-up`) is a separate path, by which plugins ask the connected
  agent's MCP client to run an LLM completion. The LLM provider that completion uses is external
  to mnemra-core.

## Threats by data-flow element

The Stage 2 terminal security review (2026-05-22) filled this in, following the workspace
threat-modeling skill. Each row is keyed on a typed DFD element ID from above and applies
STRIDE per element. Categories that don't apply to an element type are skipped, not padded.

| Element type | Applicable STRIDE |
|---|---|
| External entities (`EE-*`) | S, R |
| Processes (`P-*`) | S, T, R, I, D, E |
| Data stores (`DS-*`) | T, R, I, D |
| Data flows (`DF-*`) | T, I, D |

The table below adds **Severity** and **Confidence** (0 to 100) to the placeholder columns, as
the workspace threat-modeling discipline requires. Severity is Critical, High, Medium or Low.
The mitigation column cites the Frame's Open ADR Slot IDs (`{{P-XXX}}`) where one already
covers that class of control. New slots are flagged `{{P-XXX — new}}` so they show up as
follow-ups for the Spec stage.

| Element ID | STRIDE | Threat | Severity | Confidence | Mitigation candidate |
|---|---|---|---|---|---|
| `EE-orchestrator-agent` | S | An MCP client process forges an orchestrator identity by presenting a valid token leaked from another agent's keystore or shell history. The host has no way to bind tokens to a specific process. | High | 75 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (token scoping and per-agent token discipline); enforcement of the workspace claim in the token at `P-builtin-auth` |
| `EE-orchestrator-agent` | R | An orchestrator dispatches a destructive verb (bulk delete, for example) and later denies it. Without per-token attribution on every write, the audit trail names the workspace but not the agent that issued it. | High | 80 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` plus the activity-log capability (`0.5.0`), carrying a `(workspace_id, agent_id, session_id)` tuple on every write |
| `EE-specialist-agent` | S | A specialist runs under a delegated session and another specialist sharing the same workspace token impersonates it. The host can't distinguish a sub-agent's identity from the orchestrator's. | Medium | 70 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (per-agent token derivation); the session model is designed for it |
| `EE-specialist-agent` | R | A specialist's destructive write can't be attributed beyond "agent inside workspace X", because the MCP session doesn't name the specialist. | Medium | 70 | Same as `EE-orchestrator-agent`/R |
| `EE-operator` | S | A second user on the deployment host reads the admin token file (file-mode regression, leak through backup tooling, or an accidental world-readable mode after restore) and impersonates the operator. | Critical | 80 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (token rotation, file-mode invariant check at startup); `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` informs the V0 posture for managing secrets; `{{P-SigningKeyCustodyHardening}}` for a production-grade secrets posture |
| `EE-operator` | R | An operator runs a destructive admin operation (`drop-workspace`, force-restore-overwrite) and denies it. The operator's identity is the local UNIX user, with no second factor and no audit trail beyond the OS audit. | High | 75 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (audit log for admin actions; tie destructive operations to a distinct audit event); accepted risk R-0006 if deferred |
| `EE-mnemra-root` | S | A compromised CI environment forges a plugin artifact "signed by mnemra root", and the runtime accepts it because signature verification uses a key the attacker controls. | Critical | 70 | `{{P-SigningKeyCustodyHardening}}` (key isolation; ceremony; offline-root pattern), kept entirely separate from the runtime |
| `EE-mnemra-root` | R | A signing event is non-repudiable only if signing is logged. Without a transparency log of signed plugins, someone could deny that a malicious "core: true" plugin was ever signed. | Medium | 60 | `{{P-SigningKeyCustodyHardening}}` (transparency log; an append-only signing log in the style of sigsum or rekor) |
| `EE-llm-provider` | S | The host fetches embeddings from a TLS endpoint that an attacker has positioned as the configured provider (DNS rebinding, a typo-squatted hostname, injection of an untrusted CA). The embeddings are tampered with, or harvested to reconstruct the content corpus. | High | 70 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` plus a pinning policy for outbound HTTPS (certificate pin or trusted-CA bundle declared in config); the LLM API key surface in `0.1.0` ships a hostname allowlist |
| `EE-llm-provider` | R | The provider could later deny logging request metadata (artifact bodies, fragments or dispatch traces that can be inferred from embedding inputs). The deployment has no independent receipt. | Low | 60 | Accepted risk R-0005 (no leak through telemetry is a dogfood acceptance criterion, not enforced by policy) |
| `P-mcp-handler` | S | A bogus MCP client presents a forged token. The handler accepts it because it doesn't bind the token to an authenticated session and doesn't consult `P-builtin-auth` on every request. | Critical | 85 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (mandatory `DF-auth-check` on every request; token verification per request with replay defense) |
| `P-mcp-handler` | T | An MCP request fed through stdin injects oversized or malformed JSON-RPC that pushes the parser into a non-conforming state, and later requests on the same stream are routed incorrectly. | High | 70 | `{{P-MCPWriteSemantics}}` (input-size cap, fail-shut on framing errors, structured `parse_error` JSON-RPC code); explicit input validation per MCP 2025-06-18. *(Amended 2026-10-29, #4249, ruling #4249 activity 9183: a line that isn't valid JSON is answered with JSON-RPC `-32700`, `id` null, and the session stays open, so a framing error doesn't fail shut. Only a line over the input-size cap ends the session. The host doesn't send that reply yet; #4323 adds it. [P-0012](../adrs/P-0012-plugin-runtime-and-mcp-sdk.md) §Amendment 2026-10-25 (MCP protocol revision).)* *(Refined 2026-10-29, #4249 activities 9244 and 9258: read "a framing error" in the note before this one as "a malformed line", meaning a line that isn't valid JSON. A line over the input-size cap is a framing fault too, and it does fail shut. An empty line isn't a message and gets no reply.)* |
| `P-mcp-handler` | I | A correctly authenticated workspace-A token issues a verb whose handler had a malformed query. Without RLS policy enforcement at V0, workspace-B rows show up in the response. | Critical | 85 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (RLS policy enforcement in V0.1+; column shape at V0). Before then: a lint and integration test in the host-function surface requiring workspace scope on every query |
| `P-mcp-handler` | D | An adversarial client floods stdio with verbs that hit the most expensive code path (vector search, projection rebuild) over a single connection, with no rate limit. | High | 75 | `{{P-MCPWriteSemantics}}` (rate limit per session; cost-aware queueing). Observability ships from `0.1.0`, so the floor is that it can be detected |
| `P-mcp-handler` | E | An MCP verb invokes a host function meant only for the control plane (a debug-only "dump tokens" verb left exposed by a mis-declared builtin manifest, for example), and the agent gains operator-level capability. | High | 65 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (allowlist from verb to capability; control-plane verbs not exposed via MCP); compile-time enforcement preferred |
| `P-cli-handler` | S | A second process on the host invokes the CLI as the operator user. OS-level checks alone (a UID match) accept it. | Medium | 70 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (admin token mandatory for destructive operations; the OS uid alone isn't a sufficient gate) |
| `P-cli-handler` | T | A CLI argv injection happens when a subcommand interpolates a parameter into a Postgres role-management call (`role-grant`, `workspace-create`) without escaping it. | High | 70 | `{{P-MCPWriteSemantics}}` covers MCP write semantics. The CLI surface needs its own discipline for parameter binding, raised as `{{P-AdminCLIDiscipline — new}}` |
| `P-cli-handler` | E | A dynamic subcommand generated from a malicious or mis-declared plugin manifest exposes a destructive operation (`migrate-overwrite`) on the operator CLI without anyone intending it. | High | 70 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (manifest validation; capability tier on subcommands; destructive operations behind an explicit confirmation gate); only `core: true` on the V0 dogfood path |
| `P-host-fns` | T | A host function writes content using a `workspace_id` supplied by the caller instead of deriving it from the session. A plugin (or builtin) supplies a value the attacker chose and writes into another workspace. | Critical | 90 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` + `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (the host derives `workspace_id` from the session or token; the ABI MUST NOT accept `workspace_id` as a parameter on write paths); a structural invariant |
| `P-host-fns` | I | A read host function returns rows that pass workspace scoping but include columns the plugin's manifest doesn't declare, leaking across content types within one workspace. | High | 70 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (column projection per plugin; the manifest declares readable columns and the host function enforces it) |
| `P-host-fns` | E | A host function intended for a `core: true` plugin (`mnemra.workspace.add_user`, for example) can be called from a non-core plugin because the ABI doesn't key on plugin identity. | Critical | 80 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (host-function allowlist per plugin, keyed on the signed manifest; a non-core plugin's allowlist is a strict subset) |
| `P-host-fns` | R | Traffic for embedding calls (`DF-embed-call`), which carries inputs derived from artifacts, has no structured trail tying which workspace's content went in which external request. | Medium | 65 | [observability baseline](#observability) (an audit event *emitted* for each egress with `(workspace_id, artifact_id, provider_hostname)`; this is on the generation side and lands in the sink the operator chose) |
| `P-migration-handler` | T | Migration writes to substrate tables (`DS-pg-content`, `DS-pg-state`) with a privileged database role. If migration can be re-run, an attacker who can trigger it could mass-corrupt content under cover of "resume from checkpoint." *(Re-derived 2026-06-09: the former `DS-ts-*` and `DS-pg-logs` in-app stores are gone. Migration emits progress and audit telemetry through the egress path, per the observability baseline, and doesn't write it to in-app storage.)* | High | 65 | `{{P-MigrationID}}` + `{{P-CutoverDualWrite}}` (migration gated on the admin-token capability; idempotency keyed on a per-record manifest, not "rerun the whole import") |
| `P-migration-handler` | I | Migration reads source frontmatter that may hold credentials, private-note content or secrets embedded in markdown. If the migration log captures source content (for debugging), the log becomes a sink for sensitive data. | High | 70 | `{{P-MigrationID}}` + [observability baseline](#observability) (the migration log emits only IDs and per-record outcomes, never content; redaction at the emission boundary; the policy is named in the migration spec) |
| `P-migration-handler` | D | A SIGKILL partway through migration leaves the substrate in a partial state. A re-run that didn't consult the per-record progress manifest could process records again and exhaust the connection-pool or disk-space budget. | Medium | 75 | `{{P-MigrationID}}` (per-record progress manifest mandatory; resume reads the manifest first) |
| `P-backup-handler` | I | The backup stream contains every row of every substrate (including tokens, secrets stored as content and dispatch artifacts), so the backup file is a more valuable target than the live database. | Critical | 85 | `{{P-BackupRestore}}` (backup encryption at rest mandatory; key separate from `DS-admin-token`); access control on the `DS-fs-backup` path |
| `P-backup-handler` | T | An attacker with write access to `DS-fs-backup` poisons a backup that a later restore consumes, introducing a malicious admin token, a forged workspace or rewritten `core: true` plugin metadata. | Critical | 80 | `{{P-BackupRestore}}` (backup signed when written; restore verifies the signature; round-trip verification before destructive operations) |
| `P-backup-handler` | D | An adversary triggers continuous backups (exposed through the CLI or a scheduled job) to exhaust disk space, which makes the substrate read-only and leaves the host degraded. | Low | 60 | `{{P-BackupRestore}}` (rate limit on backup triggers; disk-space precondition check) |
| `P-health-handler` | I | The detail body of a health endpoint leaks substrate state to an unauthenticated probe (extension list, which tables exist, workspace count). | Medium | 70 | [observability baseline](#observability) (health response shape: the listener binds only to loopback at V0, so **loopback IS the gate** and no non-loopback caller can reach the detail body; named trip-wire: if the listener ever binds non-loopback, admin-token gating on the detail body becomes required) |
| `P-health-handler` | S | The health endpoint is unauthenticated and shares a transport with MCP. A load-balancer probe could be fabricated and used as an oracle for substrate state. | Low | 55 | [observability baseline](#observability) (a separate handler binding for `/health`, the first API, on a dedicated loopback-only listener; it isn't on the MCP transport at V0, since that transport is stdio) |
| *(Amended 2026-10-19 r3, #4018. The two `P-health-handler` rows above are retargeted, not orphaned: the element is split, as described in the r2 retype subsection.)* `P-readiness-handler` | I | The same leak as the first of those rows, now in the `checks` body of `GET /ready` (clause statuses, reasons, guidance). | Medium | 70 | The loopback-only bind is still the gate. The MCP surface gets only the coarse `host_not_ready` (spec R-0118-h), and the non-loopback trip-wire carries over (R-0004-g). *(Amended 2026-10-29, #4412, ruling 9279: the gate is now the host's uid, not the loopback bind. The listener is a `0600` unix socket in a `0700` per-uid directory with a peer-uid check (spec R-0004-g as amended, HS-1 to HS-4), and the trip-wire is HS-6.)* |
| `P-liveness-handler`, `P-readiness-handler` | S | The same fabricated-probe oracle as the second of those rows, now on two routes. | Low | 55 | The listener is loopback only. `/health` carries no substrate state at all (R-0118-e), so a fabricated liveness probe is worth nothing as an oracle. *(Amended 2026-10-29, #4412, ruling 9279: the listener is the owner-only socket, so a fabricated probe can come only from the host's own uid.)* |
| *(Amended 2026-10-29, #4412. Extends the r3 `P-readiness-handler` I row above to cover `connection_target`, spec R-0118-f as amended 2026-10-29; Warden, #4412 activity 9265.)* `P-readiness-handler` | I | `GET /ready` now carries `connection_target` (the host or socket directory, the port, the database, `sslmode`, and the server and pgvector versions), and its `credential_file_rejected` reason already carries the password file's `path` (R-0119-b). A process on the same host under another uid can read both from the unauthenticated loopback listener. That tells it the target for the local-transport spoofing row in the operator-instance retype below (a process that binds the port or creates the socket first). | Medium | 72 | **OPEN, for the maintainer.** The options: (a) accept, by amending this row and adding an accepted-risk line naming the single-user-host assumption, that no process under another uid runs on the host; or (b) mitigate, by moving the `/health`, `/ready` and `/metrics` listener to a `0600` unix socket under the per-user runtime directory, which amends R-0004-g and retires `MNEMRA_HEALTH_PORT`. Mnemra is planned to go multi-user, so the premise of (a) is time-limited. No option is recommended here; the choice is the maintainer's. **RULED 2026-10-29 (#4412 activity 9279, "Owner-only socket"): closed by the `0600` owner-only socket.** The listener is a unix-domain socket at `0600` in a `0700` per-uid directory, and a connection whose peer uid isn't the host's is closed without a byte sent (spec R-0004-g as amended, HS-1 to HS-4). So a process under another uid reads neither `connection_target` nor the `path`. Not chosen: (a), whose premise expires when mnemra goes multi-user; and dropping `connection_target`, which reverses part of SG-4 (ruling 9187). There's a new residual risk, rated Low, awaiting the maintainer's sign-off with this amendment: on a shared Linux host without `XDG_RUNTIME_DIR`, another uid can create `/tmp/mnemra-<uid>` first. The host then exits naming the owner check (HS-1). That failure is loud and affects only availability, and the deployment document names `XDG_RUNTIME_DIR` or `MNEMRA_HEALTH_SOCKET` as the remedy. *(Amended 2026-10-29, #4412, round 2 (Bolt F2; maintainer ruling 2026-10-29, #4412 activity 9343 item (3)): "closed by the socket" held only for the `/ready` body, because the readiness `INFO` lines also carried `connection_target` to stderr and whatever collects it. Those lines no longer carry it (spec R-0118-j as amended), so the row is closed for both. The residual named above is now its own D row below, signed off at 9343 (2).)* |
| *(Added 2026-10-29, #4412; Warden, #4412 activity 9265.)* `P-metrics-handler` | I | An unauthenticated scrape reads `host_ready{clause}`, `instance_check_total`, `instance_check_duration_seconds` and `seconds_since_last_ok`. That reveals whether the host is serving, its first failing clause and the check history. | Low | 75 | Loopback-only bind (R-0004-g). Label values come from closed sets compiled into the binary, never from a request, the configuration or `connection_target`, with `\`, `"` and newline escaped (R-0118-j as amended 2026-10-29). The non-loopback trip-wire names `/metrics`, and behind it an unauthenticated caller gets `401` with an empty body (R-0004-g as amended 2026-10-29). *(Amended 2026-10-29, #4412, ruling 9279: only the same uid can scrape now. The owner-only socket with a peer-uid check replaces the loopback bind (R-0004-g as amended, HS-1 to HS-4), and HS-6 replaces the non-loopback trip-wire. A separate scraper needs a proxy running as the host's uid (R-0118-j as amended), and that proxy then carries this exposure to whatever reaches it.)* |
| `P-metrics-handler` | D | The listener accepts one connection at a time, each bounded by the 10 s `CONNECTION_DEADLINE` and the 8 KiB request cap (`libs/mnemra-host/health.rs`). A client on the same host that holds a connection open stalls `/metrics`, along with `/health` and `/ready`, so an exec probe with its 2 s client timeout exits `2` (R-0118-d). | Low | 80 | Each route renders from a snapshot of the last completed check and never blocks the async runtime or the check, and the stall ends at the 10 s deadline. Residual risk, with Warden's proposed disposition: accepted (head-of-line blocking by a client on the same host), subject to the maintainer's sign-off with this amendment. *(Amended 2026-10-29, #4412, ruling 9279: only a client under the host's uid can hold a connection open now, so the stall needs a process with the same uid. A connection from another uid is closed at accept without a read (HS-4).)* |
| *(Added 2026-10-29, #4412, round 2; maintainer ruling 2026-10-29, #4412 activity 9343 item (2), signed off as availability-only.)* The health listener's directory (`P-liveness-handler`, `P-readiness-handler`, `P-metrics-handler`) | D | On a shared host without `XDG_RUNTIME_DIR`, another uid creates `/tmp/mnemra-<uid>` before the host's first run. The host refuses the directory and exits on every start. In a sticky `/tmp` the squat persists across restarts until a reboot or a `/tmp` cleanup. It discloses nothing and grants nothing. | Low | 80 | The host checks the directory's owner and mode, and its parent's owner and sticky bit, and exits with a line naming the squatter's uid (spec R-0004-g HS-1, as revised). The deployment document names the squat and its remedy, `MNEMRA_HEALTH_SOCKET`. The maintainer accepted the residual risk at 9343 (2) as affecting availability only. |
| `P-instance-check` | I | The check's `instance_check` log record carries clause statuses and guidance to the sink for structured logs. | Low | 60 | It never carries credentials or the secrets in the URL (R-0117-i `detail` rule, R-0119-a logging rule). The sink is the operator's (R-0004-d). |
| `P-plugin-runtime` | T | A WASM module exploits a primitive for escaping the Wasmtime sandbox. That's rare, but sandbox integrity is the load-bearing assumption and exactly what IO-free plugins buy. Host invariants are violated. | High | 50 | `[P-0007-plugin-resource-limits](../adrs/P-0007-plugin-resource-limits.md)` + `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` (Wasmtime version pinned and tracked in the software bill of materials; only `core: true` at V0; supply-chain review on Wasmtime upgrades); see also `{{P-SigningKeyCustodyHardening}}` for production-grade supply-chain hardening |
| `P-plugin-runtime` | E | A load-time error path skips a plugin's signature verification (for example "key not loaded yet, defer to background"), and the plugin runs before verification finishes. | Critical | 70 | `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` (verification is synchronous on plugin load; load fails closed; there's no "verify-async" path) |
| `P-plugin-runtime` | D | A plugin loops forever or allocates without bound. Without kill-and-replace from the pool, the host hangs on the verb. | Medium | 70 | `[P-0007-plugin-resource-limits](../adrs/P-0007-plugin-resource-limits.md)` (fuel and memory budget per instance; pool kill-and-replace; timeout per verb) |
| `P-plugin-runtime` | R | A plugin failure (panic, sandbox abort) isn't durably attributed to a specific plugin, version and signature, so the operator can't tell which artifact misbehaved across deployments. | Medium | 60 | `[P-0007-plugin-resource-limits](../adrs/P-0007-plugin-resource-limits.md)` + [observability baseline](#observability) (an event stream per plugin instance, *emitted* with the signed artifact's identity; this is the generation side, and durability belongs to the sink the operator chose) |
| `P-plugin-instance` | E | A plugin requests a host function (`DF-host-fn-call`) outside the surface its manifest declares. If the host checks permission at call time and loaded the manifest laxly, the plugin gains a capability it didn't declare. | Critical | 80 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (the host-function surface declared in the manifest is compiled into the per-instance allowlist; calls outside it fail at the WIT boundary, not in the body of the host function) |
| `P-plugin-instance` | T | A plugin returns bytes crafted to defeat the host's parsing of plugin output (NUL bytes that desynchronize a downstream JSON serializer, or oversized fields that cause denial of service in a projection rebuilder, for example). | High | 65 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (the host validates plugin output against the schema declared in WIT; size caps per field; the parser fails shut on a schema mismatch) |
| `P-plugin-instance` | I | A plugin uses `DF-sampling-up` (MCP sampling: plugin → host → the MCP client's LLM) to move content from one workspace into a prompt that the connected agent's LLM provider sees, even though the plugin had no outbound network. | High | 75 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (the manifest declares `sampling: allowed/denied`; if allowed, the content fields the plugin can put in prompts are restricted by type). With third-party plugins in V0.1+ this becomes Critical |
| `P-builtin-auth` | S | The auth builtin accepts a token whose signature is valid against a previously trusted key that wasn't fully rotated out, so tokens signed with the old key still work after rotation. | High | 70 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (OIDC AS per deployment via RFC 9728; key rotation with an explicit cutover; old keys are removed and don't coexist) |
| `P-builtin-auth` | E | A bug in extracting the workspace claim falls back to the `default` workspace when the claim is absent, giving any authenticated token access to the dogfood workspace. | Critical | 80 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (the workspace claim is mandatory; its absence is a hard authentication failure, not a default; a structural invariant) |
| `P-builtin-workspaces` | E | A verb for creating or deleting workspaces is exposed to non-admin tokens because the builtin authorizes on the presence of a workspace claim instead of a distinct admin scope. | Critical | 75 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (workspace lifecycle operations require admin scope; admin-scope tokens are a strict superset, distinguished by claim) |
| `P-builtin-projects` | I | Project metadata (project names, repo paths, references from dispatch time) can be queried across tenants before RLS policy enforcement. The structural `workspace_id` column is there, but no policy filters reads. | High | 75 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (RLS policy enforcement is V0.1+. Until then, at V0: a manual scope check on the host side on every read path, with lint coverage for its absence) |
| `P-builtin-agents` | R | An agent registration recorded the wrong principal (mis-mapped from the token), so later actions are attributed to the wrong agent identity. The audit log records the action but not the discrepancy. | Medium | 60 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (agent identity is derived canonically at registration; a mismatch raises a structured error instead of registering silently) |
| `DS-pg-content` | T | A write in the style of SQL injection, through a host function that interpolates a content field into a query body. Content-typed columns aren't the obvious vector; metadata-typed columns (tag name, for example) are. | Critical | 70 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` + `[P-0001-storage-layout](../adrs/P-0001-storage-layout.md)` (parameterized queries only; metadata fields normalized and length-capped; tighter types at the host-function boundary) |
| `DS-pg-content` | I | Direct database access from a process other than `P-host-fns` (a misconfigured backup tool with a read-anywhere role, an operator with full Postgres credentials, a future read replica without RLS) returns rows across workspaces. | High | 75 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (the RLS column shape ships in V0; policy enforcement in V0.1+). On the deployment side: a separate least-privilege database role per host process |
| `DS-pg-content` | R | Content deletions or modifications aren't recorded with snapshots of the prior value, so a destructive operation issued by an operator can be repudiated as "the agent did it." | Medium | 65 | `[P-0001-storage-layout](../adrs/P-0001-storage-layout.md)` + `{{P-FKPreservation}}` (immutable activity log for each write; prior values captured for destructive operations; ties to the `0.5.0` activity log) |
| `DS-pg-content` | D | A pathological projection rebuild, triggered by a content write, storms the substrate and blocks reads on `DS-pg-projections` (and indirectly on `DS-pg-content`, through foreign-key consistency checks). | Medium | 65 | `{{P-ProjectionRebuild}}` (rebuild queueing; backpressure; an out-of-band rebuild path) |
| `DS-pg-state` | T | State writes from a builtin (agent-session state, for example) interleave with concurrent CLI writes (admin token rotation, for example) and produce torn state that no constraint catches. | Medium | 65 | `{{P-MCPWriteSemantics}}` (optimistic concurrency control or transactional discipline on the state shape; only constraint-checked writes) |
| `DS-pg-projections` | I | A projection holds denormalized content from multiple tenants (a vector index over content that isn't partitioned by workspace), and a query reaches it by accident. | High | 70 | `{{P-ProjectionRebuild}}` + `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (projections partitioned by workspace; vector indexes keyed on `(workspace_id, vector)`) |
| `DS-ts-metrics` (emitted metric records) | I | Emitted metric records include verb names, argument shapes (low-cardinality sketches) and counts per tenant. A sink that mixes tenants leaks usage patterns between them. | Medium | 65 | [observability baseline](#observability) (`workspace_id` on every emitted metric record; the tenant dimension is set at emission, so the operator's sink can partition on it, and there's no in-app hypertable to query across); `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (admin-tier visibility kept distinct) |
| `DS-ts-events` (emitted event records) | T | Event shapes evolve without control (new event types from new capability families), and downstream consumers misread old events when types are reused. | Medium | 60 | [observability baseline](#observability) (versioned event schema with an `event_version` field, an invariant on the emission side; only backward-compatible additions without an explicit migration) |
| `DS-ts-events` (emitted event records) | I | Dispatch events capture content fragments in their description or payload. The dogfood acceptance criterion against telemetry leaks is a check, not a structural barrier. | Medium | 70 | Accepted risk R-0005 at V0 (dogfood acceptance criterion); [observability baseline](#observability) (typed event payload with content IDs only, never bodies; set at emission, so it holds whatever the sink) |
| `DS-pg-logs` (emitted stdout logs) | I | Emitted logs include token fragments, query strings with personal data, or stack traces with workspace identifiers. Tailing logs to debug then leaks across tenants if the logs aren't scoped by workspace. | Medium | 70 | [observability baseline](#observability) (`workspace_id` on every emitted log record that's scoped to a tenant; redaction of high-entropy strings where logs are emitted or written, on the emission side, regardless of sink) |
| `DS-admin-token` | I | A backup process whose role can read everything reads the admin token file and writes the token into the backup stream in clear text, so the backup file carries the admin secret. | Critical | 80 | `{{P-BackupRestore}}` (a path policy excludes secrets from backups, or backups are encrypted with a separate key rather than the admin token) |
| `DS-admin-token` | T | A second process on the host (a misbehaving config tool, for example) overwrites the admin token file. The host accepts the new token because it reads the file on demand. | High | 70 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (the token file's inode is pinned at startup; a modification fails shut, and rotation is an explicit operation) |
| `DS-admin-token` | R | An operator's rotation of the admin token isn't logged in structured form, so rotation events can't be audited afterwards. | Low | 60 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (rotation is a CLI verb that emits a structured rotation event, sent where the [observability baseline](#observability) says, and writes the activity log) |
| `DS-mnemra-root-key` | I | The signing key lives on the deployment node (the V0 dogfood position). Anyone who can read files on the host recovers it and can then sign forged `core: true` plugins. | Critical | 85 | `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` (V0: on the build host's disk, for dogfooding only; the multi-deployment trip-wire fires `{{P-SigningKeyCustodyHardening}}`); `{{P-SigningKeyCustodyHardening}}` (key NOT on the deployment node: offline root plus a certificate per release, or backed by an HSM) |
| `DS-mnemra-root-key` | T | Even with offline custody, an intermediate signing key on the build pipeline that is trusted transitively (the sub-CA pattern) could be tampered with if the pipeline is compromised. | High | 60 | `{{P-SigningKeyCustodyHardening}}` (integrity invariants for the build pipeline; signed pipeline configuration; attestation of the signing environment) |
| `DS-source-taskdb` | T | The migration source is meant to be read-only. If migration writes back to it (to mark records "migrated", for example), an attacker who can modify the source task database during migration can replay or rewrite migrated records. | High | 70 | `{{P-MigrationID}}` (the source is strictly read-only; the migration manifest lives on the mnemra side; "migrated" markers are kept out of band, not as state in the source) |
| `DS-source-corpus` | I | Source markdown frontmatter holds arbitrary content. If migration logs source paths and titles verbatim, readers of the log may see internal project codenames or sensitive identifiers that were never meant to appear in operational telemetry. | Medium | 65 | `{{P-MigrationID}}` + [observability baseline](#observability) (the migration log emits derived IDs only; if resume needs source paths, they're hashed in the emitted log lines) |
| `DS-fs-backup` | I | Backups contain the whole substrate (tokens, secrets, content). That's the same exposure as the live database, plus offline access. | Critical | 85 | `{{P-BackupRestore}}` (encryption at rest mandatory; key custody separate from the substrate; explicit ACLs on backup files) |
| `DS-fs-backup` | T | An adversary swaps in a poisoned backup, and restore consumes it without checking integrity. | Critical | 80 | `{{P-BackupRestore}}` (the hash of the backup manifest is verified before restore; a signed manifest if custody of the backup key allows) |
| `DF-mcp-stdio` | T | Stdio framing doesn't describe itself. A man in the stream (a wrapper process the agent invoked, for example) modifies request or response bytes after the handshake. | Medium | 60 | `{{P-MCPWriteSemantics}}` (transport hardening: stdio at V0 trusts the process that spawned it; streamable-HTTP in V0.1+ ships TLS) |
| `DF-mcp-stdio` | I | The same wrapper can observe content responses. With stdio at V0 there's no confidentiality at the transport level. | Medium | 60 | Accepted risk R-0003 (stdio only at V0; transport confidentiality lands with `{{P-MCPWriteSemantics}}` and streamable-HTTP in V0.1+) |
| `DF-host-fn-call` | T | Host-function arguments arrive as raw bytes that the host trusts to be well typed. A plugin crafts a struct shape that exploits a deserializer on the host side (an enum with an unexpected discriminant, for example). | High | 65 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (only types defined in WIT; generated bindings on both sides; size-bounded fields) |
| `DF-host-fn-call` | I | A host function returns content (search results, for example) whose rows were filtered by `workspace_id` after the database read instead of in the WHERE clause. A query plan change or bug brings up foreign rows that the filter then drops, and a row-count metric placed in between leaks counts across workspaces. | High | 65 | `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)` (the workspace filter must be in the WHERE clause; a lint enforces it; metric exports redact row counts into buckets per workspace) |
| `DF-sampling-up` | T | A plugin shapes prompt content so that, when the connected agent's MCP client runs the completion, the LLM emits a destructive verb that the orchestrator then executes (prompt injection through the plugin surface). | High | 70 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (being allowed to sample is an explicit manifest capability; at V0 all plugins are `core: true`, so the surface is contained; third-party plugins in V0.1+ raise this to Critical) |
| `DF-sampling-up` | I | The plugin can put arbitrary content in the sampling prompt, including content from other workspace artifacts it's authorized to read. That content then passes through the agent's MCP client to the agent's LLM provider, so it leaves the deployment trust boundary by design. | High | 75 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (typed sampling-prompt fields; content IDs only, not bodies, for references across artifacts; hostname allowlist for the LLM provider) |
| `DF-embed-call` | I | Artifact bodies are sent to an external LLM provider for embedding, so the provider has full access to content by design. | High | 90 | Accepted risk R-0005 (the embedding call to an external LLM is the brief's explicit non-goal exception; the LLM API key surface is in `0.1.0` and a hostname allowlist applies). Compensating measure: a deployment where you bring your own provider |
| `DF-embed-call` | T | A man in the middle on the embedding path could rewrite embedding vectors and poison the vector index. | Medium | 55 | `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` (certificate pinning for the embedding provider; mandatory TLS verification; out-of-band integrity check of the vector index on rebuild) |
| `DF-signing-attest` | T | The signing-attestation flow trusts the build pipeline's claim about its identity, so a compromised pipeline forges an attestation. | High | 60 | `{{P-SigningKeyCustodyHardening}}` (the offline root signs the attestation; the pipeline's identity claims are inputs to the attestation, not the attestation itself) |
| `DF-migration-write` | T | Migration writes interleave with concurrent CLI or MCP writes during cutover (the brief's dual-write window), and content diverges between source and substrate. | Critical | 70 | `{{P-CutoverDualWrite}}` (cutover has a single writer; the migration window holds an exclusive lock or runs before cutover; an explicit "no concurrent writes" gate) |
| `DF-key-custody` | I | If key material ever flows from the build pipeline to the deployment node, both the network transit and the storage at rest can leak it. | High | 70 | `{{P-SigningKeyCustodyHardening}}` (the key NEVER flows to the deployment and the runtime sees only the signature; or HSM-backed where applicable) |

## Trust boundaries

The Stage 2 terminal security review (2026-05-22) filled this in. A **Threats at crossing**
column is added to the placeholder columns. It holds references by element ID and STRIDE
letter into the threats-by-element table. How trust assumptions change at each crossing is
given under Authentication and Authorization.

**Canonical TB enumeration.** This table is the canonical source for mnemra-core's set of
trust boundaries. The DFD lives here and the TB table sits next to it, so this overview (not
the Frame) owns the list. The Frame doc carries a steady-state subset of eight boundaries for
Frame-level prose. This overview adds two boundaries scoped to migration and backup
(`TB-fs-source`, `TB-fs-backup`), for a core set of nine rows.

**A tenth row, `TB-obs-sink`, is a *deferred, egress-only* boundary added 2026-06-09 (the
[observability baseline](#observability)).** At V0 the host EMITS telemetry to stdout and
OTel, and there's no in-app observability store. The external sink is chosen by the operator
and *deferred*, since generation is separated from storage. The row models the point where
telemetry leaves the host. It isn't a storage dependency that exists at V0, and the binary
doesn't need a sink to run. The V0 storage dependency set stays at the nine core boundaries.
`TB-obs-sink` becomes a real dependency only when the operator wires up a sink (the L4
trip-wire).

**An eleventh row, `TB-plugin-store`, was added 2026-07-07 by the plugin-distribution
extension ([P-0023](../adrs/P-0023-plugin-distribution.md); see the dated subsection after the
boundary notes).** It's the zone for the bundle store, between `TB-build-pipeline` and
`TB-mnemra-host`. The store is untrusted by design, and both crossings are verification
surfaces. When the Frame's TB table and this one disagree, this one wins.

| Trust boundary | Crosses | Direction | Authentication | Authorization | Threats at crossing |
|---|---|---|---|---|---|
| `TB-agent-runtime` ↔ `TB-mnemra-host` | `DF-mcp-stdio` (MCP stdio transport) | bidirectional (request and response) | A bearer token is presented per MCP session, and `P-builtin-auth` verifies it against the OIDC AS or the static admin token. **V0:** the static admin token is enough; OIDC verification is V0.1+. | The workspace claim in the token scopes every operation. `P-mcp-handler` checks capability per verb against the plugin manifest. Admin scope is distinct from user scope. | `EE-orchestrator-agent`/S,R; `EE-specialist-agent`/S,R; `P-mcp-handler`/S,T,I,D,E; `DF-mcp-stdio`/T,I |
| `TB-human` ↔ `TB-mnemra-host` | `DF-cli-invoke` (local IPC of the admin CLI); `DF-token-read` (the CLI handler reads the token file) | bidirectional (CLI invocation; structured responses) | A UNIX UID match for CLI invocation. The admin token is mandatory for destructive operations. | Admin scope only; agent-facing CRUD doesn't go through the CLI. Dynamic subcommands are generated from plugin manifests, and V0 ships `core: true` plugins. | `EE-operator`/S,R; `P-cli-handler`/S,T,E; `DS-admin-token`/I,T,R |
| `TB-mnemra-host` ↔ `TB-plugin-sandbox` | `DF-plugin-invoke` (host → plugin); `DF-host-fn-call` (plugin → host) | mediated by the host; calls between plugins always pass through the host | A plugin's identity is that of its signed manifest (signature verified at load). The host derives the session context at invocation. Plugin core does no IO, and its ambient capability is the empty set. | A host-function allowlist per plugin is compiled from the signed manifest into each instance's binding. The host derives `workspace_id` from the calling session, and it's NEVER a plugin parameter on write paths. Sampling, network and filesystem access are declared in the manifest. | `P-plugin-instance`/E,T,I; `DF-host-fn-call`/T,I; `DF-sampling-up`/T,I; `P-plugin-runtime`/T,E,D,R |
| `TB-mnemra-host` ↔ `TB-postgres` | `DF-substrate-rw`, `DF-projection-rebuild`, `DF-migration-write`, `DF-backup-read`, `DF-health-probe` | bidirectional (the host issues queries and receives result sets) | The host process's database user, ideally **with roles separated per host process** (host functions, migration, backup, health probe) and least-privilege grants. | The RLS column shape ships in V0 (`workspace_id` NOT NULL and indexed). RLS **policy enforcement** is V0.1+, so at V0 the structural barrier is the WHERE-clause discipline on the host side (enforced by a lint). | `P-host-fns`/T,I,E; `DS-pg-content`/T,I,R,D; `DS-pg-state`/T; `DS-pg-projections`/I; `DF-host-fn-call`/I |
| **(Amended 2026-10-19 r2, #4018. Retypes the row above in place; `TB-postgres` is now the operator's zone.)** `TB-mnemra-host` ↔ `TB-postgres` | The same five flows, now issued by two credentials: `DF-substrate-rw`, `DF-projection-rebuild` and `DF-health-probe` (serving role: `P-host-fns`, `P-instance-check`, `P-cli-check-db`); `DF-migration-write` (owner role: `mnemra init` only); `DF-backup-read` (no object, because backup is the operator's, spec R-0117-j item 2) | bidirectional; plus `DF-setup-sql` inbound from `EE-operator` (DDL run with operator privilege) and `DF-sighup` from `EE-operator` to `P-instance-check` | **Serving role:** peer authentication over a unix socket after checking the peer uid and socket directory, or SCRAM over `verify-full` TLS (loopback included) with the password from `DS-db-password-serving`. **Owner role:** the same two shapes with `DS-db-password-owner`, held only by `init`. Connection options are built from a closed allowlist; `PG*` variables and `~/.pgpass` have no effect; cleartext and MD5 authentication requests are refused (the mechanism is chosen at implementation time and named). Spec R-0117-f, R-0119. | **Serving role:** DML only; it owns nothing, is a member of nothing and holds none of `SUPERUSER`, `BYPASSRLS`, `CREATEROLE`, `CREATEDB` or `REPLICATION`. This is verified on every check, transitively (R-0117-c). The **owner role** owns the schema and runs migrations under an advisory lock (R-0117-h). *(Amended 2026-12-29, #5168: "DML only" has one exception. On the migrations ledger, `mnemra.schema_migrations`, the serving role holds `SELECT` alone: `mnemra init` takes the other rights away, and the check refuses to serve while the role can write that table. The advisory lock belongs to `init`'s one session and is held until its last change. Spec R-0117-c (4), R-0117-h and R-0118-d as amended 2026-12-28.)* RLS is **in V0** (#3591 ruling 7262; policy template per 7289), with `FORCE ROW LEVEL SECURITY` verified against both the manifest and the catalog (R-0117-e). The instance's own grants, not the host, bound `EE-other-principals` (accepted risk `AR-0013`). | `P-host-fns`/T,I,E; `DS-pg-content`/T,I,R,D; `DS-pg-state`/T; `DS-pg-projections`/I; `DF-host-fn-call`/I; **`DF-health-probe`/S (local transports), `DS-db-password-serving`/I, `DS-db-password-owner`/I, `P-instance-check`/D, `DF-setup-sql`/T, `EE-other-principals`/I,E (see the r2 subsection on typed elements)** |
| `TB-mnemra-host` → `TB-obs-sink` | `DF-telemetry-emit` (egress of structured logs on stdout and OTel metrics and events) | outbound from the host (emission only; nothing is read back) | None at the egress itself. The operator chooses and secures the external sink. The host's emission boundary enforces redaction and keeps content out. | Every record scoped to a tenant is emitted with `workspace_id`, and artifact bodies are never emitted. The operator's sink handles partitioning and retention. *(Re-derived 2026-06-09: generation is separated from storage per the [observability baseline](#observability), so telemetry is emitted and not stored in the app. The threats to the former `DS-ts-*` and `DS-pg-logs` in-app stores are now threats to the emission surface: `DS-ts-metrics`/I, `DS-ts-events`/T,I and `DS-pg-logs`/I, carried in the threats-by-element table.)* | `P-host-fns`/I (no leak at emission); `DF-telemetry-emit`/I |
| `TB-mnemra-host` ↔ `TB-fs-secrets` | `DF-token-read` (the CLI handler reads the admin token); `DF-signature-verify` (the plugin runtime reads the signing key or certificate) | inbound to the host (filesystem reads) | Filesystem ACLs (mode 600) plus an OS uid match. **No second factor at V0.** | The host is the only reader. Secrets are read lazily, on demand. The file mode is checked at startup, and a modification fails shut. | `DS-admin-token`/I,T,R; `DS-mnemra-root-key`/I,T; `P-plugin-runtime`/E (verify-async path) |
| `TB-mnemra-host` ↔ `TB-fs-source` | `DF-migration-read` (a one-time read of the prior tooling's state) | inbound to the host (meant to be read-only) | On the OS side, reads happen as the host process's uid. Logically, the CLI invokes the migration handler under the admin token. | The migration handler is the only reader. The source is **never** written back to, and the migration manifest lives on the mnemra side. | `DS-source-taskdb`/T; `DS-source-corpus`/I; `P-migration-handler`/T,I,D |
| `TB-mnemra-host` ↔ `TB-fs-backup` | `DF-backup-write` (host → backup); restore reads inbound | outbound from the host on write; inbound at restore | On the OS side, writes happen as the backup process's uid. Logically, the CLI invokes the backup handler under the admin token. | The backup handler is the only writer, and restore is gated on admin. **Because they can be accessed offline, backups are worth more to an attacker than the live database.** | `P-backup-handler`/I,T,D; `DS-fs-backup`/I,T |
| `TB-mnemra-host` ↔ `TB-external-llm` | `DF-embed-call` (HTTPS to the embedding provider) | outbound from the host | TLS server identity check; a **hostname allowlist** in config; the provider API key held as a separate secret. | Configuration of the LLM API key per deployment ships in `0.1.0`, and no LLM is hosted in the host (Hard constraint). Hostnames are pinned through config, and certificate validation is mandatory. | `EE-llm-provider`/S,R; `DF-embed-call`/I,T |
| `TB-build-pipeline` ↔ `TB-mnemra-host` | `DF-signing-attest` (signing at build time); `DF-signature-verify` (runtime verification reads only the signature) | inbound to the host (only the signature, at runtime) | At runtime, the signature on the signed artifact is verified against the mnemra root certificate or key (V0 custody per `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)`; production-grade hardening per `{{P-SigningKeyCustodyHardening}}`). The identity of the build pipeline is settled before runtime. | Only `core: true` plugins at V0: the runtime accepts artifacts whose signature chains to the mnemra root. Installing non-`core` plugins is V0.1+ scope and needs a separate trust decision. | `EE-mnemra-root`/S,R; `DF-signing-attest`/T; `DF-key-custody`/I; `P-plugin-runtime`/E |

**Notes on the boundary set.** Two boundaries have particular weaknesses worth spelling out:

- **`TB-mnemra-host` ↔ `TB-postgres`** is the structural fence between tenants. The RLS column
  shape ships in V0, but **policy enforcement is V0.1+**, so at V0 the only enforcement is the
  WHERE-clause discipline in the host-function layer. A lint or test asserting that every read
  path carries a workspace filter is a Spec-stage mitigation that belongs in
  `[P-0009-rls-admin-token](../adrs/P-0009-rls-admin-token.md)`. *(Amended 2026-10-19 r2,
  #4018: "policy enforcement is V0.1+" is superseded. RLS is **in V0** by #3591 ruling 7262
  (2026-10-16), and the fence is now the two-role model plus forced RLS, both **verified on
  every instance check** (spec R-0117-c/-e) instead of assumed. The #3591 batch rewrites this
  note in full; this parenthetical only stops it reading as current.)*
- **`TB-build-pipeline` ↔ `TB-mnemra-host`** is conceptual, because the build pipeline isn't a
  neighbor at runtime. But the choice about key custody
  (`[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` for V0 dogfooding;
  `{{P-SigningKeyCustodyHardening}}` for a production-grade posture) decides whether the
  boundary's asymmetry favors the attacker or the defender. The V0 decision is locked at Tier A
  (`[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)`). The production hardening is
  Tier C (`{{P-SigningKeyCustodyHardening}}`), activated by the multi-deployment trip-wire.

### Distribution extension (2026-07-07 — plugin distribution, [P-0023](../adrs/P-0023-plugin-distribution.md))

The plugin-distribution design ([P-0023](../adrs/P-0023-plugin-distribution.md); spec
[`2026-07-07-plugin-distribution.md`](../../specs/2026-07-07-plugin-distribution.md)) adds a
store zone and the crossings into and out of it. This is the `TB-plugin-store` boundary row:

| Trust boundary | Crosses | Direction | Authentication | Authorization | Threats at crossing |
|---|---|---|---|---|---|
| `TB-build-pipeline` / `TB-mnemra-host` ↔ `TB-plugin-store` | `DF-publish` (builder → store); `DF-fetch` and `DF-referrers` (store → the host's fetch-verify pipeline) | outbound at publish; inbound at fetch | **None at the store, which is untrusted by design.** Trust comes entirely from the package signature (P-0005 root, pinned to the signer key, domain-separated) and from content-address digests recomputed over the bytes received. Metadata supplied by the store (headers, declared sizes, tags) is never trusted. | On the fetch side, a pipeline that checks bounds first (`fetch-within-bounds → verify-package-signature → verify-blob-digests → unpack-within-bounds`, failing closed; [P-0023](../adrs/P-0023-plugin-distribution.md) D4) is the only way to become eligible to load, and resolution is by pinned digest only. On the publish side, signing happens only on the build host (key custody unchanged, [P-0005](../adrs/P-0005-v0-signing-chain.md)). | The new typed elements are below. STRIDE-per-element rows land at this cluster's security review before implementation (following the precedent of P-0014's typed-DFD extension) |

The extension adds these typed elements, which [P-0023](../adrs/P-0023-plugin-distribution.md)'s
threat references use. The drawn DFD and the per-element threat rows get redrawn against them
at the cluster's security review before implementation, the same kind of follow-up as for the
retrieval cluster's P-0014 extension.

| ID | Type | Element |
|---|---|---|
| `EE-plugin-store` | external entity / zone | the store (a self-hosted registry or an `oci-layout` on removable media). It's untrusted by design; trust comes from signatures and digests, never from the store |
| `P-bundle-builder` | process | the tool on the build host that assembles, signs and publishes (spec R-0090), inside `TB-build-pipeline` |
| `P-fetch-verify` | process | the fetch-verify pipeline that checks bounds first, behind the `PackageVerifier` seam (spec R-0083), inside `TB-mnemra-host` |
| `DS-oci-store` | data store | bundle content (outer manifest, blobs, signature referrer) at rest in the store zone |
| `DS-bundle-cache` | data store | the local cache of fetched layouts that the load path reads (where load-path invariant #5 re-validates) |
| `DF-publish` | data flow | builder → store (crosses `TB-build-pipeline` → `TB-plugin-store`) |
| `DF-fetch` | data flow | store → host pipeline (crosses `TB-plugin-store` → `TB-mnemra-host`; this is the surface where bounds are checked first) |
| `DF-referrers` | data flow | enumeration of signature referrers (bounded in count and size, spec R-0084) |

### Operator-instance retype (Amended 2026-10-19 r2, #4018, approved 2026-10-19 (#4018 activity 7800) — [P-0010](../adrs/P-0010-storage-substrate-engine.md) §Amendment 2026-10-19)

**`TB-postgres` is retyped in place** (Warden B1). It was "the single-process cluster the host
owns, reached over a host-owned socket by peer authentication". It's now **the PostgreSQL
instance the operator runs, which is the operator's zone**, and the host reaches it as a client
with two credentials. No second boundary is added. The canonical TB set keeps its count, and the
`TB-postgres` row above carries the r2 retype.

The five typed flows into the zone are kept (`DF-substrate-rw`, `DF-projection-rebuild`,
`DF-migration-write`, `DF-backup-read`, `DF-health-probe`). `DF-health-probe` is now issued by
`P-instance-check` and `P-cli-check-db`, never by the liveness handler. The matching row in the
Frame's steady-state TB table is updated to match. These are the new typed elements, in the style
of the distribution extension above:

| ID | Type | Element |
|---|---|---|
| `TB-postgres` (retyped) | trust boundary / zone | the instance the operator runs. The operator holds superuser authority inside it, and the host holds two non-superuser roles |
| `EE-other-principals` | external entity (inside `TB-postgres`) | other roles, applications or tenants on a shared or managed instance. The instance's grants bound them, not the host (accepted risk `AR-0013`) |
| `P-instance-check` | process (inside `TB-mnemra-host`) | the facts probe plus the decision (spec R-0118-a): serving role, options identical to the pool's, a 10 s deadline, a supervised task and coalesced `SIGHUP`. It's the **only** health-related process that touches the database |
| `P-liveness-handler` | process | `GET /health` on a thread outside the runtime, with a 1 s in-process ping. It never touches the database or the check results (R-0118-e) |
| `P-readiness-handler` | process | `GET /ready`; reads the last **completed** check result and its age; answers `503` on any unmet hard clause, staleness (> 70 s) or drain (R-0118-f) |
| `P-metrics-handler` *(added 2026-10-29, #4412)* | process | `GET /metrics`; renders the R-0118-j metrics from the same snapshot of the last completed check that `P-readiness-handler` reads; never touches the database; answers `200` whatever the readiness |
| `P-cli-check-db` | process (a separate `mnemra` invocation) | the operator's pre-flight: a second client holding a credential, running the same check out-of-process. It's never used as a probe body (R-0118-d/-g) |
| `DS-db-password-serving` | data store (inside `TB-fs-secrets`) | `MNEMRA_DATABASE_PASSWORD_FILE`: `O_NOFOLLOW` plus `fstat` on every read; a `0600` file owned by the host, or a root-owned group-readable Secret mount. A failure means not ready, never an exit (R-0119-b, ruling 7762) |
| `DS-db-password-owner` | data store (inside `TB-fs-secrets`) | `MNEMRA_DATABASE_OWNER_PASSWORD_FILE`: read by `mnemra init` only; the serving host never reads it (R-0119-g) |
| `DF-sighup` | data flow | `EE-operator` → `P-instance-check`: forced retry, reload of the password file and rebuild of the pool. Its only authority is that of an OS signal (R-0118-d) |
| `DF-setup-sql` | data flow | `EE-operator` → `TB-postgres`: the one-time DDL, run with operator privilege, that `check-db --setup-sql` prints (two roles, grants, `CREATE EXTENSION`), with no password literal (R-0118-d) |
| `DF-db-password-read` | data flow | host processes → the credential files, with reads checked on the file descriptor |
| `DF-ready-read` | data flow | `P-readiness-handler` → `P-instance-check`: an in-process read of the last completed result, with no database access |

**Threats at the retyped crossing.** These are STRIDE per element, done at design time under
P-SecurityLayered (the principle that security defaults compose in layers across supply chain,
design, change and runtime). A `threat-modeling` pass by Warden over this retype is required
before the gate, and it wasn't run in the authoring session.

| Element | STRIDE | Threat | Severity | Mitigation |
|---|---|---|---|---|
| `DF-health-probe`, `DF-substrate-rw` over a **local** transport | S | Neither loopback TCP nor a unix socket authenticates the server. A process on the same host that binds the port or creates the socket first receives the host's password or traffic. The client library answers cleartext and MD5 password requests and uses no SCRAM channel binding (Warden, MEASURED sqlx-postgres 0.9.0 `sasl.rs:14`, `establish.rs:74-98`). | High | **Mitigated, not accepted** (ruling 7771). A password only ever travels over `verify-full` TLS, loopback included. A socket is used only with peer authentication after a peer-uid check (uid = owner of the socket directory; no group or other write bit on the directory, with no sticky exception). Two mechanisms are chosen at implementation time: the form that checks on the same connection before the first byte, and the refusal of cleartext and MD5 (sqlx 0.9 writes the startup packet with no hook). Each is pinned as a named expected failure visible in the gate (spec R-0120-h). See spec R-0117-f, R-0119-c/-d. *(Amended 2026-10-29, #4412, ruling 9279: the health listener that exposed this row's target through `connection_target` can now be reached only by the host's own uid (spec R-0004-g as amended), so a process under another uid no longer learns the target from it. The threat and mitigation in this row are otherwise unchanged.)* |
| the same over **remote** TCP | S, T, I | the instance is spoofed or intercepted | High | `verify-full` against the operator's CA; `pg_stat_ssl` verified after connecting (R-0117-f) |
| `DS-db-password-serving`, `DS-db-password-owner` | I | the credential is disclosed through a world-readable mount, a symlink swap, the environment, argv, SQL history or logs | High | an `fstat` on the file descriptor on every read, `O_NOFOLLOW`, no world read; the password is never in the URL or `PG*` variables (which are scrubbed), never in `--setup-sql` output (`\password` is used) and never logged; only `init` reads the owner file (R-0119-a/-b/-g) |
| the serving role (`P-host-fns`, `P-instance-check`) | E | a serving role with too many privileges, ownership or memberships turns a query bug in the host into a cross-tenant read or a schema change | Critical | attributes, ownership and transitive membership are verified on every check against an empty allowlist; forced RLS is reconciled against the catalog; the serving role can't alter tables it doesn't own (R-0117-c/-e). The two-role model removes the first draft's `NO FORCE` residual |
| `P-instance-check` | D | a checker that is wedged, has panicked or stopped silently leaves a stale `met` in place, or a slow instance stalls the check | Medium | a deadline per check; a supervised task that reports a synthetic `unverifiable` on restart; staleness withdraws readiness at 70 s; the `seconds_since_last_ok` metric (R-0118-a/-f/-j) |
| `TB-postgres` as a dependency | D | the instance is unavailable at boot or while serving | Medium | not ready, without a restart loop; bounded backoff; `storage_unavailable` with a 5 s bound on acquiring a connection; an extra check out of cycle on error (R-0118-b/-c/-m) |
| `DF-setup-sql` | T | the operator's DDL grants more than the printed SQL (a `BYPASSRLS` here, a membership there) | High | the host verifies the result instead of trusting the step (R-0117-c); the printed SQL is the documented path, exercised in CI (R-0120-g) |
| `EE-other-principals` | I, E | another principal on a shared or managed instance reads or alters the host's database | High | **out of model**: accepted risk `AR-0013` (ruling 7771). The host's own grants follow least authority (R-0117-c), and the deployment document names the obligations about exposure (R-0117-j items 6, 8) |
| `EE-operator` | R | operator actions on the instance | Medium | the operator's own audit (`EE-operator`/R, unchanged) |

One case is out of model and signed off (ruling 7771): a hostile operator, since the operator
owns the data by construction (`AR-0013`). The accepted-risk register below gains `AR-0011` to
`AR-0013` for this amendment (Warden B2). The rest of the register sweep (the triggers for
R-0003, R-0007 and R-0010) stays inside the batched #3591 amendment (maintainer ruling
2026-10-16, #3591 activity 7321). The operator obligations that the host can't verify are a
named delegation (spec R-0117-j), and items 1 to 3 of it are the accepted risk `AR-0011`.

### Test substrate (Amended 2026-10-22, #4119 — threat-modeled test substrate, spec R-0120)

**Why it's here.** The typed DFD for the test substrate lives in this file, beside the
operator-instance retype, for two reasons. First, `TB-test-postgres` is the same kind of zone as
the retyped `TB-postgres`: a server mnemra doesn't run, here holding a throwaway population.
Second, the Frame for tier-2 CI (`docs/intent/ci-flake-tier2-shared-engine-frame.md`) carries a
banner saying nothing below it is edited, so this file is where later reviews can annotate a
single diagram. `TB-test-postgres` is a **separate** boundary from `TB-postgres`, so roles used
only for tests never appear inside the production zone.

**Source.** The diagram comes from the #4119 threat model (Warden, 2026-10-22, finding F-1; IDs
per its finding F-3, in a namespace disjoint from the `TB-*` and `DF-*` names above). It's drawn
for the design as amended by spec R-0120
(`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`) on 2026-10-22, which changes the threat
model's draft in three places:

- the scan cache for the production store and its read flow are gone, because the store guard is a name allowlist (R-0120-a(8));
- the superuser location (the directory that holds the superuser credential) is named (R-0120-a(1));
- the fresh-machine job is a second instance of `TB-ci-job`, with its own container and no test binary (R-0120-g).

```d2
direction: right

TB-github-platform: {
  label: "TB-github-platform (log service, masking, GITHUB_ENV processing)"
  DS-ci-logs: { label: "DS-ci-logs\n(PUBLIC job logs)"; shape: cylinder }
  EE-github-runner: { label: "EE-github-runner\n(hosted VM provider)" }
}

TB-ci-job: {
  label: "TB-ci-job (one runner VM, one uid, docker group: every step is one trust zone, accepted risk AR-0014)"
  P-ci-steps: { label: "P-ci-steps\n(cert gen, container start, password gen,\nadd-mask, setup SQL incl. IS_TEMPLATE,\nsuperuser-location write, GITHUB_ENV export, docker logs)" }
  EE-third-party-actions: { label: "EE-third-party-actions\n(checkout, toolchain, caches, installers;\ntag-pinned, #4153)" }
  DS-github-env: { label: "DS-github-env\n(GITHUB_ENV / GITHUB_OUTPUT files)"; shape: cylinder }
  DS-tls-material: { label: "DS-tls-material\n(CA cert; CA key deleted; server key/cert)"; shape: cylinder }
  DS-su-location: { label: "DS-su-location\n(~/.config/mnemra/test-superuser/, 0700:\nurl + 0600 password)"; shape: cylinder }
  TB-ci-container: {
    label: "TB-ci-container (server uid; reachable by docker exec)"
    EE-container-image: { label: "EE-container-image\n(pgvector/pgvector@sha256)" }
  }
}

TB-contributor-tree: {
  label: "TB-contributor-tree (the just ci process tree, one OS uid; local or in TB-ci-job)"
  P-just-ci: { label: "P-just-ci\n(preflight: harness URL, no superuser or PG* var;\nrun-id export; chain; EXIT trap:\nleftover check, teardown, GATE leaked-objects)" }
  P-cargo-build: { label: "P-cargo-build\n(cargo, rustc, build scripts, proc-macros)" }
  P-teardown-executor: { label: "P-teardown-executor\n(non-default workspace binary, no argument;\nrefuses bad run id, URL or PG* before connecting;\nharness parse + role checks, datdba before drop,\ndir identity before remove; one teardown_report)" }
  P-test-binary: {
    label: "P-test-binary (each Postgres test binary)"
    P-shared-fixture: { label: "P-shared-fixture\n(parse in harness mode, PG* refusal,\nrole-authority allowlist, name-allowlist store guard,\nrun roles + self-grant, pw files, per-binary DB drop)" }
  }
  TB-gated-cell: {
    label: "TB-gated-cell (ENV-INHERITANCE boundary only, not an OS boundary)"
    P-gated-su-recipe: { label: "P-gated-su-recipe\n(reads DS-su-location, builds without,\nexecs with env; never exits 0 on a skip)" }
    P-gated-su-cell: { label: "P-gated-su-cell\n(instance_check_privileged:\naccessor, superuser pool)" }
  }
  TB-host-under-test: {
    label: "TB-host-under-test (env_clear + explicit list)"
    P-spawned-host: { label: "P-spawned-host\n(production binary; serving role,\nor superuser in the R-0117-c case)" }
  }
  DS-procfs: { label: "DS-procfs\n(/proc/<pid>/environ same-uid; cmdline)"; shape: cylinder }
}

TB-shared-tmp: {
  label: "TB-shared-tmp (OS temp dir; on Linux a shared /tmp, INFERRED)"
  DS-run-dir: { label: "DS-run-dir\n(<tmp>/mnemra_test_<run>/, 0700)"; shape: cylinder }
  DS-pw-files: { label: "DS-pw-files\n(run-scoped owner/serving plaintext, 0600)"; shape: cylinder }
}

TB-test-postgres: {
  label: "TB-test-postgres (the contributor's server, or the CI container's)"
  EE-pg-server: { label: "EE-pg-server\n(contributor- or CI-run server, PostgreSQL >= 16)" }
  DS-pg-instance: { label: "DS-pg-instance\n(pg_database, pg_roles, template,\ntest DBs, other runs' objects)"; shape: cylinder }
  DS-pg-server-log: { label: "DS-pg-server-log\n(STATEMENT lines on error;\nSCRAM verifiers, never plaintext)"; shape: cylinder }
  EE-other-lane: { label: "EE-other-lane\n(concurrent run, same server)" }
}

DS-run-dir-record: { label: "DS-run-dir-record\n(location record, the locator's record branch only;\nowner-only, opened without following links;\nwhere it lives is task #4164's)"; shape: cylinder }

EE-contributor: { label: "EE-contributor\n(runs just ci; owns env)" }
EE-other-local-user: { label: "EE-other-local-user\n(multi-user Linux host)" }
EE-pr-author: { label: "EE-pr-author\n(test code under test)" }

EE-contributor -> TB-contributor-tree.P-just-ci: "DF-01 env: harness URL (userinfo pw), MNEMRA_TEST_RUN_ID"
TB-contributor-tree.P-just-ci -> TB-contributor-tree.P-cargo-build: "DF-02 inherited env"
TB-contributor-tree.P-just-ci -> TB-contributor-tree.P-test-binary: "DF-03 inherited env + run id"
TB-contributor-tree.P-cargo-build -> TB-contributor-tree.P-teardown-executor: "DF-23 build, after the preflight and before the trap and the chain"
TB-contributor-tree.P-just-ci -> TB-contributor-tree.P-teardown-executor: "DF-24 EXIT trap spawn: inherited env: harness URL (userinfo pw), run id; no argument"
TB-contributor-tree.P-teardown-executor -> TB-test-postgres.DS-pg-instance: "DF-25 TLS verify-full to postgres db, harness role: role checks, parse + datdba, DROP DATABASE WITH (FORCE), DROP ROLE"
TB-contributor-tree.P-teardown-executor -> TB-shared-tmp.DS-run-dir: "DF-26 locate (the fixture's locator), check identity, remove"
TB-contributor-tree.P-teardown-executor -> TB-github-platform.DS-ci-logs: "DF-27 teardown_report, parsed-field messages"
TB-contributor-tree.P-teardown-executor -> TB-contributor-tree.P-just-ci: "DF-28 stdout and exit status: the teardown_report the trap's closed outcome set decides on"
TB-contributor-tree.P-test-binary.P-shared-fixture -> DS-run-dir-record: "DF-29 run-dir location: written by the first acquirer, read by later acquirers (record branch only)"
DS-run-dir-record -> TB-contributor-tree.P-teardown-executor: "DF-30 run-dir location read (record branch only)"
TB-ci-job.DS-su-location -> TB-contributor-tree.TB-gated-cell.P-gated-su-recipe: "DF-04 su URL + file path (not env)"
TB-contributor-tree.TB-gated-cell.P-gated-su-recipe -> TB-contributor-tree.TB-gated-cell.P-gated-su-cell: "DF-05 exec env: su URL + su pw file path"
TB-contributor-tree.P-test-binary.P-shared-fixture -> TB-shared-tmp.DS-run-dir: "DF-06 mkdir, pw files"
TB-contributor-tree.P-test-binary.P-shared-fixture -> TB-test-postgres.DS-pg-instance: "DF-08 TLS verify-full to postgres db, harness role: name allowlist, sweep, CREATE ROLE ... PASSWORD '<SCRAM verifier>', GRANT ... WITH SET TRUE, CREATE/DROP DATABASE"
TB-contributor-tree.P-test-binary.P-shared-fixture -> TB-contributor-tree.TB-host-under-test.P-spawned-host: "DF-09 env_clear + URL (no pw) + pw file path"
TB-contributor-tree.TB-host-under-test.P-spawned-host -> TB-test-postgres.DS-pg-instance: "DF-10 serving role, verify-full"
TB-contributor-tree.TB-gated-cell.P-gated-su-cell -> TB-test-postgres.DS-pg-instance: "DF-11 superuser, verify-full"
TB-ci-job.P-ci-steps -> TB-ci-job.TB-ci-container: "DF-12 docker run: su password, key mount, -c flags"
TB-ci-job.P-ci-steps -> TB-ci-job.DS-github-env: "DF-13 harness URL + CA path export"
TB-ci-job.DS-github-env -> TB-ci-job.EE-third-party-actions: "DF-14 later steps' env"
TB-test-postgres.DS-pg-server-log -> TB-github-platform.DS-ci-logs: "DF-15 docker logs (on failure)"
TB-contributor-tree.P-test-binary -> TB-github-platform.DS-ci-logs: "DF-16 test stdout/stderr"
TB-ci-job.EE-third-party-actions -> TB-ci-job.TB-ci-container: "DF-17 docker exec (any step)"
EE-other-local-user -> TB-shared-tmp.DS-run-dir: "DF-18 pre-create / plant (Linux)"
EE-other-local-user -> TB-contributor-tree.DS-procfs: "DF-19 cmdline read"
TB-test-postgres.EE-other-lane -> TB-test-postgres.DS-pg-instance: "DF-20 own sweep, age sweep, clone lock"
EE-pr-author -> TB-contributor-tree.P-test-binary: "DF-21 PR code runs as the test"
TB-ci-job.TB-ci-container.EE-container-image -> TB-ci-job.TB-ci-container: "DF-22 image pull by digest"
```

**Elements.** The spec clause named beside each element creates it. The R-IDs are those of `docs/specs/2026-05-24-mnemra-core-v0-substrate.md` unless a tier-2 spec is named.

| ID | Type | What it is | Source |
|---|---|---|---|
| `P-just-ci` | process | the `ci` recipe: preflight, export of the run ID, the chain, and the `EXIT` trap (leftover check, teardown, `GATE leaked-objects`) | R-0120-a(5), R-0120-c(1) |
| `P-cargo-build` | process | `cargo`, `rustc`, build scripts and proc-macros, which inherit the `just ci` environment | R-0120-a(1) |
| `P-teardown-executor` | process | the teardown executor: `P-cargo-build` builds it after the preflight, the `EXIT` trap of `P-just-ci` spawns it, and it connects as the harness role (the fixture's equivalent flow is DF-08) | R-0120-a(5) |
| `P-test-binary` / `P-shared-fixture` | process / in-process | each Postgres test binary and its single fixture entry point | tier-2 R-0026; R-0120-a(2) to (9) |
| `P-gated-su-recipe`, `P-gated-su-cell` | process | the `instance_check_privileged` recipe and binary: the accessor and the superuser pool | R-0120-a(1); tier-2 R-0033 (4) |
| `P-spawned-host` | process | the production binary, spawned by `smoke_e2e` or by the gated cell | R-0120-e(1), R-0120-a(1) |
| `P-ci-steps` | process | the job steps that start the container and set it up | R-0120-c(1) |
| `DS-su-location` | data store | `~/.config/mnemra/test-superuser/` (`url`, `password`), `0700` | R-0120-a(1), R-0120-c(1), R-0120-d |
| `DS-run-dir`, `DS-pw-files` | data stores | the directory for each run and the run-scoped role password files (there's no scan cache) | R-0120-a(2), (5), (8) |
| `DS-run-dir-record` | data store | the record from which the locator reads where the per-run directory is. It exists only if task #4164 chooses that branch of R-0120-a(5). It's owner-only and opened without following a link. It's drawn outside every boundary because task #4164 decides where it lives | R-0120-a(2), (5) |
| `DS-pg-instance`, `DS-pg-server-log` | data stores | the catalog and databases; the server log | R-0120-a; R-0120-a(2) (SCRAM verifiers) |
| `DS-ci-logs`, `DS-github-env`, `DS-tls-material`, `DS-procfs` | data stores | public job logs; `GITHUB_ENV` and `GITHUB_OUTPUT`; the CA, server certificate and key; `/proc/<pid>/environ` and `cmdline` | R-0120-c(1), R-0120-d, R-0120-e(1) |
| `EE-pg-server`, `EE-container-image`, `EE-other-lane` | external entities | the server (PostgreSQL 16 or later), the image pinned by digest, and a concurrent run on the same server. *(Amended 2026-10-28, #4363, a draft until the maintainer's exit approval of #4363: *(Note added 2026-10-29, #4412: approved. The maintainer approved PR #17 as a whole, #4363 activity 9124, so this text is no longer a draft.)* since ruling #4363 activity 9016, this entity is a concurrent run of the same lane, on that lane's own server. The identifier is kept because the #4119 threat model record cites it six times, and renaming it would leave those references naming nothing.)* | R-0120-a(9), R-0120-c(1), R-0120-a |
| `EE-third-party-actions`, `EE-github-runner` | external entities | marketplace actions (pinned by tag, task #4153) and the hosted runner | `.github/workflows/ci.yml` |
| `EE-contributor`, `EE-other-local-user`, `EE-pr-author` | external entities | the person who runs `just ci`; another uid on a multi-user host; code under test in a pull request | R-0120-d; R-0120-a(2) |

**Trust boundaries.**

| Boundary | Trust direction | Crossing flows | Where the control or the acceptance sits |
|---|---|---|---|
| `TB-github-platform` | the job writes and the world reads; masking is the only filter | DF-15, DF-16, DF-27 | SCRAM verifiers keep plaintext out of DF-15 (R-0120-a(2)); DF-27 carries only parsed fields, never URL text (R-0120-a(2), (5)); residual risk `AR-0019`; masking controls are task #4163 |
| `TB-ci-job` | every step trusts every other step | DF-12, DF-13, DF-14, DF-17 | accepted risk `AR-0014`; pinning actions by SHA is task #4153 |
| `TB-ci-container` | trusts any `docker exec`; TCP is gated only by `pg_hba` | DF-12, DF-17, DF-22 | digest pin and drift job (R-0120-c); `AR-0014` |
| `TB-contributor-tree` | the process tree trusts what the shell exported | DF-01, DF-02, DF-03, DF-19, DF-23, DF-24, DF-28, DF-29, DF-30 | `PG*` variables are refused and the harness URL is parsed in `harness` mode (R-0120-a(7)), by the executor as well as the fixture; the preflight runs before the executor is built (R-0120-a(5)); the trap decides on DF-28 using its closed set of outcomes (R-0120-a(5)) |
| `TB-gated-cell` | a boundary for environment inheritance only | DF-04, DF-05, DF-11 | confinement of the holder (R-0120-a(1)); reads by the same uid are accepted, `AR-0015` |
| `TB-host-under-test` | the host trusts only its explicit list of variables | DF-09, DF-10 | `env_clear()` (R-0120-a(1)); detecting the spawn sites is task #4165 |
| `TB-shared-tmp` | the fixture trusts a directory it created | DF-06, DF-18, DF-26 | there's no cache under the name allowlist (R-0120-a(8)). The executor finds the directory through the fixture's locator and checks its identity before removing it. A location record (`DS-run-dir-record`, drawn outside every boundary until task #4164 places it) is owner-only and opened without following a link (R-0120-a(5)). Task #4164 covers directory ownership, the `O_NOFOLLOW` controls, the locator's mechanism, and the mechanism and seeds of the identity check |
| `TB-test-postgres` | trusted after `verify-full`, the role-authority allowlist and the store guard; between runs and lanes, by parsing names plus `datdba`, under a privilege floor | DF-08, DF-10, DF-11, DF-20, DF-25 | R-0120-a(3), (6), (8), (9), and for DF-25 the same checks run by the executor (R-0120-a(5)). Sharing the harness role across lanes is accepted, `AR-0016`. *(Amended 2026-10-28, #4363, a draft until the maintainer's exit approval of #4363: *(Note added 2026-10-29, #4412: approved. The maintainer approved PR #17 as a whole, #4363 activity 9124, so this text is no longer a draft.)* "between runs and lanes" reads "between runs of one lane", and "the shared harness role across lanes is accepted" reads "the harness role shared by one lane's runs is accepted". Lanes no longer share a server, because of the lane claim in spec R-0120-i(a), maintainer ruling #4363 activity 9016.)* |

**Threat rows for the executor flows (INFERRED).** The #4119 threat model (Warden, 2026-10-22) is older than the teardown executor and has no rows for DF-23 to DF-30 or `DS-run-dir-record`. Each of these inherits the rows of the fixture flow or store it duplicates, because R-0120-a(5) has the executor run the fixture's own checks through the fixture's own functions:

- DF-23 inherits DF-02's rows (`T4119-01`).
- DF-24 inherits those of DF-01 and DF-03 (`T4119-01`, `T4119-16`, `T4119-29`).
- DF-25 inherits DF-08's rows on the connection and the drops (`T4119-19`, `T4119-21`, `T4119-23`), but not `T4119-41`, the clone lock, which R-0120-a(5) doesn't give the executor.
- DF-26 inherits `DS-run-dir`'s (`T4119-27`). DF-29, DF-30 and `DS-run-dir-record` inherit those of `DS-run-dir` and `DS-pw-files` (`T4119-27`, `T4119-28`) until task #4164 places the record.
- DF-27 inherits those of DF-16 and `DS-ci-logs` (`T4119-10`).
- DF-28 inherits `P-just-ci`'s (`T4119-38`, `T4119-42`).

No threat-model pass has drawn rows for these flows on their own. The mapping is the design's reading, not a finding.

## Accepted risks

The Stage 2 terminal security review (2026-05-22) filled this in. Each entry is a risk that the
V0 architecture accepts, on the basis of the split the locked product brief authorizes between
V0 dogfooding and the V0.1+ commercial tier. Entries are numbered `R-NNNN`. Following the
convention of the workspace threat-modeling skill, every entry carries a **trip-wire** that
names the condition under which the deferred mitigation must be revisited. The maintainer owns
them at V0, and ownership moves to a named role at the transition to the commercial tier.

*(Amended 2026-10-19 r3, #4018: for now the register mixes two prefixes on purpose. The original
rows keep `R-0001` to `R-0010`, which collide with the requirement numbering in the specs
(`CLAUDE.md`, #2126). The entries this amendment adds use the register's own separate prefix,
`AR-`. Renaming or confirming the old rows belongs to the register sweep in the #3591 batch
(ruling 7321), not to this amendment.)*

A **Rationale** column is added to the placeholder columns, so the basis for each deferral can
be read without looking elsewhere. Every entry maps by Risk ID to one or more threat rows
above.

| Risk ID | Description | Owner | Trip-wire | Rationale |
|---|---|---|---|---|
| `R-0001` | RLS policy enforcement is deferred to V0.1+, and only the column shape ships at V0. Cross-tenant disclosure on `P-mcp-handler`/I, `P-builtin-projects`/I, `DS-pg-content`/I and `DF-host-fn-call`/I depends on the WHERE-clause discipline on the host side instead of a policy the database enforces. **(Amended 2026-10-19 r2, #4018. SUPERSEDED by #3591 ruling 7262, 2026-10-16: RLS is IN V0. This row is kept as the rejected alternative, with the reasons it lost: its trip-wire relied on a human noticing and was never labelled parked; the host-side lint covers only a fraction of the SQL files (#3575); and retrofitting later means migrations on data the operator holds, plus query paths that fail by silently returning empty results. The #3591 batch rewrites this row; this note only stops it reading as current.)** | maintainer | The first deployment serving more than one workspace (production multi-tenant traffic), OR lint coverage of the column shape drops below 100% on read paths, OR a third-party plugin is loaded at runtime. | The brief locks the tenant scoping key as structural from V0 precisely so that policy enforcement can land later without migrating the substrate. V0 is dogfooding with a single workspace, and the structural barrier is the WHERE-clause discipline, not policy enforcement. Deferring with a trip-wire matches `P-Defer`. |
| `R-0002` | Integration with an external authorization server is deferred to V0.1+. At V0, `P-builtin-auth` accepts a static admin token. An OIDC AS per deployment via RFC 9728 is in the `0.1.0` substrate, but federation and SSO aren't. The risk of impersonating the operator (`EE-operator`/S, `EE-orchestrator-agent`/S) depends on the token file's ACLs and on rotation discipline. | maintainer | The first deployment that integrates with an operator's existing identity provider, OR use of the deployment node as a shared workstation, OR external onboarding of agents beyond the maintainer's. | The brief's Hard constraints scope mnemra as a Resource Server only at V0, and AS integration is at the brief's idea tier (D7). Bootstrapping with a static admin token is the V0 dogfood pattern. |
| `R-0003` | The MCP transport at V0 is stdio. Its confidentiality rests on trusting whoever spawns the process, so a wrapper process the agent invokes can observe request and response bytes (`DF-mcp-stdio`/I, T). | maintainer | `{{P-MCPWriteSemantics}}` is resolved OR the streamable-HTTP transport activates (the brief's microVM-appliance trip-wire), whichever comes first. | The brief's Hard constraints fix stdio at V0, and streamable-HTTP is a V0.1+ activation gated on the microVM-appliance trip-wire. For stdio confidentiality, "the agent's host process is the trust unit." |
| `R-0004` | Custody of the plugin signing key at V0 is scoped to dogfooding on the maintainer's single deployment, under `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` (Tier A): on the build host's disk, single instance, controlled by the maintainer. `DS-mnemra-root-key`/I and `EE-mnemra-root`/S are Critical threats whose production-grade mitigation depends on `{{P-SigningKeyCustodyHardening}}`. The V0 commitment is made, and the hardening is deferred to Tier C. | maintainer | The multi-deployment trip-wire fires. That is the condition stated in `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)`: the moment mnemra-core is deployed beyond the maintainer's single dogfood instance. `{{P-SigningKeyCustodyHardening}}` (Tier C) must lock before that point. This entry retires when `{{P-SigningKeyCustodyHardening}}` locks. | V0 dogfooding is scoped to a single operator and a single deployment. Keeping the key on the build host is a named V0 decision with a trip-wire, not a gap. Production-grade custody (offline root, HSM, never on the node) is deferred under `P-Defer`, with the multi-deployment trip-wire as the mandatory condition for activating it. |
| `R-0005` | Embedding calls to an external LLM (`DF-embed-call`/I), together with the brief's "no in-host LLM" Hard constraint, mean that **artifact bodies leave the deployment trust boundary** on every embedding call. No leak through telemetry is a dogfood acceptance criterion (an audit script against a known-content corpus), not a structural barrier. | maintainer | The first deployment that isn't single-operator only (any deployment with content sensitive to telemetry beyond the maintainer's), OR Bring Your Own Model (BYOM) isn't configured and a hosted provider sees production content. | The brief explicitly makes "no in-host LLM" and "calls out to an external model" Hard constraints. The compensating control is a BYOM deployment posture, and the configuration surface for the LLM API key is in `0.1.0`. The risk is acknowledged and structurally bounded by deployment posture. Code doesn't mitigate it. |
| `R-0006` | Repudiation of operator actions at V0 is only partly mitigated. Destructive CLI operations (`drop-workspace`, force-restore-overwrite) are tied to the OS UID, with no second factor and no audit log of admin actions that survives a restore of the substrate. The repudiation threats `EE-operator`/R and `DS-admin-token`/R rely on the OS audit. | maintainer | The first deployment with more than one operator on the host, OR the activity-log capability (`0.5.0`) lands and admin actions can be tied to a durable audit event independent of the substrate. | With solo dogfooding the maintainer is the only operator, and repudiation isn't a meaningful threat in that setup. The activity log lands at `0.5.0`, after the substrate. That dependency is correct, and the trip-wire fires on a multi-operator setup, not on time. |
| `R-0007` | Plugin sampling (`DF-sampling-up`) is unrestricted at V0 because all V0 plugins are `core: true` and signed by the mnemra root. The surface for prompt injection from plugin to orchestrator (`DF-sampling-up`/T, `P-plugin-instance`/I) is High at V0 and **becomes Critical in V0.1+ when third-party plugin install activates** (brief idea tier, D11). | maintainer | Third-party plugin install activates (brief D11), OR `[P-0003-plugin-manifest](../adrs/P-0003-plugin-manifest.md)` locks the shape of the sampling capability without restricting prompts by type. | At V0 the plugin set is trusted because of where it was built, and signed artifacts are the only thing that can execute. Mitigation would cost a lot relative to its value at V0. The trip-wire is structural (third-party install), not a date. |
| `R-0008` | **Rollback or downgrade on the distribution surface** (`EE-plugin-store`, `DF-fetch`). OCI plus the keyed package signature can't stop the store (or a man in the middle on the LAN path) from serving an **older, validly signed** bundle. Severity on the distribution surface is High. No mechanism for freshness or monotonicity exists at this tier, deliberately, per `[P-0023](../adrs/P-0023-plugin-distribution.md)`: a custom version-monotonicity check is explicitly not built, and TUF (The Update Framework) is the designed answer. | maintainer | The R-0005-e condition of `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` fires (deployment beyond the single dogfood instance, or third-party publishers). The TUF adapter (freshness through timestamp and snapshot) then lands behind the locked `PackageVerifier` seam, and its rotation half also requires the Tier-C offline root. The entry retires when the TUF layer locks. | This is dogfooding with a single publisher and single deployment. The operator controls both store and host, so serving a stale bundle requires compromising infrastructure the operator owns. The seam is already in place, so the mitigation arrives as an adapter and not as rework (`P-Defer`; the decision content is in the Frame's deferral table). |
| `R-0009` | **A single root means the layers aren't independent under compromise** (the reach of `DS-mnemra-root-key`/I, extended by distribution). At this tier the one P-0005 root makes both the package signature (the distribution anchor) and the inner manifest signature (the provenance anchor) (`[P-0023](../adrs/P-0023-plugin-distribution.md)` D6, ratified by the maintainer as Q5 on 2026-07-07). The layers are independent in scope but **not under compromise**: one theft of the root forges both, and detecting a forgery made with a stolen key needs a transparency log or TUF witness, which is deferred. Severity under key theft is Critical (as in `R-0004`). | maintainer | The same R-0005-e condition: split off a distinct **distribution key** (or TUF delegated roles), which restores independence under compromise. The independent anchors of the two checks at load time become fully load-bearing at the split. The entry retires when the distribution key is split off. | One custody story while there's a single publisher and `core: true` scope (a Security ↔ Simplicity tradeoff the maintainer resolved). The exposure is recorded in the ADR and here instead of being silently accepted. Compensating measure: the custody posture of R-0004 (the key is never on the deployment node) limits where it can be stolen to the build host. |
| `R-0010` | **Dependency confusion at build time** (the reach of `P-bundle-builder`). WIT and component dependencies pulled with `wkg` are composed into the component **before** signing. A malicious dependency with the same name, resolved at build time, changes the component's bytes, and every gate downstream then faithfully binds the poisoned artifact. The bytes run are the bytes signed: that guarantees integrity, not the provenance of the inputs. | maintainer | Reproducible `wasm32-wasip2` builds land (the reproducible-builds work item, #1942). SLSA provenance attestations attached as OCI referrers then become assertable, and they're the designed answer. In the meantime, weighing a hash pin on the lockfile is a named item at the spec gate for the distribution spec. The entry retires when provenance attestations land. | By construction the residual sits upstream of every signing gate, so no mechanism on the load path can close it: the gates bind what was built. It's named as it is instead of being overclaimed, and the distribution design neither widens nor narrows it. |
| `AR-0011` *(Amended 2026-10-19 r2, #4018; signed off by the maintainer 2026-10-19, #4018 activity 7771)* | **The operator owns the Postgres and pgvector supply chain and the persistent storage the data lives on.** The host verifies nothing about the binaries it talks to and can't see the instance's data directory. The embedded design pinned the hashes of the engine binaries (`KNOWN_GOOD_HASHES`), and that is **lost, not replaced**. It's a loss, labelled as one (P-0010 §Amendment DE9). See spec R-0117-j items 1 to 3, which `mnemra check-db --obligations` prints under "Not verified by mnemra". | maintainer | Retires only if a packaging shape under #4019 lets the host verify what it talks to (an image digest the host verifies, for example). None is designed, so otherwise it stands. Re-examined at the #4019 gate. | The operator model (ruling 7470) puts the instance outside the host's authority by construction, and a host that can't install or run the binaries can't pin them. The obligations list and the deployment document name this instead of leaving it implied. Rejected: keeping a pin table on the host side for an install the host doesn't perform, because it would check a path the host never runs. |
| `AR-0012` *(Amended 2026-10-19 r2, #4018; signed off 2026-10-19, activity 7771)* | **Up to one drift interval of writes can be acknowledged under a weakened durability setting.** The next instance check (30 s cadence plus one check duration, spec R-0118-c) sees a change to `fsync`, `full_page_writes`, `synchronous_commit` or `data_sync_retry` made by an operator or at role level. Writes acknowledged in that window may be lost if the instance crashes. Spec R-0117-d, R-0121-b. | maintainer | **Mechanical trip-wire (r3):** the window only ever opens on a `durability_off` transition, and every such transition is counted (`instance_check_total{clause="R-0117-d",status="unmet"}`, spec R-0118-j) and alerted (`host_ready == 0`). The trip-wire is **the first such transition observed on a production instance**, which reopens this entry. A lost write itself can't be detected, so the detector is keyed on the event that creates the window, not on the loss. The window shrinks if the drift interval shrinks (AE4, ruled fixed at 30 s on 2026-10-19, activity 7787). It closes only if every writer session re-checked the settings in each transaction, a cost per call that this amendment doesn't take on. | The settings belong to the operator's instance. The host verifies them on the sessions writers use and rebuilds the pool after a drift, which is the structural mitigation. The residual is the interval, stated as a number instead of hidden. |
| `AR-0013` *(Amended 2026-10-19 r2, #4018; signed off 2026-10-19, activity 7771)* | **A hostile operator, and other principals on a shared or managed instance, are out of model.** The operator holds superuser authority inside `TB-postgres`. The instance's grants, not the host, bound `EE-other-principals`. `EE-other-principals`/I,E. | maintainer | A managed or shared-instance offering (the brief's managed and appliance entries at the `idea` tier). The register announces this itself: the design of that entry is where the model gets redrawn. | The operator owns the data by construction (the brief's success criterion that the product is self-hostable). Modelling the owner as an adversary would turn every control into a control against the deployment's own principal. The host's side follows least authority (R-0117-c), and the obligations about exposure are named (R-0117-j items 6, 8). Spoofing of a local server is **not** accepted along with this; it's mitigated (spec R-0117-f, R-0119-c/-d). |
| `AR-0014` *(Amended 2026-10-22, #4119; accepted by Peter 2026-10-22, #4119 activity 8067; threat model candidate AC4119-1)* | **The CI job is one trust zone.** In the job that runs the Postgres tests (spec R-0120-c(1)), every step can read the superuser location, `docker exec` into the server and hold the harness URL. That includes third-party actions pinned by tag and the pull request's own test code. Threats `T4119-01`, `-02`, `-44`, `-45`, `-47`, `-49` (the #4119 threat model; zone `TB-ci-job` in the test-substrate DFD above). **Cost, as stated in the threat model:** in CI, the superuser "confinement" defends only against accidental inheritance, and a moved action tag can falsify the gate's own verdict. That was already true before #4119; #4119 adds a server and credentials to the zone. | maintainer | **PARKED, human-noticed:** revisited at each change to `.github/workflows/ci.yml` (the review of that change re-reads this row), and at task #4153 (pin the third-party actions by SHA with an update mechanism), which narrows the entry to the half about pull-request code when it lands. | The credentials are throwaway. They're generated per job, for a container that dies with the job. By design the job holds no repository secret and runs on a `pull_request` trigger, so nothing beyond the job can be reached. The alternative is pinning by SHA plus `local all all reject` in the container's `pg_hba` (threat model D4), at a maintenance cost on every action release. It's filed as #4153 instead of being taken in #4119. |
| `AR-0015` *(Amended 2026-10-22, #4119; accepted by Peter 2026-10-22, #4119 activity 8067; candidate AC4119-2)* | **Processes with the same uid on a development machine can read every test credential**: the gated cell's environment through `/proc/<pid>/environ`, and the `0600` files holding the superuser password and the run-scoped passwords. Threat `T4119-07`. **Cost:** any malware running under the same uid gets superuser on the developer's test server. This matches R-0119-a's own premise for host credentials. The property delivered is "not inherited through any environment" (spec R-0120-a(1); P-0031 §Amendment 2026-10-22), not "held by that process alone". | maintainer | **PARKED, human-noticed:** revisited at each change to the local-test section of the deployment document (spec R-0120-d), which is where a supported multi-user development host would first be described. | There's no cheaper alternative, because the uid is the boundary the operating system gives a single user's processes. The test server is dedicated to tests (R-0120-a(8)), so the superuser reached is a throwaway one. |
| `AR-0016` *(Amended 2026-10-22, #4119; accepted by Peter 2026-10-22, #4119 activity 8067; candidate AC4119-3, decision D2)* *(Amended 2026-10-28, #4363; maintainer ruling 2026-10-28, #4363 activity 9016; the amendment's text is a draft until the maintainer's exit approval of #4363)* *(Note added 2026-10-29, #4412: approved. The maintainer approved PR #17 as a whole, #4363 activity 9124, so this text is no longer a draft.)* | **Lanes sharing one server and one harness role trust each other.** Between runs and lanes, the protection is code (the parse-and-`datdba` rule of spec R-0120-a(3)), not privilege. The harness holds `ADMIN` on every role it created, and `SET` and `INHERIT` on every run role it granted to itself (R-0120-a(9)). The 24-hour age sweep assumes synchronized clocks. Threats `T4119-18` (the cross-lane part) and `-40`. **Cost:** a lane that is buggy, stalled or has a skewed clock can drop the other lane's live objects, and it's detected by the other lane's run failing. **Amended 2026-10-28 (#4363; maintainer ruling 2026-10-28, #4363 activity 9016, "Separate server per lane"):** accepting that **lanes** share one server and one harness role is **retired**. Each lane now has its own server and harness role, enforced by the lane claim of spec R-0120-i(a). What stays accepted is the same arrangement for **concurrent runs within one lane**, which share that lane's server and harness role. Between those runs, the protection is still code (R-0120-a(3)), not privilege, and the age sweep still assumes synchronized clocks. **Cost, within a lane:** a run that is buggy, stalled or has a skewed clock can drop a concurrent run's live objects in the same lane, and it's detected by that run failing. The original acceptance above is kept as the record. *Draft until the maintainer's exit approval of #4363.* *(Note added 2026-10-29, #4412: approved. The maintainer approved PR #17 as a whole, #4363 activity 9124, so this text is no longer a draft.)* **The ruling, as recorded** (#4363 activity 9016, Puck's record of his selection; the wording of the options was Puck's): he selected only "Separate server per lane (Recommended): each lane gets its own Postgres server and port, so lanes cannot interfere". He did not select "one harness role per lane (D2), keep sharing and patch in round 3, cut scope and park". **Why the 2026-10-22 acceptance lost:** the maintainer stated no reason of his own. The record says he was told that sharing had been chosen on 2026-10-22 for a reason Puck didn't know, and the option he selected gives its reason as "so lanes cannot interfere". The shared-server class had drawn new findings in two review rounds running (#4363 activity 8988). A lane's identity is a declared lane name (#4363 activity 9037). **Amended again 2026-10-28 (#4363; maintainer ruling 2026-10-28, #4363 activity 9046, O2: "Age sweep skips same-host runs" and "Old run refuses to continue"; Puck's record, and the wording of the options was Puck's; a draft until the maintainer's exit approval of #4363):** *(Note added 2026-10-29, #4412: approved. The maintainer approved PR #17 as a whole, #4363 activity 9124, so this text is no longer a draft.)* within a lane, the age sweep no longer removes a run on the same host, since liveness alone decides a name from the same host, and a run more than 22 h old refuses to acquire (spec R-0120-i(j)). **The cost within a lane now reads:** a buggy run, or a run wrongly judged to be dead, can drop a concurrent run's live objects, and it's detected by that run failing. A fixture with a skewed clock can age out another host's names early, or refuse its own run early. A suspended run is no longer removed by its own lane's age sweep. | maintainer | **PARKED, human-noticed:** revisited on the first red run attributed to a drop across lanes, and at task #4166 (a bounded clone lock and hardening of the run lifecycle), which narrows the window. The fallback is D2: one harness role per lane. **Amended 2026-10-28:** the cadence now reads "revisited on the first red run attributed to a cross-run drop within a lane, and at task #4166". The D2 fallback is no longer the next step, since one server per lane supersedes it. **Amended again 2026-10-28 (ruling 9046; a draft until the maintainer's exit approval of #4363):** *(Note added 2026-10-29, #4412: approved. The maintainer approved PR #17 as a whole, #4363 activity 9124, so this text is no longer a draft.)* the cadence is unchanged. Spec R-0120-i(j) narrows the stalled-run trigger it covered. | The server holds nothing of value: it's dedicated to tests and its contents are recreated on every run. The privilege floor still holds. The harness can drop only databases owned by roles it holds `SET` on, and R-0120-a(6) admits only roles that match the run naming grammar, so even a parsing bug can't reach a database that isn't a test database. The alternative (D2) costs one more setup step per lane, plus its documentation. |
| `AR-0017` *(Amended 2026-10-22, #4119; accepted by Peter 2026-10-22, #4119 activity 8067; candidate AC4119-4)* | **A local run proves less than CI.** The assertion on `/proc/<child>/environ` in spec R-0120-e(1) compiles only on Linux, so a `just ci` on macOS doesn't prove that a spawned host's environment holds no `MNEMRA_TEST_*` variable. Threat `T4119-36`. **Cost:** the required check is the only authority for `env_clear` and for the negative superuser cases. The gated cell itself runs locally (ruling 8067 item 3), so only the environ assertion is CI-only. | maintainer | **PARKED, human-noticed, with a detector for its platform half:** revisited at each change to `.github/workflows/ci.yml` (the review of that change re-reads this row). The platform half is detected: the required "CI gates" job fails unless its output holds the Linux-only marker line of `smoke_e2e` and of the gated binary (spec R-0120-e(4) as amended), so moving the required check off Linux turns it red whatever `CI` is set to. Deleting that step from `ci.yml` is the residual, and the cadence above covers it. The local half stays parked: a `just ci` on macOS proves less than CI, and no detector changes that. | A platform limit. The only alternative is a local workflow restricted to Linux. |
| `AR-0018` *(Amended 2026-10-22, #4119; accepted by Peter 2026-10-22, #4119 activity 8067; candidate AC4119-5)* | **Nothing listens on loopback port 1.** The red-phase sentinel pools of spec R-0120-f(ii) target `127.0.0.1:1`. That nothing listens there is INFERRED, and on macOS an unprivileged process may be able to bind it. Threat `T4119-26`. **Cost:** a local listener makes red-phase tests flake, and only dummy credentials are exposed. | maintainer | **Self-announcing:** a listener on port 1 turns the sentinel tests' refusal assertions red (`libs/mnemra-host/tests/coordination_failclosed.rs:292-325` asserts a refused connection), which is a loud failure. | The alternative is to measure it (threat model I-17). |
| `AR-0019` *(Amended 2026-10-22, #4119; accepted by Peter 2026-10-22, #4119 activity 8067; candidate AC4119-6)* | **On a red run, a SCRAM verifier of a 32-byte random secret may appear in a public log.** Run-scoped passwords are set as SCRAM-SHA-256 verifiers computed by the client (spec R-0120-a(2)), so a failing role statement logs the verifier and never the plaintext (MEASURED on PostgreSQL 16.4, #4119 activity 8064, I-18), and `docker logs` publishes the server log on a red CI run. This is the residual of threat `T4119-03`. **Cost:** offline recovery is infeasible (INFERRED), and the role dies with the container. | maintainer | **PARKED, human-noticed:** revisited at each change to `.github/workflows/ci.yml` (the review of that change re-reads this row). The exposure depends on a throwaway CI container, and a change that made the CI server persistent would be a change to the container steps for R-0120-c(1) in that file. | A verifier doesn't let anyone log in under SCRAM without the plaintext (INFERRED), and brute force against a 256-bit random secret (32 bytes) is infeasible. |
| `AR-0021` *(Added 2026-12-28, #4127; accepted by the maintainer 2026-12-28, #4127 activity 16132, point 5; Frame `docs/intent/https-shared-service-frame.md`, PROPOSED-1)* | **A misled session stores bad content that another session reads and acts on.** `DS-pg-content`/T, by a misled agent session or the holder of a stolen credential. **Cost, as the Frame describes it:** a reader can't see who wrote an artifact. The operator can trace a writer only while the log is kept, and on the Mac a session's shell can edit that log (`AR-0023`). | maintainer | **PARKED, human-noticed:** re-read when #5146 (record which role wrote each artifact) is taken up, and when anyone other than the maintainer's own sessions gets a credential. | Sharing context between sessions is the product, so the path can't be removed. The credential fixes the role, and nothing an agent can call through mnemra manages credentials (on the Mac its shell can: `AR-0023`). |
| `AR-0022` *(Added 2026-12-28, #4127; accepted by the maintainer 2026-12-28, #4127 activity 16132, point 6; Frame `docs/intent/https-shared-service-frame.md`, PROPOSED-2)* | **A misled session reads everything stored and sends it out with its own tools.** `DS-pg-content`/I, by a misled agent session or the holder of a stolen credential. **Cost, as the Frame describes it:** stored content may hold secrets, and the record shows that a read happened, not which artifact was read. | maintainer | **PARKED, human-noticed:** re-read when the tenancy work (#4278) is taken up, and when anyone other than the maintainer's own sessions gets a credential. | There's one operator and one workspace. Hiding one session's content from another is a stated non-goal, and mnemra can't control the other tools a session holds. |
| `AR-0023` *(Added 2026-12-28, #4127; accepted by the maintainer 2026-12-28, #4127 activity 16132, point 4; Frame `docs/intent/https-shared-service-frame.md`, ESC-8)* | **On the Mac, a session's shell can take over the service.** The service, PostgreSQL and the sessions share one OS account, so a session's shell can reach the database owner role. **Cost, as the Frame describes it:** it can issue itself a credential, change or delete anything stored, replace the installed program, and edit or delete the logs. This departs from spec R-0117-j item 5 for this run. Not rated: programs running as the same user are out of scope on the Mac. | maintainer | **Ends when the Linux server replaces the Mac service:** whoever runs the move (Frame SVC-16) retires this row once a session has written to the server. Until then the way back can re-enable the Mac service. Human-noticed. Re-read if the move is abandoned. | The alternative, a separate Mac account, needs administrator rights at install and starts at boot instead of at login, for one machine and a limited time. It doesn't carry over to the server, where such programs are in scope and a tested separation rule applies. |
| `AR-0024` *(Added 2026-12-29, #5168; accepted by the maintainer 2026-12-29, #5168 activity 16597, his number 1; item (1) of the exit-gate list in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`, amendment of 2026-12-28)* | **The OS account that runs `mnemra init` may also connect as the serving role.** Spec R-0117-j item 5. | maintainer | **PARKED, human-noticed:** re-read at the first deployment with more than one operator on the host. Ends if `mnemra init` no longer makes its final check as the serving role (spec R-0013-a), because that check is why the account needs the role. *This cell is the author's wording, not part of what the maintainer accepted.* | `mnemra init` ends with a check made as the serving role, so its account needs both roles. As first written, the obligation left no OS account able to run `init` over a socket. That account already reaches the owner role, which owns the schema. |
| `AR-0025` *(Added 2026-12-29, #5168; accepted by the maintainer 2026-12-29, #5168 activity 16597, his number 3; item (2) of the exit-gate list in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`, amendment of 2026-12-28)* | **Two virtual machines resumed from one memory snapshot and sharing a test server could delete each other's test databases.** They share both inputs of the hash in the run ID, so each can judge the other's runs by its own processes. Spec R-0120-a. | maintainer | **PARKED, human-noticed:** revisited on the first red run attributed to a drop across runs, the cadence of `AR-0016`. The spec names nothing that would remove it. *This cell is the author's wording, not part of what the maintainer accepted.* | The hash covers what decides whether a pid can be judged from where the check runs, and these two machines don't differ in it. The server is dedicated to tests (spec R-0120-a(8)). |
| `AR-0026` *(Added 2026-12-29, #5168; accepted by the maintainer 2026-12-29, #5168 activity 16597, his number 4; item (3) of the exit-gate list in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`, amendment of 2026-12-28)* | **One test function may open a connection to any address, and only review keeps it pointed at the test's own listener.** It's `connect` in `libs/mnemra-host/tests/driver_tls.rs`, for one connect call. Spec R-0120-f (iv). | maintainer | **PARKED, human-noticed:** revisited at each change to `libs/mnemra-host/tests/driver_tls.rs` (the review of that change re-reads this row). Ends when the function's entry, once the guard of spec R-0120-f (iv) has added it, leaves the exception list. Until that entry exists, only review limits the call. *This cell is the author's wording, not part of what the maintainer accepted.* | The file tests the driver's TLS handshake against listeners it opens itself, so it has to connect. The entry limits the call to one named function and one site, with the count pinned; it doesn't see the address. |

**Cross-reference.** Each accepted risk maps to one or more rows in the threats-by-element
table. A future risk-register file holds the long-form record for each entry, with review
dates. Workspace canon names `RISK-REGISTER.md` as the storage shape, but the durable register
lives with the project, following `P-PerRepoFirst` ([per repo first](../glossary.md#p-perrepofirst):
extract a shared form only after three uses). The table above is the
per-Frame snapshot that the Spec stage works against.

## Consultations

Expert dispatches made in the middle of the Frame stage that affect the shape of the
architecture are listed here. The list grows as the Frame matures.

| Date | Agent | Question | Outcome | Affects ADR slot |
|---|---|---|---|---|
| *(none yet; the port pass is a reconciliation against locked predecessors)* | | | | |

## Feedback to product brief

*This is filled in if the Frame stage turns up issues that would change the locked product
brief. Each entry names the brief section, the tension and the proposed amendment, for the
human decomposer to resolve. It was empty at the time of the port, because Frame work turned
up no tension at the level of the brief.*

| Brief section | Tension | Proposed amendment |
|---|---|---|
| *(none surfaced)* | | |

## Session log

- **2026-07-07.** Plugin-distribution extension, added alongside the W2-1 Stage-3 docs change
  ([P-0023](../adrs/P-0023-plugin-distribution.md) and spec
  [`2026-07-07-plugin-distribution.md`](../../specs/2026-07-07-plugin-distribution.md)). It
  added:
  - the `TB-plugin-store` boundary row and the note on the eleventh row in the canonical TB
    enumeration;
  - the extension's typed elements (`EE-plugin-store`, `P-bundle-builder`, `P-fetch-verify`,
    `DS-oci-store`, `DS-bundle-cache`, `DF-publish`, `DF-fetch`, `DF-referrers`);
  - accepted risks `R-0008` (rollback and downgrade residual, retires at R-0005-e via TUF),
    `R-0009` (single root, not independent under compromise, retires at the R-0005-e split of
    the distribution key) and `R-0010` (dependency confusion at build time, retires with
    reproducible builds and SLSA).

  The drawn DFD and the STRIDE-per-element rows get redrawn against the typed extension at the
  cluster's security review before implementation (the P-0014 precedent; a named follow-up).
- **2026-07-02.** RC-1 reconciliation, added alongside the retrieval cluster's Stage-3 docs
  change. This overview's external-embedding framing for ELT was the named lagging copy of the
  brief's model-hosting amendment. The model-hosting row in the hard-locked constraint inventory
  and the "External LLM" bullet in the DFD notes were updated to the RC-1 posture: MUST NOT host
  a *generative* LLM; local non-generative inference (embedding, reranking) runs on the host side
  and never leaves it; the external provider serves the retrieval cluster's four generative
  placements, each gated by policy and individually disable-able; and zero egress is a supported
  V0 configuration. The drawn DFD's `DF-embed-call` flow and the `EE-llm-provider`
  "(embeddings endpoint)" label are now renderings from before RC-1. The retyped elements of the
  retrieval cluster (four `DF-egress-4.x` flows, `EE-model-artifact-source`, new processes and
  stores) are recorded in
  [P-0014's typed-DFD extension](../adrs/P-0014-retrieval-architecture.md). The diagram and the
  per-element threat rows get redrawn against it at that cluster's security review before
  implementation (a named follow-up with the event that fires it; the prose is reconciled now).
- **2026-06-09.** Observability re-derivation (E1 dispositioned = re-derive now), **moved up out
  of the project-ADR layer**. The maintainer resolved escalation E1 (D8 against the accepted
  observability ADR) by separating observability **generation** from **storage**, and ruled that
  observability is a **theory trait plus chassis mechanism, not a per-project ADR**. The
  generation decisions land in the [observability baseline](#observability) in this overview, a
  theory-trait baseline. The original observability ADR
  [P-0004](../adrs/P-0004-observability-shape.md) is `deprecated` (D8 falsified its storage core;
  **no successor ADR**). The observability surfaces left frozen on 2026-06-08 were re-derived:
  - The "Reframed 2026-06-08" subsection's marker saying it was frozen pending E1 is replaced
    with the resolved separation.
  - The DFD's in-app storage nodes `DS-ts-*` and `DS-pg-logs` are replaced with an external
    telemetry-egress node, `TB-obs-sink`. The host EMITS logs on stdout and OTel metrics and
    events via `DF-telemetry-emit`. The in-app `DF-timeseries-write` and `DF-log-write` edges and
    the edges from migration to the time-series store are removed.
  - The observability scenarios among the quality attributes are on the generation side (emitted
    metrics, p50, p95 and p99 derivable at the sink; no in-app hypertable).
  - The observability threat rows are re-derived as emission surfaces and point to the
    observability baseline.

  The `/health` detail body is gated by binding the listener only to loopback (loopback IS the
  gate at V0; a named trip-wire applies if the listener ever binds non-loopback). The host's
  capability manifest is a settled invariant (generated from WIT, never hand-maintained; the
  generation mechanism moves to the chassis). The observability storage backend is deferred
  behind the separation (an option set and a named trip-wire), and the standalone binary
  survives. There's no in-app observability store at V0.
- **2026-06-08.** Storage-substrate fold. The storage substrate was reclassified from the old
  hard lock ("single-process Postgres + `pgvector` + `timescaledb` extensions present") to
  "PostgreSQL ratified on merits, behind an engine-agnostic swappable `Storage` trait", per the
  new [P-0010-storage-substrate-engine](../adrs/P-0010-storage-substrate-engine.md) (folding in
  the 2026-06-07 storage-engine evaluation, ratified after the spec lock). The substrate row in
  the hard-locked constraint inventory was updated and a "Reframed 2026-06-08" subsection added.
  TimescaleDB was demoted off the V0 stack (D8), and the V0 *storage shape* for time series is
  plain timestamped tables. The DFD's `DS-ts-*` hypertable nodes, the "Per-verb metrics" and
  "Retention discipline" quality-attribute scenarios and the TimescaleDB threat rows were left
  frozen pending escalation **E1** (D8 against P-0004). They've **since been re-derived in the
  2026-06-09 entry above** (E1 dispositioned).
- **2026-05-23** (housekeeping on entry to Stage 3). A pass to route slot citations, plus a
  rewrite of R-0004. All 13 stale citations about signing-key custody and 3 stale citations about
  plugin-pool memory, across the threats-by-element, trust-boundary and accepted-risks tables,
  the DFD notes and the TB notes, were routed row by row: rows scoped to V0 →
  `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)`; rows about production posture
  → `{{P-SigningKeyCustodyHardening}}`; rows spanning both → both, with a cross-reference. All
  plugin-pool memory citations →
  `[P-0007-plugin-resource-limits](../adrs/P-0007-plugin-resource-limits.md)`. The R-0004 entry
  in the risk register was rewritten from an "open ADR slot" framing to "V0 commitment plus a
  trip-wire to hardening". Its description now reflects
  `[P-0005-v0-signing-chain](../adrs/P-0005-v0-signing-chain.md)` (Tier A, the decision for
  single-deployment dogfooding is made) and `{{P-SigningKeyCustodyHardening}}` (Tier C,
  activated by the multi-deployment trip-wire). The stale parenthetical "(Tier C in the Frame's
  Open ADR Slots)" was removed in the rewrite. The description of the ELT subsystem in the DFD
  notes now describes the mechanism inline, consistent with the companion Frame's L1 fix.
- **2026-05-23.** Revision for the Frame exit gate. The companion Frame doc got a Revise verdict
  at Frame exit (G-0028 cold-start amendment, 2026-05-23; G-0028 is an entry from a
  workspace-wide ADR). The revisions to this overview:
  - (M1) The trust-boundaries table above is designated canonical for mnemra-core's TB set, with
    the Frame's eight-row steady-state table as a subset.
  - (M2) The DFD's set of builtin components grew from four (`P-builtin-projects`,
    `P-builtin-agents`, `P-builtin-workspaces`, `P-builtin-auth`) to seven (adding
    `P-builtin-users`, `P-builtin-sessions`, `P-builtin-permissions`), with the same pattern of
    host-function edges.

  The tables of threats by element, trust-boundary crossings and accepted risks from the
  2026-05-22 terminal security review are unchanged. Cross-reference: the Frame doc's Changelog
  entry for 2026-05-23 has the full tally of revisions, and Warden's Stage 2 code and security
  review of 2026-05-22 supplies the original findings.
- **2026-05-22.** Stage 2 terminal security review (a security-mode reviewer pass with the
  threat-modeling skill loaded). A STRIDE-per-element walk of the DFD filled the three threat
  tables (threats by data-flow element, trust boundaries, accepted risks). Categories were
  applied by element type: S/R for external entities, full STRIDE for processes, T/R/I/D for data
  stores and T/I/D for data flows. **72 threat rows recorded across 35 DFD elements; 9 trust
  boundaries annotated with crossings, direction of trust, authentication, authorization and
  references to threats at the crossing; 7 accepted risks recorded with rationale and named
  trip-wires.** By severity: 18 Critical, 29 High, 21 Medium, 4 Low. Mitigation candidates map to
  the Frame's 14 Open ADR Slots wherever the class of control fits. One new candidate slot came
  up (`{{P-AdminCLIDiscipline — new}}`, hygiene for CLI parameter binding, distinct from
  `{{P-MCPWriteSemantics}}`). The material risks that show up at the architecture level are
  signing-key custody (`R-0004`), deferral of RLS policy enforcement (`R-0001`), plugin sampling
  once third parties can install in V0.1+ (`R-0007`), and a host function that lets a plugin
  supply the workspace ID (`P-host-fns`/T, Critical). Follow-ups: writing the 14 `{{P-XXX}}`
  slots at the Spec stage is the mitigation work this pass produced; the new
  `{{P-AdminCLIDiscipline}}` candidate joins the Tier-C set for operational hardening; and the
  V0 dogfood scope underwrites every accepted risk and its trip-wire.
- **2026-05-22.** The constraints draft of 2026-05-03 was ported into the agent-primary
  architecture overview in the project repo, reconciled to the locked product brief (intake exit
  2026-05-20):
  - The constraint inventory was updated to the brief's Hard constraints (Apache-2.0 with a
    future-relicense clause; license lock 2026-05-20) and to its description of the `0.1.0`
    substrate (the LLM API key configuration surface folded into the substrate; a builtin core
    for tenancy and identity).
  - Rows for external constraints from the 2026-05-03 draft were removed (pre-announce dates,
    the target date for an invite-only alpha, time budget, kill criterion). The brief explicitly
    detaches architecture from marketing-tier dates and puts commercial inputs in a separate
    internal record.
  - The DFD was redrawn in D2 (project default `G-0026`), with `P-builtin-projects`,
    `P-builtin-agents`, `P-builtin-workspaces` and `P-builtin-auth` moved out of
    `TB-plugin-sandbox` and into `TB-mnemra-host` (Frame correction 1: builtins aren't plugins).
  - The DFD kept its convention of typed element IDs (`TB-*`, `EE-*`, `P-*`, `DS-*`, `DF-*`), so
    that the security-mode reviewer at the Stage 2 terminal review could annotate each element
    directly with STRIDE.
  - The tables for threats by element, trust boundaries and accepted risks were placeholders for
    the terminal-review pass to fill.
- **2026-05-03 (port source).** The original constraints draft was written in an elicitation
  session run directly by the orchestrator, against the V0 discovery and the architecture
  alignment R6 mental model. It held the constraint inventory, a 6-axis quality-attribute tree,
  triage of 35 domain questions and a DFD draft. A researcher dispatch forked a strawman for
  storage layout off this draft. It recommended a single-document storage layout for V0, which is
  kept open here as the Spec-stage ADR slot
  `[P-0001-storage-layout](../adrs/P-0001-storage-layout.md)`.
