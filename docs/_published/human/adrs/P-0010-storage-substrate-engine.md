---
title: "P-0010: Storage Substrate and Engine"
summary: "PostgreSQL ratified on merits as the storage substrate, behind an engine-agnostic swappable Storage trait (one implementation). V0 engine is embedded Postgres (Amendment 2026-10-19, #4018, approved: a separate, operator-run PostgreSQL instance); V0 stack is A1-clean (pgvector HNSW + native FTS + recursive CTEs + JSONB); keyword/graph/time-series capabilities adopted on named trip-wires. Supersedes the substrate hard-lock framing of P-0001 and the Frame."
primary-audience: agent
---

---
status: "accepted"
date: "2026-06-08"
decision-makers: ["the maintainer"]
consulted: ["the researcher", "the orchestrator"]
informed: []
supersedes: null
superseded_by: null
---

# P-0010: Storage Substrate and Engine

## Status

`accepted`

This [ADR](../glossary.md#adr) (Architecture Decision Record) records eight decisions, D1 to D8. The maintainer ratified the *decisions* on 2026-06-07. One open escalation, E1, asked how far D8 reaches into the observability hypertables (TimescaleDB's partitioned time-series tables). It was settled on 2026-06-09 with "re-derive now": the result is the [observability baseline](../architecture/overview.md#observability), and [P-0004-observability-shape](P-0004-observability-shape.md) is `deprecated` with no successor ADR. A [P-* ADR](../glossary.md#p--adr) such as this one or P-0004 is a decision scoped to this project.

The *ADR* itself cleared the review gate for WS-E-2 (the work increment it belongs to) and moved to `accepted` on 2026-06-28. The gate had two halves.

- The **canon-conformance** half, a check against the recorded architecture rules, passed. It reconciled the substance against the eight ratified decisions D1 to D8 (all in agreement, zero contradictions; named instruments and trip-wires present, deferred items deferred, skipped item skipped). It also ran a design-time soundness check of the `Storage` trait against two adapters.
- The **code+security** half is satisfied by the per-task reviews from Warden (the security reviewer), under which these decisions were implemented across Tasks 1 to 22.

The maintainer ratified the result. That matches the lifecycle in the [ADR README](README.md) and the way sibling ADRs were accepted only after their review pass. The ADR folds the ratified decisions into the "designed" [lifecycle tier](../glossary.md#designed) of WS-E-2 before that increment merges.

It also reframes two earlier records. In [P-0001-storage-layout](P-0001-storage-layout.md) the layout choice is unchanged, and its Postgres-specific parts become the Postgres implementation under this substrate decision. The framing of the substrate as hard-locked, in the [Frame](../intent/mnemra-core-frame.md) (the [design document](../glossary.md#frame) that records operating constraints) and the [Architecture Overview](../architecture/overview.md), is replaced too. The ADR doesn't override any entry in the [`DEFAULTS.md`](../glossary.md#defaultsmd) baseline.

## Context and Problem Statement

The WS-E-2 Frame and the constraints for V0 (the first version) treated the storage substrate (PostgreSQL plus extensions) as a **hard-locked brief constraint**. It was carried forward from an older spec written before discovery, recorded as "hard-locked", and never derived against alternatives. The Frame named only a slot for the storage *layout*, which [P-0001-storage-layout](P-0001-storage-layout.md) resolved. There was **no ADR slot for the substrate or engine**, because the substrate was treated as settled input and not as a decision.

A storage-engine evaluation then re-opened the substrate on its merits. Three parallel passes scored these options against one scorecard with 15 axes:

- Postgres used as a multi-model database
- unified multi-model engines, with SurrealDB as the flagship
- polyglot best-of-breed (several specialized stores combined)

A license gate (pass or fail) was applied first. The survivors were then compared on capability. The evaluation also raised two further questions that the earlier framing had already answered the opposite way. One was the engine choice (embedded Postgres or an external instance). The other was the storage surface (a trait that any engine can be swapped behind, or a trait shaped around Postgres).

The decisions that came out of the evaluation had **no home** in the current WS-E-2 ADR set. This ADR is that home. It locks the substrate, the V0 engine, the V0 stack, the adoption posture for each capability, and the storage-surface contract. It reframes the layout ADR, the Frame and the overview to match. It also records, as context for later work, what happens with the borrowed methods and the managed tier.

## Decision Drivers

- **Survives-on-merits, not incumbency.** The carried-forward choice must clear the same usefulness-first bar as any other substrate. An option is ruled out only for an intrinsic reason that doesn't depend on timing (architecture, license, mathematics). A feature deferred on a roadmap is a condition on capability, never a verdict of "not useful". (Anchored on the Honesty value: framing the case on affirmative merits resists a survivor-bias reading.)
- **License posture is a hard gate for a redistributed Apache-2.0 product with a managed tier.** The substrate ships inside the single self-hosted binary (the design intent is embedded by default), so any field-of-use restriction passes on to downstream users. The license is a pass/fail gate applied *first*, not a scored axis. (Honesty; Migration cost.)
- **Multi-tenancy, single-transaction supersession, and operational maturity are the identity-bearing axes.** mnemra's main guarantees depend on these, not on the raw capability ceiling. The guarantees are workspace-scoped isolation, deterministic keyed supersession (replacing an item by its key) as one atomic write, and a sold managed tier staked on the substrate. (Security; Quality outranks cost.)
- **Smallest mature mechanism at V0; extensions earn their place on named trip-wires.** A capability beyond the minimal stack (called "A1-clean", defined under D2) is adopted only when a named trip-wire, fired mechanically, shows that the capability is load-bearing. ([P-Defer](../glossary.md#p-defer), which defers a mechanism choice until evidence forces it, and its rule DF1, which requires a named trigger; Simplicity.)
- **Lock the contract, vary the implementation, and lock only what is intrinsic.** The storage surface is locked as a trait that doesn't depend on any engine. The implementation (Postgres) varies behind it. The lock is scoped to the assumptions it was made against. ([P-LockContract](../glossary.md#p-lockcontract); the recorded trade-off between it and [P-PreserveDecisionSpace](../glossary.md#p-preservedecisionspace) on when to lock.)
- **Correct sizing for the commercial envelope.** mnemra's operating range (teams of 10 to 300 engineers, low thousands of artifacts, about 1M tokens, no stated QPS) sits three orders of magnitude below every point where a best-of-breed stack starts to pay off. Capability that a polyglot stack would buy can't be used here. (Simplicity; Dogfooding, meaning actual scale and not imagined scale.)

## Considered Options

The evaluation closed these on their merits. They are recorded here, as P-PreserveDecisionSpace requires (keep rejected options and their reasons), and are not re-derived.

1. **PostgreSQL on merits, behind an engine-agnostic swap trait (chosen).** After the license gate, Postgres is the only contender that is license-clean, credible on capability and operationally mature. Storage sits behind a swappable `Storage` trait, and Postgres is the only implementation built.
2. **A unified multi-model engine (SurrealDB / ArangoDB).** These have the strongest capability columns (native vector, graph and hybrid RRF, or reciprocal-rank fusion, in one engine that can be embedded in process). **Gated out.** Both ship under BSL 1.1. Its field-of-use restriction on redistribution breaks the Apache-2.0 open-source identity and the sold managed tier for every shipped version, on a rolling clock. The unified engines with clean licenses each fail a different intrinsic axis (Gel is Postgres underneath; Kùzu's repo is archived).
3. **Polyglot best-of-breed (service or embedded composite).** **Gated or killed on two intrinsic grounds.** The variant built from separate services taints the Apache-2.0 composite (Neo4j is GPL/AGPL, Memgraph is BSL). The embedded composite can't deliver atomic supersession across stores in a single transaction, which is mnemra's main guarantee. It also has no viable embedded graph component under an Apache-compatible license (Kùzu is archived).

## Decision Outcome

The full text of the ratified decisions follows. Each one is locked and anchored to the value, principle or ruling that supports it.

One part of D8, the reconciliation of the observability hypertables, collided with [P-0004-observability-shape](P-0004-observability-shape.md), which was accepted at the time. It was carried as escalation E1. **The maintainer settled it on 2026-06-09 (re-derive now).** The observability design is re-derived around separating the generation of telemetry from its storage, giving the [observability baseline](../architecture/overview.md#observability). That separation is a theory trait: telemetry is emitted, not stored inside the application. P-0004 is `deprecated` with no successor ADR. So D8 now reads cleanly here (see D8).

### D1 — PostgreSQL ratified as the storage substrate (on merits)

**The system SHALL use PostgreSQL as its storage substrate.** Postgres survives the license gate as the only contender that is clean, capable and mature. It also wins outright on the identity-bearing axes. It is the reference implementation for multi-tenancy (workspace-scoped Row-Level Security, or RLS). It delivers single-transaction keyed supersession as one `BEGIN…COMMIT`. And its decades of maturity in backup, point-in-time recovery (PITR) and observability are a quality requirement for a product that is sold. The carried-forward choice survives on merits, not incumbency. *(Anchor: ratified D1; Security, Quality outranks cost; rule S2 of the P-StackDiscipline principle on technology choices, under which an incumbent is graded on fit and not on installed base.)*

### D2 — V0 stack is A1-clean; extensions on named trip-wires (adoption principle)

**The V0 stack SHALL be A1-clean: pgvector HNSW + native full-text search + recursive CTEs + JSONB.** HNSW is a vector index type, and CTEs are SQL common table expressions. No Postgres extension beyond pgvector is adopted at V0. Each further capability earns its place against a named trip-wire that fires mechanically. D3 owns the keyword leg, D4 the graph leg and D8 the time-series leg. This is the adoption *principle*. The legs apply it and can each be decided on their own. The alternative, a full-extension stack ("A2"), has costs that are paid from day one: operational composition, loss of managed-Postgres options, and the Apache AGE extension lagging behind Postgres versions. Its benefits aren't needed until the specific trip-wires fire. *(Anchor: ratified D2; P-Defer / DF1; Simplicity.)*

### D3 — Keyword leg: native FTS at V0; `pg_textsearch` on a fidelity trip-wire; AGPL gated out

**The keyword leg SHALL use native Postgres full-text search at V0.** Hybrid retrieval (dense vectors plus keywords, combined by reciprocal-rank fusion) is available at V0, but its keyword leg isn't BM25, the standard ranking function. Postgres's `ts_rank` scores term frequency and proximity. It lacks inverse document frequency, term-frequency saturation and length normalization. So the trip-wire is about BM25 *fidelity*, not about having hybrid retrieval.

**Trip-wire (DF1, named instrument):** a regression test that compares `ts_rank` with BM25 on recall and precision at k, against a golden query set, run periodically. It fires when the BM25 leg measurably beats `ts_rank` by a margin worth the extension's cost. At that point, adopt `pg_textsearch` (from Tiger Data, under the PostgreSQL license, which is in the "Green" license tier, and it is true BM25). The dependency gate SHALL keep AGPL BM25 options (`pg_search` / VectorChord-bm25, "Red" tier) out by default. Adopting one requires explicit Red-tier sign-off. *(Anchor: ratified D3; P-Defer / DF1; license-tier gate per the workspace dependency-approval tiers.)*

### D4 — Graph leg: recursive CTEs at V0; Apache AGE deferred to a strain trip-wire

**The graph leg SHALL use recursive CTEs over the shallow edge model at V0.** mnemra's edge model is shallow (a parent pointer plus typed shallow edges, held in frontmatter at V0), and recursive CTEs handle it natively.

**Trip-wire (DF1, named instrument):** logging on the graph-traversal path for query latency and expressiveness. Log the latency of multi-hop CTE queries, and flag any traversal that the CTE path can't express or serves above an acceptable latency bound. The trip-wire fires on a logged incident from the project's own use where the CTE path can't serve a real multi-hop query with acceptable latency and expressiveness. At that point, adopt Apache AGE (Apache-2.0, Green tier, supports the openCypher query language). AGE is immature: it is validated on PG13 to PG16, has limited PG17 support, implements a subset of openCypher, and becomes the laggard that holds back the instance's Postgres upgrades. That cost is paid only against the named need. *(Anchor: ratified D4; P-Defer / DF1.)*

### D5 — Storage surface: engine-agnostic, swappable `Storage` trait (one implementation)

**The storage surface SHALL be an engine-agnostic, swappable `Storage` trait. Postgres SHALL be the only implementation built at V0; no second adapter is built.** This **reverses** an earlier classification held in the workspace-private architecture overview: "Postgres-natural / no-swap / two-adapter-test-does-not-apply". The hard-locked substrate framing in this repo's Frame and overview reflected it. Storage is now behind a seam that doesn't depend on the engine, where before it was deliberately shaped around Postgres. SurrealDB is kept as a source of a **borrowed method** (`search::rrf()`, see D6). It isn't an engine here and isn't a second adapter.

The contract is locked because it is intrinsic to what the storage layer is (P-LockContract: lock what is intrinsic, even when it isn't exposed until later). A second adapter is *not* built now (P-Defer). There is only one way a second engine (SurrealDB) escapes the BSL redistribution problem that rules it out: as an external instance run by an operator for internal use by the project itself. That backend can never become the shipped default or rescue the managed tier. Building it now would spend scarce founder hours on a path that can't ship.

**Re-open the second-adapter question (DF1 trip-wire) when EITHER of these happens:**

- (a) The Postgres graph side measurably strains on a real multi-hop need. This is *the same logged signal that fires D4's AGE trip-wire*, so if D4 fires, re-evaluate this at the same time.
- **OR** (b) An engine relicenses its core to a Green tier (Apache/MIT) and becomes a candidate that could *ship* as the default. A quarterly license watch over the candidate engines' repos (SurrealDB, ArangoDB, a revived Kùzu fork) detects this.

Both conditions can be detected mechanically. Neither relies on "someone will remember." A new shippable candidate would slot in behind this same trait. *(Anchor: ratified D5; P-LockContract; P-Defer / DF1; the trade-off between P-LockContract and P-PreserveDecisionSpace on when to lock.)*

The `Storage` trait is exercised by Postgres (the production implementation) and by an in-memory test adapter. That test seam is why a trait is worth having even with only one production engine. The reasoning is older than the swap-trait decision: a `Storage` trait with a single implementation was already part of the design, for in-memory testing and to decouple the host layer. D5 widens it from deliberately Postgres-shaped to engine-agnostic.

The trait also has a design-time "two-adapter test" (would a second implementation be able to satisfy the contract?). It binds **two** equal contract invariants, both recorded in the note on multi-tenancy and transactions below. One is single-transaction keyed supersession (the transaction, or unit-of-work, surface). The other is **workspace-scoped tenant isolation**. Any candidate replacement must preserve both. An adapter that can't express either one fails the two-adapter test and doesn't satisfy the contract.

### V0 engine: embedded Postgres

> ⛔ **SUPERSEDED by §Amendment 2026-10-19 (#4018), approved 2026-10-19 (#4018 activity 7800).** The text below is retained as the record of the embedded-engine decision and the evidence it was made on; the V0 engine under the amendment is a separate, operator-run PostgreSQL instance. D1, D2, D5 and D8 are unchanged.

**The V0 engine SHALL be embedded Postgres** (`postgresql_embedded` with `pgvector` compiled/bundled via `postgresql_extensions` / `pgvector_compiled`), not an external Postgres server that the operator provisions. It was chosen over embedded SurrealDB after a measured spike (a short experiment) on an Apple M4. Postgres was 8× lighter at idle and 20× lighter under workload. pgvector ran cleanly on Apple Silicon, while SurrealDB v3.1.3 hung when `.bind()` was combined with KNN (nearest-neighbor) queries. The embedded engine ships *with* the single self-hosted binary, and pgvector is bundled or compiled in, not installed through the operating system. This is the storage side of the "single self-hosted binary, embedded-default" deployment posture. *(Anchor: ratified V0-engine decision; Dogfooding, since measurement overturned the hunch that Postgres was the heavier option.)*

This engine choice **shows the earlier external-instance deployment framing to be false**. That framing assumed an operator would provision a Postgres server and install extension binaries through the operating system before running `mnemra init`. The storage requirements that carried it are corrected in the spec (see the spec amendments below). `mnemra init` enables a bundled pgvector against the embedded engine. It doesn't require a `pgvector` binary installed on an external server, and (per D8) it doesn't enable TimescaleDB at all at V0.

### D8 — Time-series: plain timestamped tables at V0; TimescaleDB demoted to a trip-wire

**The time-series *storage shape* (the content-substrate's own time-series tables) SHALL use plain timestamped Postgres tables at V0; TimescaleDB is demoted off the V0 stack to a latency/storage trip-wire.** TimescaleDB had come into the V0 stack from the legacy carry-forward without examination. It was the same default, never tested on merits, that this study corrected for pgvector. Plain timestamped Postgres tables handle mnemra's actual time-series workload, at a scale of low thousands of artifacts. TimescaleDB's hypertables, columnar compression and continuous aggregates only pay for themselves orders of magnitude higher.

Demoting it leaves the engine choice unchanged (TimescaleDB is a Postgres extension) and keeps the V0 stack on commodity managed Postgres. TimescaleDB is also heavy to operate. Installing it needs `shared_preload_libraries` and an instance restart, not a hot `CREATE EXTENSION`. And hypertables don't round-trip through vanilla `pg_dump`/`pg_restore`; they need `timescaledb_pre_restore()`/`post_restore()` and a matching version.

**Trip-wire (DF1, named instrument):** add TimescaleDB when a logged **threshold for query latency or storage cost on the metrics/events tables** is crossed during the project's own use. That is a concrete logged signal, not "when metrics grow." *(Anchor: ratified D8; P-Defer / DF1; Simplicity.)*

**Scope boundary and observability reconciliation (resolved; this was escalation E1).** D8 as ratified is about the *storage shape* for time-series data. But the designed tier of WS-E-2 had also committed the **observability** metrics and events surfaces to TimescaleDB **hypertables**. That commitment was in [P-0004-observability-shape](P-0004-observability-shape.md), accepted at the time, and in the locked spec. The spec items were [requirements](../glossary.md#r-codes) R-0004-a/b/c/e and R-0013-c, the health endpoint's `timescaledb` field, and R-0013-a's `CREATE EXTENSION timescaledb`. D8 reaches the same two surfaces, since its rationale names `dispatch_metrics` and events as the workload that plain tables serve.

The rule on when to lock applies here. P-0004's lock of 2026-05-24 is *scoped to the assumptions it was made against*. D8, ratified 2026-06-07, is a later change that falsifies the assumption about the time-series backend. So P-0004 is re-derived against the new situation instead of being honored as if nothing had changed (this is an anti-example under P-LockContract: a freeze doesn't survive a reshaping of what it covers). The *scope and sequencing* of that re-derivation was the maintainer's call, carried as escalation **E1**.

**The maintainer settled E1 on 2026-06-09: re-derive now.** Three things follow, in the same change:

- The observability design is re-derived around separating telemetry generation from storage, giving the [observability baseline](../architecture/overview.md#observability) (a theory trait: emit, don't store).
- P-0004 is **`deprecated`** with no successor ADR.
- The spec's observability requirements (R-0004-a/b/c/e, R-0013-c, the `CREATE EXTENSION timescaledb` step, the `timescaledb` field in the health response body) are re-derived to the generation-side baseline. That baseline is stdout, OpenTelemetry (OTel) and health first, with no observability hypertables in the application.

No contradiction between ADRs remains. P-0004 is deprecated, and D8's demotion now reaches the observability surfaces in a way that matches the baseline in the overview. *(Anchor: D8; E1 disposition 2026-06-09; the observability baseline.)*

### Multi-tenancy and the single-transaction supersession surface

Postgres RLS *is* the reference implementation for workspace-scoped isolation. That holds only when its operational preconditions are met, and omitting any one of them is a silent risk of leaking data across tenants. They are **requirements**, carried from the ratified evaluation (its item M4) into this ADR. They are cross-referenced to [P-0009-rls-admin-token](P-0009-rls-admin-token.md), which owns the role model and the path for activating RLS policies in V0.1 and later.

1. **The application role MUST NOT hold `BYPASSRLS` and MUST NOT be a superuser.** Superusers and `BYPASSRLS` roles bypass every policy by default, so mnemra-core connects to the database as an ordinary role.
2. **`ALTER TABLE … FORCE ROW LEVEL SECURITY` is required if the application role owns the tables.** Table owners are exempt from their own RLS unless `FORCE` is set.
3. **The tenant key MUST be set per-transaction, not per-session.** Behind a connection pooler in transaction mode, use `SET LOCAL app.workspace_id = …` *inside* the transaction. A bare session-level `SET` stays on the physical connection and leaks to the next tenant that checks that connection out of the pool. (P-0009 already specifies `SET LOCAL` for the `mnemra.workspace_id` / `mnemra.role` session settings at the request boundary. These preconditions are the operational guard around that mechanism.)

These preconditions take effect when RLS policies are activated in V0.1 or later. At V0, enforcement happens in the application layer, per [P-0006-v0-tenant-enforcement](P-0006-v0-tenant-enforcement.md) and [P-0009-rls-admin-token](P-0009-rls-admin-token.md). They are stated here so the substrate decision carries them and they aren't left as implementation trivia.

**The swap-trait's design-time two-adapter test binds two co-equal contract invariants**: single-transaction keyed supersession *and* workspace-scoped tenant isolation. Both bind at the contract level, as things any adapter must be *able* to preserve in the storage layer. That is independent of when RLS policies are activated. V0 isolation enforcement is in the application layer per [P-0006-v0-tenant-enforcement](P-0006-v0-tenant-enforcement.md).

1. **Single-transaction keyed supersession.** The engine manages supersession by key as one atomic operation: insert the new version row, set the forward pointer, delete the superseded vector and update the full-text index. In Postgres that is one `BEGIN…COMMIT`. A polyglot stack structurally can't deliver this guarantee. The `Storage` trait's transaction (unit-of-work) surface MUST preserve it. Any future second implementation behind the trait must perform these writes as a single unit that commits or rolls back as a whole, or it doesn't satisfy the contract. So the trait exposes a transaction boundary, not writes that each autocommit.

2. **Workspace-scoped tenant isolation.** Isolation between tenants is a first-class contract requirement, equal in weight to atomic supersession. It isn't a detail of the Postgres implementation. Any conforming adapter MUST enforce it so that operations run in one workspace's context can't read or change another workspace's rows. That preserves the guarantees established by [P-0001-storage-layout](P-0001-storage-layout.md) and [P-0009-rls-admin-token](P-0009-rls-admin-token.md). The Postgres implementation does this with RLS plus the preconditions above (no `BYPASSRLS` or superuser, `FORCE ROW LEVEL SECURITY`, per-transaction `SET LOCAL`, per P-0009). A non-Postgres adapter must provide an equivalent guarantee in its storage layer. An adapter that can't enforce tenant isolation **fails the two-adapter test** and doesn't satisfy the contract. The standing is as binary as for atomicity, so the test exercises workspace isolation (an identity-bearing axis under D1) and not only atomic transactions.

*(Anchor: ratified single-transaction-supersession finding; D1 multi-tenancy identity-bearing axis; P-0001, P-0009; P-LockContract, since the contract is what a swap candidate must satisfy.)*

### Consequences

**Good:**
- The substrate is now a decided item with an explicit set of options on record (P-PreserveDecisionSpace), not an unexamined carry-forward.
- Storage sits behind an engine-agnostic seam (D5). If an engine is relicensed to Green in the future, it slots behind the same trait without re-architecting call sites (P-LockContract).
- The V0 stack runs on commodity managed Postgres. RDS, Aurora and Cloud SQL all ship pgvector, and full-text search, CTEs and JSONB are core features. So portability to managed services is intact at V0 and degrades only when a capability trip-wire fires.
- V0 uses the smallest mature mechanism (D2). The operational cost of each extension (composition, lost managed options, version lag, restart to install) is paid only against a named need.
- The embedded engine ships with the single binary. V0 needs no Postgres server provisioned by an operator and no extension binaries installed through the operating system.

**Bad / Trade-offs:**
- D5 reverses a classification that had been locked. The Frame, the overview and P-0001 must be reframed in the same change (done, see below). The workspace-private `architecture-overview.md` carries the same stale classification, as a separate follow-up.
- The swap trait has the cost of a single implementation. It is a seam that no second engine exercises yet. The in-memory test adapter justifies it, as does its role as the place to re-open D5 when the trip-wire fires.
- **D8's observability reach required re-deriving the accepted observability ADR (was E1, now resolved).** D8 takes TimescaleDB off the V0 stack, which affects the metrics and events surfaces that P-0004 had committed to hypertables. The maintainer settled this on 2026-06-09 with "re-derive now". P-0004 is `deprecated` with no successor ADR, and the observability design is re-derived around separating generation from storage, per the [observability baseline](../architecture/overview.md#observability). The time-series backend decision is now consistent: plain timestamped tables for the storage shape, and no observability hypertables in the application (at V0, telemetry is emitted and not stored in the application). No contradiction remains.
- Hybrid retrieval at V0 ships with a keyword leg that isn't BM25 (D3). BM25 fidelity is a measured trip-wire, not a V0 guarantee.

## Pros and Cons of the Options

### PostgreSQL on merits, behind a swap trait (accepted)

- Pro: The only contender left after the gate that is license-clean, capable and mature. It wins outright on multi-tenancy, single-transaction supersession and correct sizing.
- Pro: The engine-agnostic seam keeps open the option of a relicense or a change in the field, without building a second adapter.
- Pro: The V0 stack is portable to managed Postgres, and the embedded engine ships with the binary.
- Con: Reverses a storage classification that had been locked (handled in this change).
- Con: The swap trait has only one implementation at V0.

### Unified multi-model engine (SurrealDB / ArangoDB)

- Pro: The strongest capability column. Native vector, graph and hybrid RRF in one engine, embeddable in process. `search::rrf()` expresses mnemra's hardest retrieval constraint in one query.
- Con: The core is under BSL 1.1. Its field-of-use restriction on redistribution breaks the Apache-2.0 open-source identity and the sold managed tier, for each version, on a rolling clock. This rules it out for an intrinsic reason that doesn't depend on timing.
- Con: The unified engines with clean licenses fail other intrinsic axes (Gel is Postgres underneath; Kùzu is archived).

### Polyglot best-of-breed

- Pro: The highest capability ceiling (approximate nearest-neighbor search at extreme scale, graphs with millions of edges, monitoring-grade time-series).
- Con: Can't deliver atomic supersession across stores in a single transaction, which is mnemra's main guarantee (a structural kill).
- Con: No viable embedded graph component under an Apache-compatible license (Kùzu is archived). Graph engines run as separate services taint the Apache-2.0 composite (Neo4j GPL/AGPL, Memgraph BSL).
- Con: The extra quality it buys can't be used at mnemra's commercial envelope, which is three orders of magnitude below every crossover point.

## More Information

**Method-borrows (D6) → retrieval ADR (deferred, not authored here).** The evaluation carried four reusable *methods* forward (the engines are out, the patterns are in):

1. Fusing BM25, dense search and RRF in a single query (`search::rrf()`), as the ergonomic reference target for mnemra's retrieval, which does the fusion on the application side over Postgres.
2. `pg_textsearch` as the named Green BM25 default (the way out of the AGPL trap).
3. SQL patterns for collapsed-tree or multi-resolution embeddings, and for keyed supersession through a normalized topic key.
4. Borrowing the graph *model*, not a graph *engine*.

**These belong to the retrieval-layer ADR, which doesn't exist yet and is NOT authored in this change.** The decision is to defer all four to that future ADR (content: carry all four; anchor: ratified D6). The **named tripwire (DF1)** is the authoring of the retrieval-layer ADR: the borrowed methods land when it is written, and this note is its source of context. They are recorded here so they aren't lost in the meantime.

**Managed-tier note (D7): skipped.** Going commercial is a maybe-never, and V0 is embedded. Per the ratified D7, no managed-tier content is written. The *fact* about managed portability (the V0 stack runs on commodity managed Postgres, and portability degrades as each extension trip-wire fires) is recorded in the Consequences above as a planning fact, not as a design for a managed tier.

**Cross-references:**
- [P-0001-storage-layout](P-0001-storage-layout.md): its "C1" single-document layout is the Postgres *implementation* under this substrate decision. The layout is unchanged. Its Postgres-specific parts fall under D1 and D5, and its TimescaleDB references are stripped or demoted per D8.
- [P-0004-observability-shape](P-0004-observability-shape.md) (`deprecated`, no successor ADR), now covered by the [observability baseline](../architecture/overview.md#observability). D8's observability reach was reconciled by re-deriving the observability design around separating generation from storage, to the baseline in the overview (E1 settled 2026-06-09 with "re-derive now"). P-0004 is deprecated, not superseded.
- [P-0006-v0-tenant-enforcement](P-0006-v0-tenant-enforcement.md) and [P-0009-rls-admin-token](P-0009-rls-admin-token.md) own the V0 enforcement in the application layer and the path for activating RLS policies in V0.1 and later, which the multi-tenancy preconditions bind to.
- [Frame](../intent/mnemra-core-frame.md) (its storage-shape section and Tier-A slot table) and [Architecture Overview](../architecture/overview.md) (storage classification and TimescaleDB references) are reframed in this same change.
- Source: the locked storage-engine evaluation of 2026-06-07, ratified by the maintainer. It carries the full rationale, the 15-axis matrix, the mechanism of the BSL redistribution problem, the block of RLS operational preconditions, the falsifiable bars and the subsection on operations gaps.

---

## Escalation E1 — D8 vs P-0004 observability hypertables (RESOLVED 2026-06-09)

D8 moves TimescaleDB off the V0 stack in favor of plain timestamped tables. But two records committed the metrics and events surfaces to TimescaleDB hypertables, and those are the same surfaces D8 reaches. The records were [P-0004-observability-shape](P-0004-observability-shape.md), accepted at the time, and the locked spec (R-0004-a/b/c/e, R-0013-c, R-0013-a's `CREATE EXTENSION timescaledb`, the health endpoint's `timescaledb` field). The *principle* was already decided by canon (the recorded architecture rules): P-0004's freeze had been falsified, so it is re-derived against the situation after D8 (P-LockContract's rule on when to lock). What was open was the *scope and sequencing*. P-0004 and the R-0004 and R-0013-c requirements could be re-derived within the same change, or that work could be sequenced as a tracked follow-up. That was the maintainer's call.

**Disposition (maintainer, 2026-06-09): re-derive now**, with a deeper architectural direction: separate the *generation* of observability data from its *storage*. The design is re-derived to the [observability baseline](../architecture/overview.md#observability) (the separation is a theory trait; P-0004 is `deprecated` with no successor ADR).

- The server emits telemetry (structured logs on stdout, OTel traces and metrics, health endpoint first) from the bare shell, independently of any storage.
- The observability *storage* backend is deferred behind that separation and isn't locked. The options are {Prometheus, InfluxDB, TimescaleDB, plain Postgres tables}, with a named tripwire.
- The standalone binary survives, because observability storage is external infrastructure run by the operator.
- The spec's observability requirements are re-derived to this baseline in the same change.

The "NOT locked here" carve-out in D8 is removed (above), and P-0004 is deprecated with no successor ADR. E1 has nothing left open. This record preserves the history (P-PreserveDecisionSpace).

---

## Amendment 2026-10-19 — V0 engine: a separate, operator-run PostgreSQL instance; supersedes "V0 engine: embedded Postgres"

**Status: APPROVED by the maintainer 2026-10-19 (#4018 activity 7800) at commit `08f4b8e`, after six DRAFT revisions (r1 to r6), four review rounds and a final pass.** The revision notes below are kept as the record of how the decision converged. The amendment follows the precedent of dated, in-place `§Amendment` sections in [P-0003](P-0003-plugin-manifest.md) ("Amendment 2026-06-30", "Amendment 2026-07-07"). The lifecycle rule was **RULED 2026-10-19** (activity 7793): an accepted ADR changes by a dated amendment section added in place. The [ADR README](README.md) now says so, and keeps supersession-only as the rejected alternative with its reason. The text is written for an implementer arriving cold. The deliberation is on task #4018; the decisions and the options they were made against are here.

### Context — what changed since the "V0 engine" decision

The "V0 engine: embedded Postgres" subsection above was ratified on 2026-06-07, on a measured spike (idle and workload memory compared with embedded SurrealDB) and on the design intent of a single binary. A ruling on durability on 2026-09-15 then kept it. An external Postgres provisioned by the operator was "a future engine, not V0" because "it moves the durability problem to the Postgres server rather than solving it" (register entry, the Frame's §Storage shape, preamble of spec requirement R-0116).

The maintainer's standard for reopening a decision is that a ruling holds against repetition but not against new evidence. Six items met that standard, and each is a way the **embedding crate** deviates from vanilla Postgres, not a property of Postgres. The list below continues past those six. Items were MEASURED in the implementation lane on 2026-10-15/16 unless marked otherwise, and are recorded on #4018.

1. `postgresql_embedded` 0.20.4 `start()` passes `-F` to the postmaster, which sets `fsync = off` with command-line precedence. Spec R-0116-d existed to fence this.
2. Its `initialize()` passes `initdb --pwfile`. R-0116-e existed to fence this.
3. Its default data directory is temporary and deleted on drop. That is the defect behind #3565, a default that mnemra then selected (`libs/mnemra-host/storage/postgres/engine.rs:617`, `.temporary(true)`, MEASURED at `57cfeca`).
4. Its `Drop` runs `pg_ctl stop -m fast` whenever `postmaster.pid` exists. That stops a process by pid alone, with no identity check (blocker B1 of the R-0116 plan, its decisions D5/D12/D18).
5. Downloaded binaries execute before the host's hash pin is checked, and most installed files aren't pinned (#3616).
6. `zip` enters the dependency graph only through the pgvector installer in `postgresql_archive`. Every zip 8.x was yanked for security on 2026-10-16 and three RustSec advisories followed. The advisory gate stayed green only through scoped ignores (#4017; `deny.toml:91-117` at `57cfeca`).
7. The R-0116 plan (revision r4, 2026-10-15) grew to ten tasks and five decisions, largely to work around items 1 to 5. Its question P-2 was whether to take two more crates from the same family as direct dependencies.
8. **Added at the gate (MEASURED by Sage, the researcher, 2026-10-19, and spot-checked by the lead):** the embedded version pins are below both security floors. `=16.4.0` (`engine.rs:216`) is exposed to 49 of the 55 CVEs that affect 16.x (the floor is 16.15). The portalcorp pgvector channel (`=0.16.105`, `engine.rs:225-229`, bundling pgvector 0.8.0) is exposed to all three pgvector CVEs, including the code-execution one rated 8.8 (the floor is 0.8.7). That channel's newest tag still bundles 0.8.0, so the embedded design **could not reach the floor at all** without changing channel. Under the operator model, the operator reaches it by installing a current release.

The maintainer's rulings, verbatim, from #4018:

- 2026-10-16 (activity 7091): "Operator; mnemra connects"
- 2026-10-18 (7470): "we are moving to a separate normal postgres instance, i got caught up in the convience trap of creating a standalone with more tools and 3rd party ones, sometimes its ok, but right now it was only convienent"
- 2026-10-18 (7471): "so normal postgress and we'll install pg_vector ourselves as the local operator of that postgres … these are the requirements we have on a postgres instance and we'll need to the ability to verify if required"
- 2026-10-16 (7261): every delegated policy "is verified at startup and fails closed"
- 2026-10-19 (7749): the host stays up, does not serve, reports why, retries and can be forced to retry
- 2026-10-18 (7472): the persistence defect was mnemra's own `.temporary(true)`, not a property of embedding

**Revision r2, 2026-10-19**, followed the reviews of the first draft by Warden (security, two blockers), Bolt (operations) and Charon (conformance with the architecture canon), and the maintainer's rulings on #4018 activities 7761, 7762 and 7771. The changes:

- The order is engine-first (AE3, RULED).
- There are two database roles (AE7, RULED).
- There is no soft class of requirements at V0 (AE2, RULED).
- A problem with the database password file leaves the host up and reporting (7762).
- The three existing checks on mnemra's own files still exit the process, to be revisited as a follow-up (7761).
- Three risks are accepted, with register entries `AR-0011` to `AR-0013` (7771).
- Spoofing of a local server is **not** accepted and is mitigated (spec R-0117-f, R-0119-c/-d).

A note on identifiers (Charon's finding C5): this amendment's escalations are **AE1 to AE10** and its decisions **DE1 to DE10**. They don't overlap with P-0010's own D1 to D8 and E1. Decisions of the R-0116 plan are cited as **plan-D*n*** and its spec gaps as **plan-SG-*n***.

### Decision outcome

**DE1: The V0 engine SHALL be a separate, vanilla PostgreSQL instance the operator installs and runs, reached by connection configuration.** The host owns no database cluster: no download, no `initdb`, no `pg_ctl`, no data directory, no `CREATE EXTENSION`. `postgresql_embedded`, `postgresql_extensions` and `postgresql_archive` leave the dependency graph. D1 (Postgres on merits), D2 (A1-clean stack), D5 (engine-agnostic `Storage` trait, one implementation) and D8 stand unchanged. This amendment changes only the engine subsection. The ruling of 2026-09-15 is superseded on new evidence and recorded below as a rejected alternative, with the reason it lost. *(Anchors: maintainer rulings 7091/7470/7471, on which DE1 rests; the Simplicity value, since the smallest mechanism that solves the problem is no lifecycle code at all; the Security value, since items 5 and 6 above are supply-chain exposure that the host no longer carries.)*

**DE2: Every policy the host delegates to the operator is a requirement on the instance, verified by the host over its serving role on every start, retry and forced retry, failing closed; what cannot be verified is named in one list the host itself emits; and the host uses two roles.** The requirements are spec R-0117 (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), and **every clause is hard at V0** (ruling 7761).

"Fails closed" means **refuses to serve**. The host stays up, readiness is false and gives the reason, no MCP (Model Context Protocol) verb executes, and the host retries. A result of `unverifiable` (the role couldn't read a setting, or the check didn't complete) is treated as unmet, never as met.

There are **two roles** (ruling 7771, confirming #3591 activity 7289):

- An **owner role** owns every schema object. It is used only by `mnemra init`, under its own credential.
- A **serving role** has DML grants only. It owns nothing, is a member of no other role, and holds none of `SUPERUSER`/`BYPASSRLS`/`CREATEROLE`/`CREATEDB`/`REPLICATION`. Every check verifies this, including transitive membership against an empty allowlist (spec R-0117-c).

The operator creates both from the output of `mnemra check-db --setup-sql`. Passwords are set on the client side through `\password`, so no secret lands in SQL history. *(Anchors: **maintainer ruling 7261 item 1** is the primary anchor for verifying a delegated policy at runtime. No canon principle reaches this case (the P-VerifyInheritedState principle covers handoffs between agents), and the canon question is filed as #4050 instead of being invented here. P-SecurityLayered, a principle under which a control that errors denies. P-LeastAuthority: the serving process never holds authority to change the schema, and the check runs with no authority above what the role's job needs. P-GuaranteeByMechanism: a test asserts that the list of obligations and the deployment document are equal.)*

**DE3: Startup check, readiness and liveness are three contracts on three surfaces, never one; no soft class exists at V0.**

- The instance check (one bounded, supervised implementation, spec R-0118-a) gates readiness.
- `GET /ready` says whether a call can be served, why not, and how stale the answer is (R-0118-f).
- `GET /health` says only whether the process is alive and not wedged. It answers from a thread outside the async runtime and never touches the database instance (R-0118-e).
- `mnemra check-db` is the operator's pre-flight and diagnostic command. It is never the body of a probe (R-0118-d/-g).

The probe mapping is: liveness to `/health`, readiness to `/ready`, startup to `/health` or nothing, pre-flight to `check-db`. Over stdio, MCP completes `initialize` and `tools/list` while the host isn't ready. Every call that would dispatch gets a **coarse** `host_not_ready { kind, next_retry_s }`. The caller is unauthenticated while the instance is unreachable, so the detail lives only on `/ready` and in `check-db` (R-0118-h). **There is no `capability_unavailable` error, no `degraded` field, gate or test** (ruling 7771). The design for the first soft requirement, when one appears, is recorded once in R-0118-i, with a test in the migrations suite as its trip-wire.

What the surfaces share is one implementation of the facts probe and the decision. The surfaces themselves stay distinct, because merging them is what makes a database outage restart a process. MEASURED at `57cfeca`: today one route serves all three (`libs/mnemra-host/health.rs:623-639` → `schema/init.rs:757`). So this amends spec R-0004-g and, by inheritance, R-0022-b of the signing-to-runnable spec. *(Anchors: rulings 7749, 7761, 7771, 7787 (the split is RULED; `ready` implies `alive`, never the reverse; see AE1). The Reliability value: degrade gracefully instead of crashing and restarting. The P-ReliabilityTarget principle: readiness is read from the consumer's side. P-CheckCoversTheClaim: a liveness check checks liveness. The Observability value: a checker that stops reporting is detected through staleness instead of being trusted.)*

**DE4: Retry is exponential backoff 1 s → 30 s cap (300 s cap while the only failure is `auth_failed`), measured from check completion, with no attempt limit; a 30 s drift re-check while serving; two-consecutive-successes hysteresis on reachability; `SIGHUP` as the forced-retry trigger (coalesced with an in-flight check), which also reloads the password file and rebuilds the serving pool.** *(Anchors: the Reliability value, where "retries with backoff" is the named standing pattern and timeouts bound every probe. Simplicity: one signal, three constants, no new route or configuration. P-LeastAuthority: the only party that can force a retry already holds the authority to signal the process. Spec R-0004-g keeps the listener `GET`-only and unauthenticated, which rules out a route that changes state. R-0010-g keeps control-plane operations off HTTP.)*

The following were rejected, with reasons in spec R-0118-c/-d:

- a `POST` recheck route on the loopback listener
- an endpoint gated by an admin token
- `check-db` signalling the host
- a fixed interval
- an attempt limit
- re-checking on every readiness probe

The constants themselves are open for the maintainer (AE4).

**DE5: Connection options are built explicitly from a closed allowlist and the driver never sees the URL or the environment; a password lives only in a file read safely on every use and only ever travels over `verify-full` TLS, loopback included; a unix socket is peer-authenticated after a peer-uid and socket-directory check; `~/.pgpass` and `PG*` are made inert by mechanism; `mnemra init` holds a separate owner credential the serving host never reads.** The requirement is spec R-0119. It re-opens and answers the question of storing a credential at rest, which R-0116-e had dissolved. It also mitigates local server spoofing instead of accepting it (ruling 7771). *(Anchors: P-SecurityLayered: enumerate what is permitted, and a control that errors denies. Security: encryption on by default, and no secret in the environment, argv, SQL history or logs. The Data minimization value: peer authentication holds no secret at all. P-CheckCoversTheClaim: the file check runs on the same descriptor that the read uses. The Consistency value: the same file shape as R-0008-e and R-0014-d. Ruling 7762: a bad credential file is a not-ready state, never an exit.)*

The rejected alternatives are:

- a password in the URL or in an environment variable
- a denylist for URLs (the driver's grammar is wider than any list, and an omission fails open)
- `.pgpass` as a second path
- the `<data_dir>/secrets/` layout (R-0116-e's reasons still stand)
- one role for both init and serving (rejected at ruling 7771)

**DE6: Tests obtain Postgres from an operator- or CI-provided server through the existing fixture entry point, from exactly two required environment variables, with three roles per run (a harness role, and a run-scoped owner and serving pair so the host-under-test satisfies R-0117-c), a per-test database cloned from a template that already carries `pgvector`, the superuser URL confined to one gated binary, a refusal to run against a server holding a production store, an orphan sweep scoped to the run's own prefix, a digest-pinned CI service container with a scheduled digest-bump trigger, a fail-not-skip proof step, and a fresh-machine CI job that runs the documented operator path end to end.** The requirement is spec R-0120. The shape of the fixture in the tier-2 CI spec (the spec for a shared test engine) carries over; its wording about the engine doesn't. *(Anchors: R-0018-b, real Postgres and never a mock. The P-TrustworthySignal principle: no skipped tests, no failure that depends on the environment, and proof that the class of skips is absent. P-TestableByDesign: the server is an injected input. P-LeastAuthority: superuser authority is confined to one binary. P-SecurityLayered for the supply chain: the image is pinned by digest, and the pin has a bump that fires on its own because Dependabot is disabled here. P-CheckCoversTheClaim: "a fresh machine reaches serving" is claimed only by a job that does exactly that. Consistency: local runs, CI and smoke tests share one mechanism.)*

The rejected alternatives are:

- skipping tests when the server is absent
- a disposable cluster started by the fixture (this re-creates the host-driven lifecycle rejected at ruling 7091, and packaging belongs to #4019)
- one role for both harness and host (it can't satisfy R-0117-c; Charon's finding C7)

**DE7: The persistence fix is a CORRECTION, never a benefit of the move.** The defect in #3565 was `.temporary(true)` in mnemra's own code. Under DE1 the host owns no data directory of any kind, so the defect has nowhere to occur. The durability requirement stays in the core:

- spec R-0121 covers the invariant, host restarts and loss in the middle of a write
- R-0117-d covers the durability settings, verified on the sessions that writers use, with the pool rebuilt after drift
- R-0117-j item 1 covers data on persistent storage, which belongs to the operator and is named as such

The "hard kill of the storage engine" scenario is dropped from the host's acceptance criteria, with a reason (R-0121-b): the host can't kill an instance it doesn't own, and crash recovery is Postgres's claim under the verified settings. A write can be acknowledged under a weakened setting during a window of up to one check interval. That is an **accepted risk** signed off by the maintainer (`AR-0012`, ruling 7771). *(Anchors: ruling 7472; P-CheckCoversTheClaim; the Honesty value, since the reliance and the window are named.)*

**DE8: The implementation lane's R-0116 durability plan (authored 2026-10-15, revision r4 after three review rounds; ten tasks T1 to T10, twenty decisions D1 to D20, twenty-one spec gaps SG-1 to SG-21; never started; unread by the maintainer; held in the maintainer's private records and restated here rather than linked, per #3591 ruling 7147 / V-DualAudience) is superseded in full.** (V-DualAudience is the value that durable artifacts serve cold readers as well as their authors.) No task survives:

- plan-T1/T2/T5/T6/T8 (data directory, lock, reconciliation, version guard, replacing the executable) no longer have anything to act on
- plan-T4/T7/T10 (persistent engine, `-F` injection, `EngineMode`) have no engine
- plan-T9 (`mnemra init`) is specified again by R-0013-a as amended
- plan-T3 (the operator deployment document) survives as a need, with new content (spec Constraints, "Operator-run instance")

Among its decisions, three carry forward as guidance for planning. These are plan-D4 (substituting `echo.*` for `task.*` in scenarios), plan-D7 (a pinned count for `verify-smoke`) and the shape of plan-D16 (a spawn helper that calls `env_clear` plus a source check proven with a seeded violation, now guarding the test database URLs). plan-D1/D2/D5/D10 to D15/D17 to D20 are moot.

Among its spec gaps:

- plan-SG-1 (stdout or stderr for structured records) and plan-SG-12 (ordering of the listener before configuration) existed before and are still open. Each becomes a tracker task (see Follow-ups below).
- plan-SG-15 is resolved: end of file on stdin is a clean stop (R-0121-a).
- plan-SG-16 is AE9.
- plan-SG-20 is closed by the writer-session check in R-0117-d.
- plan-SG-2/-3/-4/-5/-7/-8/-9/-10/-11/-17/-18/-19/-21 are moot along with R-0116.

Changing the plan's status is a write to a file in the maintainer's private records, for the implementation lane's dispatcher, listed below. *(Anchors: P-LockContract: a lock binds the implementation, not the facts, and later work falsified the world the plan was written for. P-PreserveDecisionSpace: the plan is superseded, not deleted.)*

**DE9: What exits with the embedded engine, per record, and what the move costs.** This amendment implements none of it. The table is the implementation lane's list, with the record that must change for each item.

**One item is labelled as a loss (Bolt's finding M7): the host's supply-chain verification of the database binaries it runs, `KNOWN_GOOD_HASHES` and `verify_pinned_artifacts`, is lost and not replaced.** Under the operator model the host verifies nothing about the binaries it talks to. The supply chain of the installation is the operator's (spec R-0117-j item 3; accepted risk `AR-0011`). A sentence in the first draft about being "compatible with stores initialised under the embedded engine" is moot: the embedded engine never persisted a store (`.temporary(true)`), so no such store exists.

| Exits | Where (MEASURED at `57cfeca`) | Record to change | Tracker |
|---|---|---|---|
| `postgresql_embedded`, `postgresql_extensions` (and transitively `postgresql_archive`, `postgresql_commands`, `zip`) | `libs/mnemra-host/Cargo.toml:31-32`; `Cargo.lock` | Cargo manifests; `deny.toml` `[sources]`/`[bans]` if any entry names them | #4018 |
| The three RUSTSEC zip ignores and their comment block | `deny.toml:91-117` (`unused-ignored-advisory = deny` turns them red once zip leaves the graph, as the file's own comment says) | `deny.toml` | #4017 (done; the exit is this), #4103 to be cancelled (its backport check of 2026-10-30 has nothing to check) |
| `EmbeddedEngine`, `KNOWN_GOOD_HASHES`, `verify_pinned_artifacts`, `EMBEDDED_PG_VERSION`, `PGVECTOR_VERSION`, `install_extension`, the ordering of hash check before execution | `libs/mnemra-host/storage/postgres/engine.rs` (`:216`, `:229`, `:306`, `:391`, `:595-630`, `:700`) | The engine module becomes a connection module: option construction from an allowlist (R-0119), two pools (serving; owner for `init`), the facts probe and check (R-0117/R-0118) | #3616 to be closed as moot: the host executes no downloaded binary, and the supply-chain loss is named (`AR-0011`) |
| The `verify-cold-start` gate and its `GITHUB_TOKEN` precheck; the rule that `just ci` refuses to run without a token | `justfile:756-811`; `_ci-verify-chain` and `-nocoverage` | `justfile`: retire them; add the preflight for two variables (R-0120-c); the "Verify command" rows in `CLAUDE.md` | #3597 (done; the gate retires), #3632 to be cancelled |
| The `~/.theseus` caches and the cache key based on pinned hashes | `.github/workflows/ci.yml:119-123`, `:191-195`, `:305-309` | `ci.yml` gains a `services:` Postgres+pgvector container pinned by digest with `pg_isready`, the setup step, the step proving behavior with the environment unset, the scheduled digest-bump workflow, and the **fresh-machine job** (R-0120-c/-g) | #4018 |
| The postmaster reap in `scripts/ci-reap.sh` and the trap where one lane's `$TMPDIR` reap hits another's | `justfile:940`; `scripts/ci-reap.sh`; `CLAUDE.md` "Embedded Postgres" | Retire or narrow the reap. Its successor is the orphan sweeper keyed on the run prefix (R-0120-a). Delete the trap described in CLAUDE.md | #4018 |
| `tests/common/shared_engine.rs` (`EmbeddedEngine::start()` at `:73`), `tests/postgres_engine.rs`, `tests/postgres_engine_cold_start.rs`, `tests/lint_engine_construction.rs` (R-0032 symbols), exceptions in `tests/common/no_migrate_set.rs` | `libs/mnemra-host/tests/` | Point the fixture at the two test URLs with three roles (R-0120); replace the guard's list of symbols (R-0120-f); the tier-2 spec's own amendment states the new symbols | #4018; the tier-2 spec amendment (design lane; see Follow-ups) |
| The temporary engine at `cmd/mnemra/cmd/init.rs:25` | `cmd/mnemra` | `init` per R-0013-a as amended (owner credential, advisory lock, `--dry-run`); new verbs `check-db` and `ready`; `backup` returns `not_supported` (R-0011-d as amended) | #4018 |
| The `/health` single route with a detail body; the 5-pre check that only calls `check_admin_token` | `libs/mnemra-host/health.rs`; `schema/init.rs:757`; `mnemra_host.rs:521`; `startup/file_mode_check.rs:67,:106` | Two routes per R-0118-e/-f with a property test on status codes. `health_snapshot` becomes the schema half of the facts probe. The defect of returning `200` on `down` (`health.rs:627-629`) is the property test's seeded case. The password file gets its own check based on the file descriptor (R-0119-b), not the path-based 5-pre one | #4018 |
| `#3562` "ship Postgres and pgvector inside the binary" | tracker | **Cancelled (ruling 7793, AE10)**: there is nothing to bundle. Fixing the "Postgres built in" claim on mnemra.dev belongs to #3375, with the wording "one binary; bring your Postgres". README:13 (#3376) likewise | #3562 cancelled; #3375, #3376 |
| These parts of `CLAUDE.md`: the section "Known defect: host data does not survive a restart" (delete when #3565 lands, as it instructs), "Embedded Postgres", the paragraph on zip in the supply chain, the table rows on R-0032 and cold start, the `GITHUB_TOKEN`/sigil recipe | `CLAUDE.md` | Rewrite against R-0117 to R-0121 | #4018 |
| Spec R-0116, its scenarios, the data-directory table, the "Data location and durability" constraint, the `/health degraded and down` scenario | `docs/specs/2026-05-24-mnemra-core-v0-substrate.md` | Superseded in this amendment (banners); content moved as the banners say | this amendment |

**DE10: The engine amendment lands before the #3591 batch (RULED, AE3).**

### Considered options (recorded per P-PreserveDecisionSpace)

1. **Keep the embedded engine and run the R-0116 plan as written.** It lost on items 1 to 7 of the context above. Each of the plan's hardest decisions (plan-D5, plan-D12, plan-D18) existed to fence the crate's deviation from vanilla Postgres, and the advisory gate was green only through ignores. In Peter's words, verbatim: "every time we use someone's tweak to the defaults there is room for oddity to creep in. vs staying with the vanilla \"normal\" options."
2. **The host drives an operator-installed vanilla Postgres through stock `initdb`/`pg_ctl` (local data directory owned by the host).** This keeps durability in the host's hands, keeps most of R-0116 and drops the crate. It lost at ruling 7091. mnemra would still own lifecycle code, so the problems with pid identity and orphaned postmasters would return in mnemra's own code. A managed or remote deployment also still needs a connection path, so that path has to exist anyway.
3. **A lifecycle seam with options 1 and 2 and the connection path behind it, chosen per deployment use case.** It lost at ruling 7091. It is the most code, and it defers the choice instead of making it. The `Storage` trait from D5 is already the seam that matters.
4. **An instance run by the operator and reached through connection configuration (chosen).** The host carries no lifecycle, no download and no pins. Durability settings become verified requirements. The credential question returns and is answered (R-0119).
5. **The ruling of 2026-09-15, "a future engine, not V0: it moves the durability problem to the Postgres server rather than solving it". Superseded.** It lost on new evidence. The durability problem was mnemra's own configuration (ruling 7472), and the embedded engine's "solution" required fencing the crate on three fronts. Under DE2 the problem isn't moved silently: it is stated as requirements the host verifies, plus a named remainder that can't be verified.
6. **One database role that both owns and serves (R-0013-e in the first draft).** The maintainer rejected it at ruling 7771. The owner's bypass of RLS would then be held back by `FORCE` alone, and the serving process would hold standing authority to change the schema. Two roles (owner for `init`, serving for the host) cost one more credential, held only by `init`.

### Consequences

**Good.**

- No third-party lifecycle code, no network egress on first run, no binaries executed before verification, and no zip in the dependency graph.
- The preconditions for the tenant boundary (no superuser, no `BYPASSRLS`, no ownership, no membership, `FORCE ROW LEVEL SECURITY`) are checked instead of assumed. The ruling in #3591 to have RLS in V0 depends on this.
- The serving process never holds authority to change the schema.
- The host runs anywhere a Postgres is reachable, managed Postgres included. D1's consequence about commodity managed Postgres becomes literally true at V0.
- A database outage never restarts the process. A host that is up but not serving is visible as such (metrics, alert).

**Bad / trade-offs.**

- Before first start, an operator must install and run Postgres and pgvector, create two roles and set two passwords. The single-binary story on the landing site changes (#3562 cancelled; the wording "one binary; bring your Postgres" is #3375's).
- A credential can exist at rest (bounded by R-0119).
- **The host's supply-chain verification of the database binaries is lost, not replaced** (`AR-0011`).
- The host can't test the engine's crash recovery and says so (R-0121-b).
- Writes made during up to one check interval can be acknowledged under a weakened durability setting (`AR-0012`).
- A hostile operator, or another principal on a shared instance, is outside the threat model (`AR-0013`).
- Two hosts on one database are **unsupported until #4127**, with a tripwire that detects it (AE9, superseded by the shared-service ruling).
- A daemon deployment has no transport until #4127 (R-0118-k).
- One of P-0010's decision drivers, "the substrate ships inside the single self-hosted binary (embedded-default is the design intent)", is now false as a statement about packaging. The license gate it motivated still applies to what the host links and to what the operator document recommends, and D1 stands on its merits regardless.

### Records this amendment falsifies and does not edit (raise, don't ship stale — P-LockContract), each with what fires its correction

- `docs/specs/2026-07-02-ci-flake-tier2-shared-engine.md` (approved): R-0026's "boots the binary's engine", R-0027's privileged provisioning on `EmbeddedEngine`, and R-0032's symbol list. **It needs its own amendment** (design lane); R-0120 states what carries over. *Fires by:* the tracker task below, wired as a blocking dependency of the implementation task that re-points the fixture. That way the fixture can't land against a spec that names a symbol the task removed.
- `docs/specs/2026-06-30-signing-to-runnable.md:81`, R-0022-d ("the production storage pool SHALL be sourced from `PostgresStorage::start_embedded()`"), and `docs/intent/signing-to-runnable-frame.md:248` ("bootstrap on the embedded engine, enable bundled pgvector"). *Fires by:* the same tracker task (one amendment covering the two signing records together), blocking the implementation task that replaces the source of the pool.
- `docs/specs/2026-06-26-ci-flake-tier1-serialize.md:70-77` (the serialized group is defined as "binaries that start an embedded Postgres engine", enumerated by `grep EmbeddedEngine|postgresql_embedded|start_engine`) and `docs/specs/2026-07-15-ci-coverage-shard.md:75` ("the embedded-Postgres set is the heavy one"). *Fires by:* the tier-2 amendment task above, which redefines group membership for all three CI specs at once.
- `docs/src/adrs/README.md:57` (P-0010's row: "V0 embedded Postgres") and `docs/src/adrs/P-0001-storage-layout.md:161` ("V0 embedded engine"). *Fires by:* the approval gate on this amendment. Both are one-line cross-references corrected in the commit that lands this amendment (listed under Downstream), not in a separate task.
- `docs/intent/postmaster-ownership-marker.md` and `-frame.md`, `docs/intent/ci-flake-tier1-serialize*.md`, `docs/intent/ci-flake-tier2-shared-engine*.md`: the postmaster that the host owned no longer exists. These are historical intake documents. *Fires by:* the tier-2 amendment task adds a superseded banner to each in the same change.
- `docs/specs/2026-07-16-ingestion-pipeline.md` and its Frame: **not falsified** (Charon's finding C1: they don't refer to the engine, and R-0117-d keeps raw staging durable). Recorded as a **dependency to re-read** at that spec's next amendment. *Fires by:* the tracker task below, filed against the ingestion spec with no blocker, since nothing in it is wrong today.
- The Frame's Tier-C slot `{{P-PostgresExtDeploy}}`: the half asking which extensions at what version is answered (R-0117-b). The half asking how they reach the operator belongs to #4019. It is marked in the Frame. *Fires by:* #4019's approval gate.
- `README.md:13` ("bundled Postgres", #3376), `docs/src/specs/README.md`, and `DEFAULTS.md` entry G-0002: prose that was already wrong and is now wrong in a new way. *Fires by:* #3376 and the task to rewrite CLAUDE.md.

### Follow-ups — each with its firing mechanism, and the tracker tasks for Puck to file (Charon C2)

Puck is the orchestrating lead agent. Each follow-up below names what triggers it.

| Follow-up | Mechanism or label | Task to file (Puck) |
|---|---|---|
| Amendment to the tier-2 CI spec (wording of R-0026/R-0027/R-0032; group membership for tier-1 and coverage-shard; banners on the intake documents) | **Fires:** wired as a blocking dependency of the implementation task that re-points the fixture | **#4119** (filed), design lane |
| Signing-to-runnable R-0022-d and line 248 of its Frame | **Fires:** blocking dependency of the implementation task for the source of the pool | **#4120** (filed), design lane *(Amended 2026-10-29, #4120: the scope widened, at #4120 activity 9180, to R-0022-a (5b-i), (5c) and (accept-last), and to the copies of them in the spec, the Frame and the intake; the banner of `docs/specs/2026-06-30-signing-to-runnable.md` is current, and this row is a lagging copy of it)* |
| Re-read of the ingestion spec and Frame against R-0117-d and R-0121 | **Fires:** at that spec's next amendment; no blocker (not falsified). The task carries the reminder, so the cadence outlives this gate | **#4121** (filed), design lane, low priority |
| plan-SG-1 (structured records on stdout versus the stderr sink) | **Fires:** blocking dependency of the implementation task that emits `instance_check` records (it can't pick a sink without the ruling) | **#4122** (filed) |
| plan-SG-12 (binding the listener before loading configuration, R-0004-g against the R-0116-b precedent) | **PARKED**, on a cadence that outlives this gate: **every amendment to the V0 substrate spec** re-reads it, as does each revision of this amendment. The ordering is harmless today (the 5-pre precedent) | **#4123** (filed, PARKED), low priority |
| AE9 audit: state held by the host on the assumption that it is exclusive (the projection refresh queue is the INFERRED candidate) | **Lower priority since ruling 7790:** AE9 is superseded by the shared-service model (#4127), in which one host serves every session. The `concurrent_host_detected` tripwire still records any occurrence in the meantime. The audit isn't pulled forward | **#4124** (filed), implementation lane, lowered |
| Move the mode checks on mnemra's own files (admin token, signing material, LLM key) to stay-up behavior (ruling 7761: follow-up) | **Fires:** blocking dependency of the container-image work (the default for mounting Secrets in containers is the fact that would make an exit loop on crashes) | **#4125** (filed), design lane |
| Contract for the container image (in the spec's Out of Scope, parked) | **PARKED**, brought back mechanically: the task blocks #4019's packaging decision. Cadence: revisions of this amendment and the #4019 gate | **#4126** (filed; blocker of #4019) |
| The `backup` CLI verb has nothing to act on (R-0011-d) | **Fires:** `backup` exits with `not_supported` until it is defined | added to the scope of the #3591 batch (#3591 activity 7781) |
| Set the R-0116 plan to `status: superseded` (a file in the maintainer's private records) | one-time write at the gate | implementation-lane dispatcher, at this amendment's gate |
| Warden's seven ADRs on classes of control. **RULED 2026-10-19 (activity 7793): all seven are written.** Authored as `proposed` in this change, each pointing at the spec clauses that implement it: [P-0026](P-0026-db-connection-authentication-transport.md) DB connection authentication and transport; [P-0027](P-0027-db-authorization-role-separation.md) DB authorization and role separation (coordinated with #3591); [P-0028](P-0028-requirements-check-integrity.md) integrity of the requirements check; [P-0029](P-0029-db-credential-files.md) secrets management for the DB credential files; [P-0030](P-0030-delegated-policy-inventory-supply-chain.md) inventory of delegated policies and supply chain (floors 16.15 / 0.8.7 from AE6); [P-0031](P-0031-test-substrate-isolation.md) isolation of the test database. **P-0032** (probe and readiness surface) is reserved and written with the HTTPS transport amendment ("Probe surface (with transport)") | **Fires:** the six move to `accepted` at this amendment's final gate; P-0032 is authored by #4127 | #4127 (P-0032) |
| **The amendment for an HTTPS shared-service transport** (rulings 7787 to 7790): one long-running service, every session over MCP on streamable HTTP, HTTPS only, localhost included. It amends R-0010-a/-e, R-0118-k and the probe surface; it supersedes AE9 and takes over AE5 | **Fires:** the next amendment after this one lands (ruling 7790: gate this one first, don't fold them together); it lowers #4124's priority | **#4127** (filed), design lane |
| Gap in canon: verifying a delegated policy at runtime | filed as #4050 (in the puck-plugin repository) | exists |

### Threat model (design-time, P-SecurityLayered)

The retyped data flow diagram (DFD), the table of typed elements and the threat rows live in the overview (`docs/src/architecture/overview.md`, "Operator-instance retype (Amended 2026-10-19 r2)"). The overview holds the canonical list of trust boundaries (TB). `TB-postgres` is **retyped in place** as the operator's zone (Warden's blocker B1), and no second boundary is added. The row in the Frame's trust-boundary table is updated to match.

The change in summary:

- The crossing between `TB-mnemra-host` and `TB-postgres` becomes a crossing from a client into the operator's zone.
- It has two credentials (serving, owner) and two transports (a peer socket after a peer-uid check; `verify-full` TCP).
- The facts probe and `check-db` are two clients that hold credentials.
- `EE-operator` (an external entity in the diagram) sends `SIGHUP`, and the operator's setup SQL applies DDL into the zone.
- `EE-other-principals` sit inside the zone.

Spoofing of a **local** transport is mitigated (spec R-0117-f, R-0119-c/-d), not accepted (ruling 7771). **The first draft listed a "residual: the host's role can `NO FORCE` its own tables". With two roles that residual disappears**: the serving role owns nothing and can't alter a table it doesn't own, and `FORCE` now guards the owner's `init` sessions. The risks the maintainer signed off as accepted on 2026-10-19 (ruling 7771) are these register entries:

- `AR-0011`: the supply chain and persistent storage are the operator's
- `AR-0012`: the durability window of one check interval
- `AR-0013`: a hostile operator or other principals are outside the model

A Warden `threat-modeling` pass over the retyped DFD is required before the gate. The two blockers from the r1 review (B1, the retype, and B2, the register ids) are addressed in this revision.

### Decisions for the maintainer (AE1–AE10; the option space is kept open on the page; RULED items record the ruling and the rejected alternative)

- **AE1: The three-contract split and the own-file refusals. RULED.** *The split was RULED 2026-10-19 (activity 7787):* three contracts. The maintainer asked, "my assumption would be it is impossible for health to be good when ready is not. is this correct?" The spec answers this (R-0118-e/-f): no. `ready` implies `alive` and never the reverse. So `/health` returning `200` while `/ready` returns `503` is the designed not-ready state, and `/ready` returning `200` while `/health` returns `503` can't occur. *The part about mnemra's own files was RULED 2026-10-19 (activity 7761):* the mode checks on the admin token, signing material and LLM key keep exiting under this amendment, and staying up for them is #4125. The rejected alternative is kept on record: one endpoint with a status field (today's design). It is cheaper, and the restart loop returns the moment an orchestrator points its liveness probe at it.
- **AE2: All-hard at V0 and no soft class. RULED 2026-10-19 (7761, 7771):** every clause of R-0117 is hard. There is no `capability_unavailable` and no `degraded` machinery ("build it when needed"). pgvector is recorded as the first candidate to become a soft requirement once the degraded mode of P-0014 exists, with the trip-wire in the migrations suite (R-0118-i). The rejected alternatives are kept. Option (b) was to make R-0117-b soft now, gating embedding writes and dense retrieval. That would mean a capability registry before any capability uses pgvector, and serving partial retrieval. Option (c), from the first draft, was to define the soft contract with an empty set, which is machinery and tests for a member that doesn't exist.
- **AE3: Ordering relative to #3591. RULED 2026-10-19 (7761, re-confirmed 7771): the engine amendment lands before the #3591 batch.** This **supersedes ruling 7110** (2026-10-16, "Fold in, keep order"), which is kept as the rejected alternative with its reason: the same five records get amended twice. *The first draft left out some context, recorded here.* Ruling 5518 (2026-09-20) set the timing of the batch for changes from the canon review and fixed the sequence: #3591 triage, then the #3640 sweep, then one amendment. Ruling 7147 (AMB-2, published docs stop depending on private records) was queued into that batch. Ruling 7261 item 1 put the startup checks of delegated policies **in the batch**. Ruling 7110 folded the engine amendment in and **accepted the holds on persistence (#3565) and zip (#4017) as its cost**, so those holds are **not** new evidence for reversing it. The new evidence that reversed 7110 is what arrived after 2026-10-16: the un-yank of zip, and the critical advisory GHSA-m665 (unreachable, and invisible to the advisory gate until RustSec imports it). Ruling 7771, verbatim: "the new evidence is the zip unyank + critical GHSA-m665 / RustSec trip". A second reason stands on its own. The RLS requirements in #3591 cite the role model that this amendment verifies (R-0117-c/-e, two roles per ruling 7289), so landing this first gives the batch a verified precondition instead of an assumed one. A process note, recorded: the first draft was dispatched as a separate amendment against the order set by 7110, on an unverified line in a session handoff note. The author raised the conflict as what was then "E3", and the maintainer ruled.
- **AE4: Retry constants, `SIGHUP`, and the alert threshold (DE4, R-0118-j). RULED 2026-10-19 (activity 7787): fixed defaults as drafted.** The code constants are backoff from 1 s to 30 s (300 s cap on `auth_failed`), a drift re-check every 30 s, hysteresis of two successes on reachability, `SIGHUP`, and an alert when `host_ready == 0` for 5 minutes. The rejected alternatives are kept: (b) intervals and threshold that the operator can configure, which is a configuration surface with no evidence for it yet; (c) a `POST` recheck route, rejected on R-0004-g.
- **AE5: HTTP probes versus loopback-only. DEFERRED 2026-10-19 (activity 7790) to the HTTPS shared-service transport amendment, #4127, which decides the listener.** The options carry over to it unchanged: (a) loopback only, with probes that execute a command (as drafted here, and what this amendment ships); (b) a setting for the bind address, with responses off loopback carrying only a status code, per R-0004-g's own clause. Under the shared-service model the question of the listener belongs to the transport, not to this amendment. *(Amended 2026-10-29, #4412, maintainer ruling 2026-10-29, #4412 activity 9343 item (4), "Socket is V0; #4127 widens": ruling 9279 decides the V0 listener, an owner-only unix socket (spec R-0004-g as amended). #4127 decides only a widening of who may reach it, which the HS-6 test catches. This composes with 7790's deferral above.)*
- **AE6: The version floors. RULED 2026-10-19 (activity 7793): set from security history, filled from Sage's measurement the same day.** PostgreSQL is **16.15** (55 CVEs affect 16.x, all are fixed by 16.15, and 25 are fixed only there; representative ones rated 8.8 and the RLS-related CVE-2026-14666 are cited in R-0117-a). pgvector is **0.8.7** (CVE-2026-103484 / GHSA-pw7q-9788-x566, an out-of-bounds write in IVFFlat leading to code execution, with every earlier release affected; R-0117-b). The floors move: the weekly workflow of R-0120-c fails when a newer 16.x minor or pgvector release exists, or when the CI image falls below a floor. A mechanism was chosen over a dated cadence because, although the release schedule is published quarterly, a cadence still depends on someone recalling it. The rejected alternative is kept: pinning to the versions that the CI image happens to carry at the gate. A floor set by what happens to be installed is a measurement, not a target (P-ReliabilityTarget).
- **AE7: The role model. RULED 2026-10-19 (7771, confirming 7289): two roles.** The owner owns the schema and is used only by `mnemra init` under its own credential. The serving role has DML only, owns nothing, is a member of nothing and has none of the five role attributes. Both come from `--setup-sql`, with passwords set through `\password`. The rejected alternatives are kept: one login role that owns and serves (the first draft), which puts standing authority over the schema in the serving process and leaves RLS bypass held back by `FORCE` alone; granting the serving role `CREATEROLE` so the host creates roles, which is authority beyond its job; and having the operator create every role by hand with no printed SQL, which gives the same result as the ruling with more room for operator error.
- **AE8: The host's start never applies migrations (R-0117-h). RULED 2026-10-19 (activity 7787): only via `mnemra init`**, with the owner credential, an advisory lock and `--dry-run`. Pending migrations are a reason for not being ready. The way back is restoring from backup, and rolling upgrades aren't supported. The rejected alternative is kept: applying forward-only migrations automatically at start (reasons are on R-0117-h).
- **AE9: Two hosts on one database. SUPERSEDED 2026-10-19 (activities 7787, 7788, 7789, 7790).** The maintainer, verbatim: "change the model so its acts like remote even when local. I have multiple sessions running always and wasn't aware of this restriction". The maintainer then ruled for a **shared-service model**: one long-running mnemra service that every agent session reaches over MCP on streamable HTTP, with HTTPS/TLS only, localhost included ("i asked because i want it simple single path so always https over TLS"), and one code path for local and remote. One host serves every session, so the two-hosts question as framed dissolves. That model is the **next amendment, #4127**. It amends R-0010-a/-e (stdio only; streamable HTTP not at V0), R-0118-k (the daemon and supervision model becomes V0 scope) and the probe surface (P-0032). It also needs authentication per session, a threat model for a network listener, and supervision. The maintainer chose to gate this amendment first and not fold the transport in (7790). Carried here unchanged, as the interim until #4127: two hosts on one database is unsupported and detected (`concurrent_host_detected`, spec Out of Scope), and R-0010-a/-e stay as written. The options as they were framed are kept for the record: (a) allow it after an audit of state held by the host (INFERRED candidate: the projection refresh queue); (b) a session advisory lock. Both are moot with one shared host. The audit in #4124 is **not pulled forward** and has lower priority under the ruling. One point is open, and the lead labelled it UNVERIFIED at 7789: whether the agent's HTTP MCP client can trust a custom or local certificate authority. #4127 confirms this first.
- **AE10: The landing claim. RULED 2026-10-19 (activity 7793): cancel #3562** (bundle Postgres). The "Postgres built in" claim on mnemra.dev is **#3375's** to fix, with the wording "one binary; bring your Postgres". The rejected alternative is kept: leaving #3562 open for a future bundled package under #4019. #4019 can re-open it with a packaging answer if it ever does bundle.

**ADR lifecycle: RULED 2026-10-19 (activity 7793):** an accepted ADR changes by a dated amendment section added in place, as this one does. The README carries the rule and the rejected alternative of allowing only supersession.

### Downstream changes for the implementation lane (listed, not implemented)

These are the table under DE9, plus the following:

- Implement R-0117 to R-0121 against the amended spec once it passes its gate.
- Write the `deployment.md` operator document, with the docs test from R-0117-j and every section that the spec's Constraints list.
- Run `/docs-translate`, then `just docs-llms`, then `just docs-check`, and regenerate `docs/_published/` for this amendment's edits under `docs/src/` (not run here, since it is a build step).
- Make the one-line cross-reference corrections in `docs/src/adrs/README.md:57` and `docs/src/adrs/P-0001-storage-layout.md:161` in the landing commit.
- Change the status of the R-0116 plan in the maintainer's private records.
- Carry out the tracker dispositions in DE9 and the tasks in Follow-ups.
- Run the Warden `threat-modeling` pass over the retyped DFD in the overview before the gate.
- Complete the design-lane amendments listed in Follow-ups.

## Amendment 2026-10-22 — test-substrate corrections to DE6 and DE9 (#4119)

**Status: APPROVED at the spec-exit of the #4119 amendment to the CI specs and V0 spec R-0120 (with R-0119-a's repeated-key refusal, amended 2026-10-25), 2026-10-25.** (Spec-exit is the human approval gate that closes a spec.) The approval is the maintainer's conditional one (#4119 activities 8420, 8438 and 8452), and its condition is recorded as met at #4119 activity 8494. The amendment takes effect at that spec-exit, as ruled on 2026-10-20 (#4119 activity 7849 item 3). It is dated 2026-10-22 because it records the maintainer ruling of 2026-10-22 (#4119 activity 7867). The matching corrections on the spec side carry *(Amended 2026-10-20, #4119)* markers. It follows the [ADR README](README.md)'s rule of dated amendments in place. Nothing above is rewritten; each superseded phrase is quoted here with what replaces it. The requirement text is spec R-0120 in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md` as amended 2026-10-20, and its R-0119-a as amended 2026-10-25. [P-0031](P-0031-test-substrate-isolation.md) carries the matching amendment.

**What it supersedes, and what replaces it:**

| Superseded text | Replaced by | Anchor |
|---|---|---|
| DE6: "from exactly two required environment variables" and "the superuser URL confined to one gated binary" | One required variable for every Postgres test binary, `MNEMRA_TEST_DATABASE_URL` (the harness role, with its throwaway password in the URL userinfo, over verified TLS to an instance used only for tests; ruling 7867 item 3). The superuser credential takes the shape of R-0119: `MNEMRA_TEST_SUPERUSER_URL` with no password, plus `MNEMRA_TEST_SUPERUSER_PASSWORD_FILE` (`0600`). Only the one gated test cell requires it, and it is placed only in the environment of the built gated test executable, never in the environment of the workflow, the job or `just ci`. The shared fixture fails closed with `superuser_url_leaked` in any process whose test-target name, fixed at compile time, isn't `instance_check_privileged`. Every test that spawns the production binary starts it from `env_clear()` (R-0120-a(1) as amended) | P-LeastAuthority; Consistency (the credential shape of R-0119-a/-b); P-CheckCoversTheClaim (identity is keyed on an attribute that a leak can't set); ruling 7867 item 1 |
| DE6: (silent on the harness role's own authority) | Revised 2026-10-22: the fixture checks the harness against an **allowlist with the same query shape as R-0117-c**. The requirements are PostgreSQL 16 or later, `session_user = current_user`, none of `SUPERUSER`/`BYPASSRLS`/`REPLICATION`, and `pg_has_role(session_user, …, 'MEMBER')` admitting only roles that follow the run naming grammar and lack those attributes. The check runs on a connection to `postgres` and fails closed with `harness_overprivileged` (R-0120-a(6) as amended). Superseded draft wording (round 3): "reads `rolsuper`, `rolbypassrls` and `rolreplication` for the harness role and for every role it can `SET ROLE` to, checks membership in the three server-file predefined roles". That was a denylist keyed on `current_user` and the `SET` privilege | P-LeastAuthority; P-SecurityLayered (fail closed, enumerate the permitted); Consistency (the shape of R-0117-c); ruling 8037 |
| DE6: "an orphan sweep scoped to the run's own prefix" | Names are parsed right to left into fixed fields and compared for equality, never with a prefix test and never with `LIKE`. Drops remove exactly the set the process created, re-checked by `datdba` (the database owner). Teardown failures are loud. The sweep of the run's own prefix no longer runs inside a run that the sweeping process doesn't own. The process that generated the run id owns the run's roles and directory. The `EXIT` trap of the `ci` recipe names leftovers, tears the run down and prints `GATE leaked-objects` on every exit path (R-0120-a(3)/(5) and R-0120-b as amended; superseded draft wording: "`GATE leaked-objects` ends the chain") | P-CheckCoversTheClaim; P-GuaranteeByMechanism; P-TrustworthySignal |
| DE6: "a refusal to run against a server holding a production store" (the marker scan from #4018 with a cache per run, R-0120-a) | A **name allowlist**: any database other than `template0`, `template1`, `postgres` or one named `mnemra_test_*` makes the fixture refuse the server. `postgres` is checked for the migrations table. There is no cache (R-0120-a(8) as amended) | ruling 8067 item 2; P-SecurityLayered (enumerate the permitted); Simplicity |
| DE6: (silent on how a test URL is parsed) | Every test URL goes through the parser of R-0119-a in one of four modes (`host`, `superuser`, `harness`, `sentinel`). A repeated query key is refused in every mode, the host's included (spec R-0119-a as amended 2026-10-25, maintainer ruling 2026-10-25, #4119 activity 8289). `PG*` variables are refused in test processes. Passwords scoped to a run are set as SCRAM verifiers. The harness grants itself `SET` on both run roles, and the template carries `IS_TEMPLATE true` (R-0120-a(2), (7), (9) as amended) | ruling 8037; P-SecurityLayered; Simplicity; Security |
| DE6: "a fresh-machine CI job that runs the documented operator path end to end" (R-0120-g: "as a step of the gates job or as a job the gates job depends on") | It is its own job, with its own runner and container. The gates job `needs:` it and checks that it succeeded before running its first gate (R-0120-g as amended) | threat model finding F-4; CI5 of the control-integrity rules |
| DE9 row "`verify-cold-start` gate …": "add the two-variable preflight (R-0120-c)" | A preflight that requires `MNEMRA_TEST_DATABASE_URL` and refuses either superuser variable and any `PG*` variable (R-0120-c(1) and R-0120-a(7) as amended) | P-TrustworthySignal; P-LeastAuthority |
| DE6: "a digest-pinned CI service container" and DE9 row "`~/.theseus` caches …": "`ci.yml` gains a `services:` Postgres+pgvector container pinned by digest with `pg_isready`" | A container started from the same image pinned by digest, but **by job steps** instead of `services:`, so that it can present a certificate generated for each run. The certificate's SAN (subject alternative name) contains the URL host (`127.0.0.1`), the server key is owned by the server's uid with mode `0600`, the port is published on `127.0.0.1` only, generated passwords are masked with `add-mask`, `docker logs` is shown on failure, there is no superuser URL in the environment of the workflow or the job, and tests connect over TLS exactly as production does (R-0120-c(1) and R-0120-d as amended) | ruling 7849 item 2; ruling 7867 items 1 and 3; R-0119-d; P-SecurityLayered |
| DE9 row "`scripts/ci-reap.sh` …": "Retire or narrow the reap" | **Retire.** No test spawns a postmaster any more, so the reap could only kill a server it didn't spawn. The `EXIT` trap of the `ci` recipe runs the teardown at the end of a run instead (R-0120-e as amended; R-0024 of the tier-1 spec as amended for `scripts/flake-runner.sh`) | P-LeastAuthority: authority to kill that has nothing to act on is removed, not narrowed |
| DE9 row "`tests/common/shared_engine.rs` …": "Re-point the fixture at the two test URLs with three roles" and "replace the guard's symbol list" | Point the fixture at the harness URL with three roles; the superuser credential of the gated cell is as above. The guard's symbol list, exception set and scan scope are those of R-0120-f as amended and of R-0032 in the tier-2 spec as amended. The sentinel exception admits a `connect_lazy` site only when its literal is a whole match for loopback port 1, with no query, fragment or second host. The exceptions for `schema_init` and `coordination_schema` retire (absorbing #2069) under the three conditions of ruling 7867 item 2: this lands with or after `init()` takes a connection; the fixture offers a database with no schema; and `init` is shown to issue no DDL at cluster level | R-0120-f as amended; ruling 7867 item 2; P-GuaranteeByMechanism |

*Rejected, kept with reasons:*

- The superuser password in a single environment variable. The host spawned by the gated scenario needs a password file under R-0119-d anyway, and R-0119-a already rejects a password held in the environment.
- A leak check that fires on any holder. The gated binary itself consumes the fixture.
- A `services:` container. No step can generate a certificate that it will present.
- Handing off "retire or narrow". No mechanism would fire it (rule DF1 of P-Defer).

## Amendment 2026-10-29 — #4122 moves from the `instance_check` emission work to plan task T23, and the listener has three routes (#4412)

**Status: DRAFT, awaiting the maintainer's approval at the exit of the #4412 amendment to the V0 substrate spec.** It records maintainer rulings of 2026-10-29 on three points:

- #4412 activity 9178 (spec gap SG-5, "Make it non-blocking")
- activity 9256 (SG-5, what fires #4122 now, "Block T23 on it")
- activity 9187 (SG-4, "/metrics on the health port")

It follows the [ADR README](README.md)'s rule of dated amendments in place. Nothing above is rewritten; each superseded phrase is quoted here with what replaces it. The requirement text is spec R-0004-g, R-0118-a and R-0118-j in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`, as amended 2026-10-29.

| Superseded text | Replaced by | Anchor |
|---|---|---|
| Follow-ups row "plan-SG-1 (structured records on stdout versus the stderr sink)": "**Fires:** blocking dependency of the `instance_check` emission implementation task (it cannot pick a sink without the ruling)" | **Fires:** blocking dependency of task T23 in the #4161 plan (restart acceptance and the operator deployment document), recorded on #4122 as activity 9259. #4122 no longer blocks the work that emits `instance_check` records (plan tasks T11 and T17): their acceptance criteria don't depend on the sink, and the record is emitted on the host's sink for structured logs, which is stderr today (spec R-0118-a), at `DEBUG` (R-0118-a as amended 2026-10-29). #4122 stays open as its own question | rulings 9178 and 9256; rule DF1 of P-Defer (a deferral names what mechanically fires it) |
| DE9 row "`/health` single-route detail body …": "Two routes per R-0118-e/-f with the status-code property test" | Three routes: `GET /health` and `GET /ready` per R-0118-e/-f with the status-code property test, and `GET /metrics`, a hand-written rendering in Prometheus text format of the R-0118-j metrics, taken from the state that `/ready` reads, adding no crate (spec R-0004-g and R-0118-j as amended 2026-10-29) | ruling 9187 |

**The T23 wiring, as measured on 2026-10-29.** The blocking relation is recorded on #4122 (activity 9259). The T23 entry in the #4161 plan didn't yet name #4122 among the work it is held on. Updating the plan is the implementation lane's step, as activity 9259 states. Until then, the relation is carried by the tracker row and not by the plan.

*Rejected, kept with reasons:* keeping #4122 as a blocker of the emission work, because it would hold T11 and T17 on a question their criteria don't depend on. Also rejected: marking #4122 PARKED with a re-read at every V0 amendment. That is the option ruling 9256 did not choose, because it is a human cadence where a blocking dependency is available (rule DF1 of P-Defer). These reasons are this amendment's own; ruling 9256 quotes none.

## Amendment 2026-12-29 — the migrations ledger, the owner role's name, the setup lock and the first check (#5168, #4376)

**Status: records the #5168 amendment of 2026-12-28 to the V0 substrate spec (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), made with #4376.** The maintainer accepted the three risks listed in that amendment on 2026-12-29 (#5168 activity 16597). Its other items were decided at author level, on the anchors that the spec's clauses name. This is an amendment in place, per the [ADR README](README.md). Nothing above is rewritten, and each superseded phrase is quoted here with what replaces it. The spec is the requirement text. [P-0027](P-0027-db-authorization-role-separation.md) and [P-0031](P-0031-test-substrate-isolation.md) carry the matching amendments. DE1 to DE9 and the rulings under them stand.

| Superseded text | Replaced by | Anchor |
|---|---|---|
| DE2: "a **serving role** with DML grants only"; AE7: "serving (DML only, …)" | DML grants with one named exception: on the migrations ledger, `mnemra.schema_migrations`, the serving role holds `SELECT` alone. `mnemra init` takes the other rights away, and the instance check refuses to serve while the role can write to that table (spec R-0117-c (4), R-0118-d) | P-LeastAuthority; P-GuaranteeByMechanism (the host reads the ledger as evidence, so the reader must not be able to write it) |
| DE2: (silent on how the serving host learns the owner role's name) | A required setting that isn't a secret, `MNEMRA_DATABASE_SCHEMA_OWNER`, names it. It has no default. When it is unset, the host doesn't serve (spec R-0117-c (5)) | P-LeastAuthority (the serving host still never holds the owner's address) |
| DE4: "300 s cap while the only failure is `auth_failed`" | The cap applies while the reachability clause fails with `auth_failed`. No session opens in that state, so every other clause goes unread, and unread isn't a second failure (spec R-0118-c) | Reliability |
| DE4: "two-consecutive-successes hysteresis on reachability" | The hysteresis stands and gains a name and a timing. A first success alone reports `awaiting_second_success`, and the next check runs 1 s after the first completes, whatever the backoff had reached (spec R-0117-i (1)). Backoff is still measured from the completion of a check | Observability (a host that isn't ready always says why); Reliability |
| AE8: "owner credential, advisory lock, `--dry-run`" | The advisory lock belongs to the session. `mnemra init` takes it before it changes anything, runs every transaction on that one connection, and holds the lock until that connection closes. A lock that ends with a transaction would end at the first of several commits (spec R-0117-h) | Reliability; Simplicity (one lock, one connection) |
| Amendment 2026-10-22, DE6 row: "Names are parsed right to left into fixed fields" | The run fields are read left to right from the fixed prefix `mnemra_test_`, because they hold no underscore. Only the last field, `<n>`, is taken from the right, because the name of a binary may hold underscores. This corrects the wording; the set of accepted names doesn't change (spec R-0120-a) | Honesty |
| Amendment 2026-10-22, DE6 row on the harness role: "`session_user = current_user`" | Both must also equal the user in the harness URL, and the harness connection sets `search_path` to `pg_catalog` before its first read (spec R-0120-a, R-0117-c (1)) | Consistency |
| Amendment 2026-10-22, DE9 row on the guard's exceptions: "the sentinel exception admits a `connect_lazy` site only when …" | That rule stands, and an entry now covers only the call chain itself, not a constructor inside one of its arguments. One exception is added: the function `connect` in `libs/mnemra-host/tests/driver_tls.rs`, for one connect call. The entry bounds the number of calls and not their target; review holds the target. The maintainer accepted that risk (spec R-0120-f) | P-GuaranteeByMechanism; P-LeastAuthority (one named function, one call) |

*Rejected, kept with reasons:*

- Checking only that the schema's owner isn't the serving role, with no setting. A schema owned by a third role would pass.
- A default name for the owner. A wrong default makes the check fail, or pass, for a reason the operator never chose.
- Taking away the ledger rights only at setup. A later grant would go unseen.
