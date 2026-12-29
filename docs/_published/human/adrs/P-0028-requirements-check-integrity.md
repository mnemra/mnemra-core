---
title: "P-0028: Requirements-check integrity"
summary: "The instance check is itself a control, so it fails closed: one implementation over injected facts, a fresh dedicated connection per run, a per-check deadline, a supervised task, unverifiable treated as unmet, not_applicable permitted on two named clauses only (Amendment 2026-12-29, #5168: on one), readiness withdrawn when the last completed check is stale under a schedule-derived bound, SIGHUP coalesced, the MCP surface given only a coarse code while unauthenticated, and a seeded failing case per clause. Control-class ADR 3 of the operator-Postgres amendment."
primary-audience: agent
---

---
status: "accepted"
date: "2026-10-19"
decision-makers: ["the maintainer"]
consulted: ["Warden (security review)", "Bolt (operations review)", "Charon (canon review)"]
informed: []
supersedes: null
superseded_by: null
---

# P-0028: Requirements-check integrity

## Status

This [ADR](../glossary.md#adr) (Architecture Decision Record) is `accepted`. It was authored as `proposed` on 2026-10-19 at the #4018 gate (ruling 7793, ADR 3). The maintainer accepted it on 2026-10-19 (#4018 activity 7800), together with the operator-run Postgres amendment, at commit `08f4b8e`.

## Context and Problem Statement

Under the operator-Postgres amendment, every delegated policy is a requirement that the host verifies before it serves (maintainer ruling 7261). That verification, the instance check, is therefore the control standing between a misconfigured instance and a served request. And a control is software. It can be wedged or stale. It can put too much trust in a value it couldn't read, or leak what it learned to a caller who hasn't authenticated.

The reviews found each of these problems in the first draft:

- A persistent check session would miss a role-level `ALTER ROLE … SET`.
- A 70-second staleness bound masked the 300-second `auth_failed` backoff.
- `not_applicable` passed for any clause.
- An unauthenticated stdio caller received the full list of reasons.
- A dead checker left a stale `met` result in place.

## Decision Drivers

- **A control fails closed**, meaning it denies when something goes wrong. That covers an error, a timeout, a dead task and a value it couldn't read (`P-SecurityLayered`, the principle that security defaults compose in layers).
- **The signal means what it reports.** A stale `met` is withdrawn, and an inconclusive result is never a pass (V-Observability, the observability value; `P-TrustworthySignal`, the principle that a verification signal must mean what it says).
- **The check is keyed on what the claim is about.** Durability is checked on a session shaped like a writer's, and readiness is judged from the consumer's side (`P-CheckCoversTheClaim`, which forbids conclusions wider than what was checked; `P-ReliabilityTarget`, a running surface is measured against a stated target).
- **Testable by design.** The check is a pure decision over injected facts, so every clause has one passing and one failing unit case (`P-TestableByDesign`, design components so tests can supply their dependencies).
- **No configuration detail goes to an unauthenticated caller** (V-Security, the security value).

## Considered Options

1. **One bounded, supervised check over injected facts, with a fresh connection per run, a staleness limit derived from the schedule, and a coarse error over MCP (Model Context Protocol). This is the chosen option.**
2. **A persistent check session reused across runs, with a fixed staleness bound and full reasons on every surface.**
3. **No scheduled re-check. Verify at boot only and rely on per-call errors to surface drift.**

## Decision Outcome

Option **1** is chosen.

The clauses of requirement [R-0117](../glossary.md#r-codes), the requirements on the database instance, form a single decision over an `InstanceFacts` record. A probe fills that record on a dedicated connection opened for that run and closed at its end, with the serving pool's exact options.

Each result is `met`, `unmet`, `unverifiable` or `not_applicable`. On a hard clause, `unverifiable` counts as `unmet`. As for the last value, `not_applicable` is permitted only on R-0117-e (empty RLS manifest) and the report-role presence check. It is `unmet` anywhere else. RLS here is row-level security, and its manifest is the list that R-0117-e checks against the database.

Every run is bounded by a 10-second deadline, which sits over a 5-second connect timeout. The task is supervised, and a restart records a synthetic `unverifiable` for every clause. For the host to be ready, the most recent completed check must be fresh, meaning younger than 2 × the current scheduled interval + 10 s. The bound therefore tracks the backoff and never masks `auth_failed`. A `SIGHUP` that arrives during a run is coalesced into one re-run.

The RLS manifest check requires the number of items found to equal the manifest length. It also reconciles the database catalog with opt-out polarity: everything is checked unless it's explicitly excluded.

While the host isn't ready, the MCP surface answers with `host_not_ready { kind, next_retry_s }` and nothing else. The reasons are available from `GET /ready` and `mnemra check-db`.

Every clause ships with one seeded failing case. The `/ready` status code is covered by a property test over all clause statuses, seeded with the defect from the embedded-database era in which a down state returned 200.

*(Anchors: maintainer rulings 7261 (verify, fail closed) and 7749/7761 (stay up, refuse to serve); `P-SecurityLayered`; V-Observability, under which an inconclusive result is reported as such and a silent stop is detected; `P-TrustworthySignal`; `P-CheckCoversTheClaim`; `P-ReliabilityTarget`; `P-TestableByDesign`.)*

**Implemented by** the following spec requirements in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`. R-0118-a covers the single check, its deadline, supervision, the fresh connection and coalescing. R-0118-f covers the staleness bound, the enumeration of `not_applicable` cases, the property test and `known_gaps`. R-0118-h covers the coarse MCP error and its reconciliation with R-0010-c. The writer-shaped session is R-0117-d, reconciliation is R-0117-e, and hysteresis (the rule on consecutive successes) is R-0117-i. Backoff is R-0118-c, and R-0118-m covers the out-of-cycle check that runs on an error.

### Consequences

**Good:** The check can't pass because something is absent or stale. It also can't pass on a value it couldn't read, or on a session that predates a drift in configuration. An operator reads one endpoint to find out why the host isn't ready, and an unauthenticated caller learns nothing.

**Bad / Trade-offs:** Each run uses one short-lived connection (a connect every 30 s while serving), and that is counted in the connection budget. Requiring two consecutive successes before ready adds one interval at first start. There are also two transport mechanisms left to implementation time. Until they land, they appear as `known_gaps` on a clause that is otherwise `met`.

## Pros and Cons of the Options

### Option 1 (chosen)

- Pro: every failure class the reviews found has a seeded test and a path that fails closed.
- Con: there are more moving parts than in a boot-only check (a scheduler, a supervisor and a staleness clock).

### Option 2 — persistent session, fixed bound, full reasons everywhere

- Pro: fewer connects and a simpler bound.
- Con: a reused session keeps the defaults it was opened with, so it misses `ALTER ROLE … SET`. This is the writer-session drift problem (finding H1 from round 1 of Bolt's operations review), moved onto the check. A fixed bound also masks longer backoffs. And full reasons on stdio would disclose configuration to a caller that the host can't authenticate while the database is down.

### Option 3 — boot-only verification

- Pro: it's the simplest.
- Con: drift that happens after boot goes on being served until a call happens to fail. The ruling that the host stays up needs a scheduled retry anyway. So the schedule already exists, and the re-check costs nothing extra.

## Amendment 2026-12-29 — one clause may be not applicable, and the second check follows the first (#5168)

**Status: records the #5168 amendment of 2026-12-28 to the V0 substrate spec (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), made with #4376.** On 2026-12-29 the maintainer accepted the three risks listed in that amendment (#5168 activity 16597). Its other items were decided at author level, on the anchors named in the spec's clauses. This amendment is made in place, as the [ADR README](README.md) describes. Nothing above is rewritten. Instead, each superseded phrase is quoted here next to its replacement. The spec is the requirement text, and the chosen option stands.

| Superseded text | Replaced by | Anchor |
|---|---|---|
| Decision Outcome: "`not_applicable` is permitted only on R-0117-e (empty RLS manifest) and the report-role presence check" | It is permitted on R-0117-e alone, and there only while the manifest is empty and no table carries the tenant column. The report-role check has no clause identifier, so it isn't reported until the reporting engine exists. The change that builds that engine gives it one (spec R-0118-f, R-0117-e, R-0013-e) | P-TrustworthySignal; V-Observability (an operator can't look up a row with no name) |
| Consequences: "two consecutive successes before ready adds one interval at first start" | It adds 1 s and one more check. A first success alone reports `awaiting_second_success`, and the next check runs 1 s after it, whatever the backoff had reached (spec R-0117-i (1)) | V-Observability (a host that isn't ready always says why) |
| Decision Outcome: "a dedicated connection opened for that run and closed at its end, with the serving pool's exact options" | The connection is still opened with those options. Before its first read, the check sets `search_path` to `pg_catalog` on it, and the first thing it judges is whether `session_user` and `current_user` are the user it connected as. As a result, neither a schema on the login's own path nor a switched role can answer for the facts (spec R-0117-c (1)) | P-CheckCoversTheClaim |

## More Information

- See [P-0010](P-0010-storage-substrate-engine.md) §Amendment 2026-10-19 (DE3, DE4; AE1 and AE4 ruled 2026-10-19, activities 7787). The probe surface itself (`/health`, `/ready`, exec probes and the listener) is the subject of ADR 7, P-0032, written with #4127.
- The threat rows are in the retype subsection of the architecture overview. They are `P-instance-check` (D, I) and `P-readiness-handler` (I).
