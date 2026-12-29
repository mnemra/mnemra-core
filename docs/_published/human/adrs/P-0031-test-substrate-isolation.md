---
title: "P-0031: Test-substrate isolation"
summary: "Tests get their Postgres from an operator- or CI-provided server through the existing fixture entry point and never start one: two required URLs (fail, never skip) (Amendment 2026-10-22, #4119: one required harness URL, parsed by the host's own parser, with PG* variables refused; the superuser credential a password-less URL plus a 0600 file from a named location, in the gated cell's environment only, the cell required locally and reachable from every chain `just ci` runs, locally or in CI; the harness role checked against an allowlist; a name-allowlist store guard with no cache; one run owner tearing down on every exit path; SCRAM verifiers for run-scoped passwords; a CI container started by job steps with per-run TLS; the fresh-machine job as its own job), three roles per run (harness, run-scoped owner, run-scoped serving), per-test databases from a template under a gate-level run id that fits the 63-byte identifier limit, the superuser URL confined to one gated binary, a fail-closed refusal of any server holding a production store, an orphan sweep keyed on dead pids and a 24-hour age bound, a digest-pinned CI service with a scheduled bump trigger, a fail-not-skip proof step, and a fresh-machine job inside the required check. Control-class ADR 6 of the operator-Postgres amendment."
primary-audience: agent
---

---
status: "accepted"
date: "2026-10-19"
decision-makers: ["the maintainer"]
consulted: ["Warden (security review)", "Bolt (operations review, rounds 1–4)", "Charon (canon review)"]
informed: ["the CI tier-2 spec amendment, #4119"]
supersedes: null
superseded_by: null
---

# P-0031: Test-substrate isolation

## Status

`accepted`. The record was authored as `proposed` on 2026-10-19 at the #4018 gate (ruling 7793, [ADR](../glossary.md#adr) 6; an ADR is an Architecture Decision Record). The maintainer accepted it on 2026-10-19 (#4018 activity 7800), together with the operator-run Postgres amendment, at commit `08f4b8e`.

The CI tier-2 [spec](../glossary.md#spec) (the testable contract that verification checks against), `docs/specs/2026-07-02-ci-flake-tier2-shared-engine.md`, still names the embedded engine. Its amendment is #4119, and this ADR states what transfers.

## Context and Problem Statement

There's no embedded engine. So every Postgres-backed test needs a server it didn't start.

The repository has already been burned twice here, once by a skip-with-no-assertion trap and once by a cross-lane reap of another session's postmaster (`CLAUDE.md`). The test substrate therefore has to fail loudly when it's absent, and it must never touch another run's objects.

Several constraints shape the design:

- Two lanes share one machine and may share one server.
- CI runs a service container.
- The host-under-test must satisfy requirement [R-0117-c](../glossary.md#r-codes) (R-codes are stable identifiers for numbered requirements). The harness role can't satisfy it, because that role needs `CREATEDB` and `CREATEROLE`.
- A superuser connection is needed for a handful of negative tests and nowhere else.
- PostgreSQL truncates identifiers at 63 bytes silently.
- The production-store guard must not fail open on a database the harness can't connect to.

## Decision Drivers

Each driver is followed by the principles or requirements it rests on.

- **No skip, no environment-dependent red** (`P-TrustworthySignal`; R-0018-b, which calls for a real Postgres, never a mock).
- **The server is an injected input** (`P-TestableByDesign`).
- **Least authority.** The superuser is confined to one binary, and the host-under-test never runs as the harness role (`P-LeastAuthority`).
- **Fail closed on the production-store guard** (`P-SecurityLayered`).
- **One mechanism for local, CI and smoke** (V-Consistency). The supply chain of the CI image is pinned by digest, with a bump trigger that fires (`P-SecurityLayered`; Dependabot is disabled here).

## Considered Options

1. **Operator/CI-provided server, two required URLs, three roles per run, template databases, gate-level run id, dead-pid and age sweeps, confined superuser, fail-closed guard, digest-pinned service with a bump trigger (chosen).**
2. **A fixture-started disposable cluster from the operator's `initdb`/`pg_ctl`.**
3. **Skip Postgres tests when no server is configured.**
4. **One role for harness and host-under-test.**

## Decision Outcome

Chosen option: **1.**

**Connection URLs.** The fixture reads two variables. `MNEMRA_TEST_DATABASE_URL` is for the harness role, which is `LOGIN CREATEDB CREATEROLE` and not a superuser. The other is `MNEMRA_TEST_SUPERUSER_URL` (read by one gated binary only, enforced by a source check); either absent or unreachable fails the first acquiring test by name.

**Roles and databases.** Per run, the fixture creates a run-scoped owner role and a run-scoped serving role, so the smoke host satisfies R-0117-c. Per test, it creates a database cloned from `mnemra_test_template`, where the setup has pre-installed pgvector.

**Run id.** `<run>` identifies the gate invocation. `just ci` exports `MNEMRA_TEST_RUN_ID` once, and a standalone binary generates its own otherwise. The form is `<hosthash>_<pid>_<epoch>`, with the hash over hostname, boot id and container id, every name built to fit 63 bytes and parsed from the right.

**Production-store guard.** Before provisioning, the fixture refuses a server holding any non-test database that carries the migrations table or that it cannot connect to, caching the scan per run.

**Sweep.** The sweep removes the run's own objects, same-hash objects whose pid is dead or whose epoch mismatches, and any `mnemra_test_*` object older than 24 h. It never touches another hash's live run. This has a stated limit around pid namespaces.

**CI.** CI provides a digest-pinned pgvector/PostgreSQL 16 service with a `pg_isready` wait. It also has the following:

- a scheduled workflow that fails when the tag's digest moves
- an env-unset step proving that tests fail rather than skip
- a `just ci` preflight naming the variables
- a fresh-machine job inside the required "CI gates" check that runs the documented operator path end to end

**Transport mechanisms.** Expected failures for the two implementation-time transport mechanisms are named entries. Each entry has a signature, a count pin, an admission rule and an exit detector tied to the sqlx version.

*(Anchors, meaning what the decision rests on: R-0018-b; `P-TrustworthySignal`; `P-TestableByDesign`; `P-LeastAuthority`; `P-SecurityLayered`; `P-CheckCoversTheClaim`, because "a fresh machine reaches serving" is claimed only by a job that does it; V-Consistency; maintainer ruling 7091, which rules out a host-driven lifecycle.)*

**Implemented by** spec R-0120-a through R-0120-h and R-0121-c in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`. The tier-2 spec's own amendment (#4119) restates its R-0026/R-0027/R-0032 words against this.

### Consequences

**Good:** no test can run against a production store, start a server, skip silently, or sweep another lane's live run. The operator's documented setup path is the tested path. The host-under-test is exercised as exactly the role it will run as.

**Bad / Trade-offs:** a local developer must provide a server, and there are two documented paths for doing so. Three roles and a run id add up to more fixture than before. The 24-hour age sweep assumes no run lives that long (stated). The orchestrator-marker and container-id reads are INFERRED (reasoned, not measured) until they're measured in the CI container.

## Pros and Cons of the Options

### Option 1 (chosen)

- Pro: every trap the repository has recorded has a mechanism and a seeded case.
- Con: it needs the most fixture code of all the options.

### Option 2 — fixture-started disposable cluster

- Pro: tests need zero operator setup.
- Con: it re-creates the host-driven lifecycle that the engine decision rejected (ruling 7091, option 2). Packaging the binaries it would need is also still an open question, tracked in #4019.

### Option 3 — skip when unconfigured

- Pro: it's convenient locally.
- Con: this is the skip-with-no-assertion class that has already burned this repository. Coverage narrows while the gate stays green.

### Option 4 — one role for harness and host

- Pro: it's simpler.
- Con: it can't satisfy R-0117-c, because the harness needs `CREATEDB`. The smoke host could never serve.

## Amendment 2026-10-22 — the superuser credential, the harness check and the CI container (#4119)

**Status: APPROVED at the spec-exit of the #4119 amendment to the CI specs and V0 spec R-0120 (with R-0119-a's repeated-key refusal, amended 2026-10-25), 2026-10-25.** This is the maintainer's conditional approval (#4119 activities 8420, 8438 and 8452), and its condition is recorded as met at #4119 activity 8494. It takes effect at that spec-exit, as ruled 2026-10-20 (#4119 activity 7849 item 3). The amendment is dated 2026-10-22 because it records maintainer ruling 2026-10-22 (#4119 activity 7867). The spec-side corrections carry *(Amended 2026-10-20, #4119)* markers.

This is an in-place amendment per the [ADR README](README.md), and nothing above is rewritten. The requirement text is spec R-0120 in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md` as amended 2026-10-20, and its R-0119-a as amended 2026-10-25. [P-0010](P-0010-storage-substrate-engine.md), a [project ADR](../glossary.md#p--adr), carries the matching amendment for DE6 and DE9.

**Superseded in this record, with what replaces it:**

1. **"Two required URLs" (summary, Considered Options item 1) and, in Decision Outcome, "`MNEMRA_TEST_SUPERUSER_URL` (read by one gated binary only, enforced by a source check); either absent or unreachable fails the first acquiring test by name."**

   Every Postgres test binary requires one variable, `MNEMRA_TEST_DATABASE_URL`.

   The superuser credential is `MNEMRA_TEST_SUPERUSER_URL` with no password, plus `MNEMRA_TEST_SUPERUSER_PASSWORD_FILE`. The file has mode `0600`, checked on the opened descriptor in the same way R-0119-b checks the host's file. Only one gated cell, `tests/instance_check_privileged.rs`, requires the credential, and it's **not inherited through any environment**. The cell's recipe builds the binary without the two variables and places them in the built executable's environment only, never in a workflow, job or `just ci` environment. The recipe reads them from the superuser location `~/.config/mnemra/test-superuser/` (under `$XDG_CONFIG_HOME` when set). Both the CI setup step and the documented local setup write that location.

   A process running under the same uid can still read that file and the cell's environment. That is accepted risk `AR-0015`. *Superseded wording (Warden R3-W10): "held by that process alone".*

   The recipe never exits 0 without having run the binary, so a local `just ci` runs the cell (ruling 8067 item 3). The cell counts as executed only when its recipe is reachable from every chain `just ci` runs, locally or in CI (tier-2 R-0033 as amended).

   A source check alone confined nothing, because every child process inherits the environment. The shared fixture now fails closed with `superuser_url_leaked` when either variable is set in a process whose **compile-time** test-target name isn't `instance_check_privileged`.

   The preflight in `just ci` requires the harness URL, and it refuses either superuser variable and any `PG*` variable. This supersedes Decision Outcome's "a `just ci` preflight naming the variables". Every test-side spawn of the production binary starts from `env_clear()`.

   *(Anchors: P-LeastAuthority; V-Consistency, for the R-0119-a/-b credential shape; P-CheckCoversTheClaim, with identity keyed on an attribute a leak can't set; P-TrustworthySignal, never a skip; rulings 7867 item 1, 8067 item 3.)*

2. **Added: the harness role is checked against an allowlist, in R-0117-c's query shape** (ruling 8037).

   On a connection to `postgres`, the fixture requires all of the following:

   - The server is PostgreSQL 16 or later.
   - `session_user = current_user`.
   - The role has no `SUPERUSER`, `BYPASSRLS` or `REPLICATION`.
   - By `pg_has_role(session_user, …, 'MEMBER')` over every other role, it's a member only of run-grammar roles that hold none of those three attributes.

   Anything else fails closed with `harness_overprivileged` (spec R-0120-a(6)).

   *Superseded draft wording (round 3): "reads `rolsuper`, `rolbypassrls` and `rolreplication` for the harness role and every role it can `SET ROLE` to, checks membership in the three server-file predefined roles".* That check was keyed on `current_user` and the `SET` privilege. It missed `SET FALSE` grants, `ADMIN`-only grants and every unlisted predefined role (MEASURED, #4119 activity 8047 Q2, Q4).

   *(Anchors: P-LeastAuthority; P-SecurityLayered, which here means failing closed and enumerating what is permitted; V-Consistency, for R-0117-c's shape.)*

3. **Context, "CI runs a service container"; Considered Options item 1, "digest-pinned service with a bump trigger"; and Decision Outcome, "CI provides a digest-pinned pgvector/PostgreSQL 16 service with a `pg_isready` wait".**

   CI now starts a container from the same digest-pinned image **by job steps**, so that it can present a per-run certificate. Ruling 7867 item 1 sets six conditions:

   - The SAN contains the URL host.
   - The server key's owner and mode are stated.
   - The port is bound to `127.0.0.1`.
   - Passwords are `add-mask`ed.
   - `docker logs` runs on failure.
   - No superuser URL appears in the job or workflow environment.

   Tests connect over TLS. The host under test connects exactly as production does (verify-full plus a password file). The harness connects over verified TLS with its throwaway password in URL userinfo (ruling 7867 item 3).

   *(Anchors: ruling 7849 item 2; ruling 7867 items 1 and 3; R-0119-d; P-SecurityLayered.)*

4. **Decision Outcome, "The sweep removes the run's own objects …"**

   What counts as "own" is now decided by parsing each name right to left into fixed fields and comparing them, never by a prefix or `LIKE`. A drop takes only names the process created, re-checked by `datdba`. Teardown failures are loud.

   The process that generated the run id owns the run's roles and directory, and each binary drops only its own databases. The sweep of "the run's own objects" no longer runs inside a run that the sweeping process doesn't own. On every exit path, the `EXIT` trap of the `ci` recipe names any leftover database, tears the run down and prints `GATE leaked-objects` (R-0120-a(3)/(5), R-0120-b as amended).

   *Superseded draft wording (round 3): "`GATE leaked-objects` ends the gate".* That was a chain step that couldn't pass on a green run.

   *(Anchors: P-CheckCoversTheClaim; P-TrustworthySignal; P-LeastAuthority, with one owner per object.)*

5. **Added: one URL-to-options path.**

   Every test URL is parsed by the parser that spec R-0119-a specifies for the host, in one of four modes (`host`, `superuser`, `harness`, `sentinel`). A repeated query key is refused in every mode, the host's included (spec R-0119-a as amended 2026-10-25, maintainer ruling 2026-10-25, #4119 activity 8289). `PG*` variables are refused in test processes, never scrubbed there. Messages print parsed fields only (spec R-0120-a(7); ruling 8037).

   *(Anchors: P-SecurityLayered; V-Simplicity; V-Consistency.)*

6. **Decision Outcome, "Before provisioning, the fixture refuses a server holding any non-test database that carries the migrations table or that it cannot connect to, caching the scan per run."**

   The guard is now a name allowlist. Any database other than `template0`, `template1`, `postgres` or a `mnemra_test_*` name refuses the server. `postgres` is checked for the migrations table. There's no cache (spec R-0120-a(8); ruling 8067 item 2).

   *(Anchors: P-SecurityLayered, by enumerating what is permitted; V-Simplicity.)*

7. **Decision Outcome, "a fresh-machine job inside the required "CI gates" check".**

   The fresh-machine job is its own job with its own container. The gates job `needs:` it and fails first unless it succeeded (spec R-0120-g as amended; threat model F-4).

   *(Anchors: P-SecurityLayered, fail closed; control-integrity CI5.)*

8. **Added: run-scoped passwords as SCRAM verifiers, and the PostgreSQL 16 grants.**

   The fixture sets each run-scoped password as a SCRAM-SHA-256 verifier computed on the client, so no statement carries a plaintext password. It self-grants `SET` on both run roles (which also yields `INHERIT`) and creates each test database with the run owner role as `OWNER`. It never grants itself `pg_signal_backend`. The template it clones is flagged `IS_TEMPLATE true` (spec R-0120-a(2), (9); MEASURED, #4119 activities 8047 Q1, Q3, Q5 and 8064 I-18).

   *(Anchors: V-Security; P-LeastAuthority.)*

*Rejected, kept with reasons:*

- **The superuser password in an environment variable.** The gated scenario's spawned host needs a password file under R-0119-d anyway, and R-0119-a rejects a password held in the environment.
- **A leak check that fires on every holder (the round-2 draft).** The gated binary is a fixture consumer, so the check fired on the permitted case.
- **A `services:` container.** No step can generate a certificate that it will present.
- **The marker scan with a per-run cache.** A non-dedicated server passed it, `postgres` was exempt, and the cache was a forgeable file.
- **A harness check keyed on `current_user` with the `SET` privilege and a three-role denylist (round 3).** It was passed by a startup `role` setting, a `SET FALSE` grant, an `ADMIN`-only grant and every unlisted predefined role.

## Amendment 2026-10-28 — one server per lane (#4363)

**Status: DRAFT, pending the maintainer's exit approval of the #4363 amendment to spec R-0120 (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`).** The direction is the maintainer's. On 2026-10-28 he selected only "Separate server per lane (Recommended)", whose option text read "each lane gets its own Postgres server and port, so lanes cannot interfere". He did not select "one harness role per lane (D2), keep sharing and patch in round 3, cut scope and park" (#4363 activity 9016). For the lane's identity he chose "Declared lane name" (#4363 activity 9037). Both records are Puck's, and the option wording was Puck's. The text below is the draft's.

**Superseded in this record, with what replaces it:**

1. **Context, "Two lanes share one machine and may share one server".** Lanes share one machine, and each has its own server.

   A lane claim enforces this. The server's superuser writes the claim on `mnemra_test_template`, and every acquisition, the teardown executor and the gated cell read it and fail closed on it (spec R-0120-i(a)). The lane's identity is a declared lane name, bound to the worktree it was written for.

   Concurrent runs of one lane still share that lane's server. Examples are two runs in one worktree, or a task worktree beside its lane's main one. R-0120-i keeps the guarantee for them.
2. **Decision Outcome, "Good: … or sweep another lane's live run".** This now reads "or sweep a concurrent run's live objects". Another lane's runs aren't on the server at all.
3. **Accepted risk `AR-0016`** (`docs/src/architecture/overview.md`) is amended in the same change. Its acceptance of lanes sharing one server and one harness role is retired. Its acceptance for concurrent runs within one lane is kept.

The chosen option, its drivers and the other options are unchanged.

*Rejected, kept with reasons:* the three directions the maintainer did not select, as recorded in activity 9016. They are one harness role per lane, keeping one shared server and patching it, and cutting scope and parking. That record gives no reason against any of them beyond the selected option's own, "so lanes cannot interfere". The shared-server class had drawn new review findings in two rounds running (#4363 activity 8988).

*(Anchors: [P-PreserveDecisionSpace](../glossary.md#p-preservedecisionspace) (preserve the option space), because the superseded premise stays above with what replaces it; P-GuaranteeByMechanism, because the one-server rule is a check, not a convention.)*

## Amendment 2026-10-29 — one CI image per supported PostgreSQL major (#4291)

**Status: the direction is the maintainer's; the wording is the #4291 draft's until his exit approval of the #4291 amendment to spec R-0117 and R-0120 (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`).** *(Approved 2026-10-29: the maintainer approved the #4291 amendment (#4412 activity 9363; recorded on #4291 as activity 9365), so the wording below is no longer a draft.)* This is an in-place amendment per the [ADR README](README.md), and nothing above is rewritten.

The maintainer made these rulings:

- "Floor in spec, set in code" (2026-10-25, #4291).
- "At most two, test-enforced" (2026-10-29, #4291 activity 9171).
- "Highest major only", for the PG coverage shard (2026-10-29, #4291 activity 9171).
- "Split: approve policy now, drift later" (2026-10-29, #4291 activity 9325). This one defers the scheduled drift workflow to task #4444.

The host's supported PostgreSQL majors are one host code constant of at most two keys, and the host refuses a major nobody has tested. The requirement text is spec R-0117-a, R-0120-c and R-0120-g as amended 2026-10-29. [P-0030](P-0030-delegated-policy-inventory-supply-chain.md) carries the matching amendment for the floors.

| Superseded text | Replaced by | Anchor |
|---|---|---|
| Decision Outcome: "CI provides a digest-pinned pgvector/PostgreSQL 16 service" (as amended 2026-10-22: a container started by job steps from the same digest-pinned image) | One digest-pinned image reference per key of the host's supported-major table, each started by job steps as amended 2026-10-22. The required check runs its whole verify chain once per reference, as sequential legs of the `ci` job. Each leg is one run with its own container, stopped before the next leg's container starts, so a lane still has one live server at a time (Amendment 2026-10-28). There is one fresh-machine job per reference, each on its own clean runner. Each run reports its server's `server_version_num` by a native channel (a runner-local file, or each fresh-machine job's `outputs:`). The required check fails, naming the major, when a key has no chain or no fresh-machine report, and when a report's server major is not a key. `coverage-pg` runs once, from the reference whose server reports the highest key. At V0 the table holds one key, so this is the 2026-10-22 shape unchanged | rulings 2026-10-25 and 2026-10-29 (#4291); `P-CheckCoversTheClaim`; `P-TrustworthySignal` TS2 (an enumeration that gates what runs ships its reconciliation) |
| Decision Outcome: "a scheduled workflow that fails when the tag's digest moves" | Deferred to task #4444 (maintainer ruling 2026-10-29, #4291 activity 9325, "Split: approve policy now, drift later"). The scheduled workflow's redesign, per reference and per key, gates #4161's plan task T16 only, and no such workflow is built before it lands (spec R-0120-c as amended 2026-10-29) | ruling 9325; [`P-Defer`](../glossary.md#p-defer) (defer mechanism choice until evidence forces it) DF1: #4444 is a prerequisite of T16, recorded on #4444 |

*Rejected, kept with reasons:*

- **A matrix keyed on the image tag's text.** The tag is a label, not the server's report (`P-CheckCoversTheClaim`, key parity).
- **A matrix of legs.** Legs writing one output name overwrite one another (INFERRED), so the per-leg reports could reach the reconciliation only through a new artifact Action (coverage-shard spec R-0097).
- **`coverage-pg` once per key.** It was not selected on 2026-10-29.

## Amendment 2026-10-31 — key 16's interim under spec R-0117-a (4) (#4484)

**Status: drafted on the design lane with the #4484 amendment to spec R-0117-a (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), against `main` at `69f7ccf`; it is approved with that amendment.** *(Approved 2026-10-31, #4484 activity 9823: the maintainer approved the #4484 amendment as is, so the wording below is no longer a draft.)* This is an in-place amendment per the [ADR README](README.md). Nothing above is rewritten, and no decision of this record changes.

Two passages of the 2026-10-29 amendment above are read with spec R-0117-a as amended 2026-10-31:

- Its status paragraph says "the host refuses a major nobody has tested". That doesn't hold for key `16` until the interim ends, because key `16` is admitted although it is untested in item (4)'s sense.
- Its first row says "The required check runs its whole verify chain once per reference … and there is one fresh-machine job per reference", with the check that fails "when a key has no chain or no fresh-machine report".

The amended spec clause carries a named interim exception to its item (4) for key `16`. The exception binds key `16`'s chain runs from a stated change. It binds key `16`'s fresh-machine job from the change that lands the spec's R-0120-g job, which is where the interim ends (maintainer rulings 2026-10-31, #4484 activities 9744, 9760 and 9766). The spec's note is the requirement text; this note only points to it.

## Amendment 2026-12-29 — the run id's hash, a start time that does not match, and how names are read (#5168, #4376)

**Status: records the #5168 amendment of 2026-12-28 to the V0 substrate spec (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), made with #4376.** The maintainer accepted that amendment's three listed risks on 2026-12-29 (#5168 activity 16597). Its other items were decided at author level, on the anchors that the spec's clauses name. This is an in-place amendment per the [ADR README](README.md). Nothing above is rewritten, and each superseded phrase is quoted here with what replaces it. The spec is the requirement text. The chosen option and its drivers stand. [P-0010](P-0010-storage-substrate-engine.md) carries the matching amendment for DE6 and DE9.

| Superseded text | Replaced by | Anchor |
|---|---|---|
| Decision Outcome: "the hash over hostname, boot id and container id" | The hash covers what decides whether a pid can be judged from here, and nothing else. On Linux that is the boot id and the process's pid namespace; on macOS it is the boot-session id. An input that can't be read is an error. A run on a host and a run in a container on that host no longer share a hash, so neither reads the other's live pid as dead. **Accepted risk:** two virtual machines resumed from one memory snapshot, sharing one test server, share both inputs and could delete each other's test databases. The maintainer accepted it (spec R-0120-a). No container id is read for the run id, so the Consequences remark that the container-id read is INFERRED has no object | P-CheckCoversTheClaim (keyed on the pid space the liveness check ranges over); V-Simplicity |
| Decision Outcome: "same-hash objects whose pid is dead or whose epoch mismatches" | Among the same-hash objects, the sweep removes only those whose pid is dead. A live pid whose start time doesn't match the run id is **kept and reported** as `sweep_kept_unverifiable`, because a wall-clock step gives every live run such a mismatch. **Cost:** when another process takes a killed run's pid, that run's objects stay, reported at every sweep, until that process exits or the 24-hour age sweep takes them after a reboot (spec R-0120-i(b)) | P-SecurityLayered (a control that can't confirm denies the drop) |
| Decision Outcome: "every name built to fit 63 bytes and parsed from the right"; Amendment 2026-10-22 item 4: "parsing each name right to left into fixed fields" | The run fields are read from the fixed prefix `mnemra_test_`, left to right, because they hold no underscore. Only the last field, `<n>`, is taken from the right, because a binary's name may hold underscores. This corrects the wording; the accepted names don't change (spec R-0120-a) | V-Honesty |
| Amendment 2026-10-22 item 2: "`session_user = current_user`" | Both must also equal the user of the harness URL. The harness connection also sets `search_path` to `pg_catalog` before its first read, as the host's own check does (spec R-0120-a, R-0117-c (1)) | V-Consistency (R-0117-c's shape) |
| Amendment 2026-10-28 item 1: (silent on a run id from another machine) | The teardown executor compares the run id's hash with its own before it judges the pid. When they differ, it refuses before any drop (spec R-0120-i(b)) | P-SecurityLayered (fail closed) |
| Amendment 2026-10-29, first row: the required check fails "when a key has no chain or no fresh-machine report, and when a report's server major is not a key" | The check also fails when a report's server is below its key's floor, and when one kind of report appears twice for one major (spec R-0120-c) | P-TrustworthySignal (the run proves the release the table admits) |

*Rejected, kept with reasons:*

- **Adding the pid namespace and keeping the hostname.** The hostname can change during a run, and it separates nothing that the boot id doesn't.
- **The container id.** The current cgroup interface doesn't show it.
- **Comparing raw start ticks, which no clock step moves.** The age rules need a wall-clock time, so the ticks would be one more field in every name, on Linux only.
- **A wider tolerance.** No value covers a resumed machine.

## More Information

- [P-0010](P-0010-storage-substrate-engine.md) §Amendment 2026-10-19 covers DE6 and DE9, meaning what exits in CI and tests. [P-0026](P-0026-db-connection-authentication-transport.md) covers the subject of the expected-failure entries. See also the tier-2 spec amendment, #4119. The ingestion re-read, #4121, is unrelated to this ADR.
- Packaging and local install experience is tracked in #4019.
