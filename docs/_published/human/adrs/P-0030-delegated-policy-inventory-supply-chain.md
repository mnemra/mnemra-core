---
title: "P-0030: Delegated-policy inventory and supply chain"
summary: "Every policy the host delegates to the operator's PostgreSQL instance is either a hard clause the host verifies on every check (server major and minor floor, pgvector floor from security history, durability settings on a writer-shaped session, UTF8, schema version, password_encryption = scram-sha-256, parameter logging off) or a named operator obligation the host emits and the deployment document carries verbatim (twelve items, NOT VERIFIED BY MNEMRA, including the lost host-side supply-chain verification). Control-class ADR 5 of the operator-Postgres amendment."
primary-audience: agent
---

---
status: "accepted"
date: "2026-10-19"
decision-makers: ["the maintainer"]
consulted: ["Warden (security review)", "Bolt (operations review)", "Charon (canon review)", "Sage (the version floors, in progress)"]
informed: []
supersedes: null
superseded_by: null
---

# P-0030: Delegated-policy inventory and supply chain

## Status

`accepted`. This [project-level architecture decision record](../glossary.md#p--adr) (P-ADR) was authored as `proposed` on 2026-10-19 at the gate for tracker task #4018 (ruling 7793, ADR 5). The maintainer accepted it the same day (#4018 activity 7800), together with the amendment that moves Mnemra to an operator-run Postgres, at commit `08f4b8e`.

The two version floors (the lowest versions the host will accept) were also filled that day, from a measurement by Sage (ruling 7793, item AE6). They are **PostgreSQL 16.15** and **pgvector 0.8.7**. The evidence is cited on requirements R-0117-a and R-0117-b of the spec ([R-codes](../glossary.md#r-codes) are stable identifiers for numbered requirements) and summarised below.

## Context and Problem Statement

The embedded engine (the Postgres that the host ran itself) wrote its own configuration and checked the binaries it ran against pinned hashes (`KNOWN_GOOD_HASHES`, `libs/mnemra-host/storage/postgres/engine.rs:306` at `57cfeca`). With an instance run by the operator, every one of those policies belongs to the operator.

The maintainer ruled on this (#4018 activity 7261 item 1; verbatim at 7260): "when we defer required policy to an external entity we need to do due diligence". So each policy is a requirement that's verified at startup and fails closed. Anything that can't be checked is named explicitly as the operator's.

No principle in the workspace's architecture canon covers runtime verification of a policy that a product delegates to an external party. `P-VerifyInheritedState` covers agent handoffs. The canon question is filed as #4050, and this record doesn't invent an answer.

The security review (Warden) widened the inventory to include password hashing, server-side parameter logging, `pg_hba` (PostgreSQL's client authentication rules), network exposure and certificate rotation. It also asked that the lost supply-chain verification be labelled a loss, not a transfer.

## Decision Drivers

- **A delegated policy is verified or named, never assumed.** This comes from ruling 7261 and the `P-SecurityLayered` principle: a control that errors denies.
- **Honesty about what the host can't see.** The binary emits the list of operator obligations, and that list is asserted equal to the document (the V-Honesty value; the `P-GuaranteeByMechanism` principle).
- **Floors come from security history, not feature history.** A version floor is a security requirement, so it's set from the advisories it closes (ruling 7793; V-Security).
- **Every clause is hard at V0** (ruling 7761). There's no machinery for degrading individual capabilities until a clause needs it.

## Considered Options

1. **An explicit inventory: hard checked clauses plus an emitted, document-mirrored obligations list; floors from security history (chosen).**
2. **Check what is convenient; document the rest in prose.**
3. **Keep a host-side pin table for the operator's binaries.**
4. **Floors from feature history (the HNSW-introducing pgvector release; the pinned PG minor).**

## Decision Outcome

Chosen option: **1.**

The host connects as the serving role (the database role it runs as) and verifies the following on every check:

- The PostgreSQL major version (`16`) and a minor version floor.
- The pgvector extension is present, at or above its floor.
- `fsync`, `full_page_writes`, `synchronous_commit` (which must not be `off`) and `data_sync_retry = off`, all read on a session shaped like a writer's.
- `server_encoding = UTF8`.
- The schema is at the binary's version. There's no automatic migration at start.
- `password_encryption = scram-sha-256`.
- `log_parameter_max_length` and `log_parameter_max_length_on_error` are both `0`.

Both floors are the latest release that closes the published advisories, each labelled with what it closes. Sage measured them on 2026-10-19 (MEASURED, meaning run or read rather than reasoned):

- **PostgreSQL 16.15** (`server_version_num ≥ 160015`). 55 CVEs affect 16.x. All are fixed by 16.15, and 25 are fixed only there. Representative items rated CVSS 8.8 are CVE-2026-16239, CVE-2026-14669, CVE-2026-14664, CVE-2026-15741 and CVE-2026-14670. CVE-2026-14666 is also listed, as relevant to row-level security (RLS). The source is `postgresql.org/support/security/`.
- **pgvector 0.8.7**. This floor is set by CVE-2026-103484 / GHSA-pw7q-9788-x566 (CNA CVSS 8.8), an IVFFlat out-of-bounds write that leads to arbitrary code execution and affects every earlier release. 0.8.7 also closes CVE-2026-18022 and CVE-2026-3172. The sources are NVD, OSV and the GitHub global advisory database.

The floors have a **re-check mechanism**, not a fixed review cadence. The weekly workflow required by R-0120-c fails when a newer 16.x minor (next scheduled 2026-11-12) or pgvector release exists above the recorded floor, or when the CI image falls below either floor.

For the record, it was measured that the embedded design's pins were below both floors. Those pins were PostgreSQL 16.4.0 and portalcorp 0.16.105, which bundles pgvector 0.8.0. Its pgvector channel couldn't reach 0.8.7 at all.

There are twelve obligations the host can't verify. They're held as one code constant, printed by `mnemra check-db --obligations` under "Not verified by mnemra", and asserted equal to the deployment document by a docs test:

- Persistent storage for the data directory.
- Backups and point-in-time recovery.
- The supply chain of the Postgres and pgvector install. This is **a loss relative to the embedded pins, labelled as such** (accepted risk `AR-0011`).
- The `max_connections` arithmetic, including the temporary extra connections while a pool is rebuilt.
- The owner credential being unreachable from the serving user ID, and the ident map.
- `pg_hba` never set to `trust`, `password` or `md5`.
- Existing passwords stored as SCRAM.
- `listen_addresses` and firewall exposure.
- TLS certificate expiry and rotation of the certificate authority (CA).
- Minor-version patching.
- Disk-full conditions and write-ahead log (WAL) archiving.
- Treating the server log as content-bearing unless `log_error_verbosity = terse`, because of the `DETAIL` lines on constraint violations (INFERRED, meaning reasoned rather than observed).

*(Anchors: maintainer rulings 7261, 7761, 7771 (`AR-0011` to `AR-0013` signed off) and 7793 (floors from security history); `P-SecurityLayered`; `P-GuaranteeByMechanism`; V-Honesty; V-Security; [`P-Defer`](../glossary.md#p-defer) (defer mechanism choice until evidence forces it), under which the unverifiable half is named, not dropped; canon gap #4050.)*

**Implemented by** these requirements in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`:

- R-0117-a and R-0117-b: the floors with their advisory citations.
- R-0117-d, R-0117-g, R-0117-h, R-0117-k and R-0117-l: the checked clauses.
- R-0117-j: the twelve obligations.
- R-0118-d: `--obligations`.
- R-0120-c: the digest pin for the CI image and its scheduled bump trigger, which covers the test environment's own supply chain.

The register entries `AR-0011` to `AR-0013` are in `docs/src/architecture/overview.md`.

### Consequences

**Good:** The operator knows exactly what the host checks and exactly what it doesn't. A setting that drifts shows up as a visible not-ready reason within one check interval. And floors move with advisories rather than with features.

**Bad / Trade-offs:** The host verifies nothing about the binaries it talks to. That's named as a loss and an accepted risk. Twelve obligations are a real burden on the operator. A minor version floor turns an unpatched instance into a not-ready host; the pressure is intended, but it's operationally loud. `log_error_verbosity` is left to the operator, because forcing `terse` would take away every operator's diagnostics.

## Pros and Cons of the Options

### Option 1 (chosen)

- Pro: complete and honest. Every item is either checked, with a seeded failing case, or printed and mirrored in the document.
- Con: it's a long list to maintain. The docs test is what keeps it from drifting.

### Option 2 — check the convenient, prose for the rest

- Pro: less to build.
- Con: the prose half is a convention a future reader must recall. The omission that matters is the one nobody wrote down.

### Option 3 — a host-side pin table for the operator's binaries

- Pro: looks like the embedded posture.
- Con: the host doesn't install or run the binaries, so a pin would check a path it never executes. That's a false instrument (the V-Observability value).

### Option 4 — floors from feature history

- Pro: easy to state (`0.5.0` for HNSW; the embedded pin for PostgreSQL).
- Con: a floor set by what happened to be installed or needed is a measurement, not a target (`P-ReliabilityTarget`). Ruling 7793 rejected it.

## Amendment 2026-10-29 — the floors: a policy in the design, values in host code (#4291)

**Status: the direction is the maintainer's; the wording is the #4291 draft's until his exit approval of the #4291 amendment to spec R-0117 and R-0120 (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`).** *(Approved 2026-10-29: the maintainer approved the #4291 amendment (#4412 activity 9363; recorded on #4291 as activity 9365), so the wording below is no longer a draft.)*

This is an in-place amendment, as the [ADR README](README.md) describes. Nothing above is rewritten, and each superseded phrase is quoted here with what replaces it.

The maintainer's rulings are these:

- On 2026-10-25 (#4291, answered through an AskUserQuestion prompt): "Floor in spec, set in code".
- On 2026-10-29 (#4291 activity 9171, which is Puck's record of his selections, with Puck's wording for the options): "Drift job, with lead time" for the end of life of a supported major, "Same shape as Postgres" for pgvector, and "At most two, test-enforced" for the number of supported majors.
- Also on 2026-10-29 (#4291 activity 9325): "Split: approve policy now, drift later". This defers the floor-drift workflow to task #4444.

The spec states each interface minimum (PostgreSQL 16 or later; pgvector with HNSW) and the floor policy. The supported majors, their floors and the pgvector floor are one constant in the host code. So adding a major, or raising a floor, is a code change gated by tests and never a spec edit. The host still refuses a major nobody has tested.

The requirement text is spec R-0117-a, R-0117-b and R-0120-c as amended 2026-10-29. [P-0031](P-0031-test-substrate-isolation.md) carries the matching amendment for the CI images.

⚠ [P-0010](P-0010-storage-substrate-engine.md) §Amendment 2026-10-19, item AE6, still reads `16.15` and `0.8.7` as the floors ruled, and the P-0030 entry of its follow-ups table reads "floors 16.15 / 0.8.7 from AE6". It's a lagging copy, to be reconciled by whichever of #4291 and #4412 lands second. This is recorded as an acceptance criterion on #4412 (activity 9313) and in the exit list of the #4291 amendment to the V0 spec.

**Superseded in this record, with what replaces it:**

| Superseded text | Replaced by | Anchor |
|---|---|---|
| Decision Outcome: "the PostgreSQL major (`16`) and a minor floor" | A major in the host's supported-major table (PostgreSQL 16 or later, at most two majors) and that major's minor floor. A major enters the table only in a change whose required check runs the whole verify chain and the fresh-machine job on it, and stays only while they keep running on it (spec R-0117-a (1), (4) and (5) as amended) | rulings 2026-10-25 and 2026-10-29 (#4291); [`P-LockContract`](../glossary.md#p-lockcontract): the contract locks, the values vary behind it; `P-CheckCoversTheClaim`: "supported" is checked on the major it names |
| Decision Outcome: "Both floors are the latest release that closes the published advisories, labelled with what each closes, MEASURED by Sage 2026-10-19: **PostgreSQL 16.15** (…) and **pgvector 0.8.7** (…)", read as the floors this record decides | The policy stands, and it is what this record decides: each supported major's floor is the latest minor of that major that the PostgreSQL security page lists as fixing a published advisory, or that major's `.0` when it lists none; the pgvector floor is the latest pgvector release that fixes a published advisory, one value for every major. The values are the host code constant's, set by the policy on the day they land. `16.15` and `0.8.7`, with their advisory citations, stay as MEASURED 2026-10-19 provenance, not as the constant's values (spec R-0117-a (3), R-0117-b (2) and (3) as amended) | ruling 7793 (floors from security history), carried; rulings 2026-10-25 and 2026-10-29 (#4291); #4249 activity 8380 (provenance keeps its version) |
| Decision Outcome: "the weekly R-0120-c workflow fails when a newer 16.x minor (next scheduled 2026-11-12) or pgvector release exists above the recorded floor, or when the CI image falls below either floor" | Deferred to task #4444 (maintainer ruling 2026-10-29, #4291 activity 9325, "Split: approve policy now, drift later"). The weekly workflow is redesigned there, per key and against the policies above, bound by the end-of-life ruling (#4291 activity 9171, item 1: warn about 180 days and fail about 90 days before the upstream end-of-life date) and the waiver ruling (activity 9257). It gates only task T16 of the plan for #4161, and no drift workflow is built before it lands. The response to a lagging floor stays a change to the constant, never a spec edit; until #4444 lands, a floor is checked only by review of the change that sets it (spec R-0117-a (3), R-0117-b (3) and R-0120-c as amended) | ruling 9325; `P-Defer` rule DF1: #4444 is a prerequisite of T16, recorded on #4444 |
| Status: "The two version floors were filled the same day from Sage's measurement (ruling 7793, AE6): **PostgreSQL 16.15** and **pgvector 0.8.7**" | Kept unchanged as the record of 2026-10-19. Read it with the row above: those are MEASURED provenance, not values this record locks | #4249 activity 8380 |

*Rejected, kept with reasons:*

- The values written into the spec (the 2026-10-19 text). Every security minor and every added major would reopen a locked spec, which the 2026-10-25 ruling refuses.
- The pgvector floor kept as a minimum value in the spec (#4249 activity 8541, a lead decision). The 2026-10-29 ruling superseded it, because the same problem takes the same shape (V-Consistency).
- "PostgreSQL 16 or later" with no closed set of majors. The host would admit a major nobody has tested, which the 2026-10-25 ruling refuses.
- Running only the smoke and fresh-machine jobs on majors beyond the first. A major whose Postgres test cells never ran isn't tested (V-Quality).
- For end of life, two options weren't selected on 2026-10-29. One was the host refusing a past-end-of-life major outright, rejected because it strands operators with no lead time. The other was parking the matter with a human cadence, rejected because the failure it parks is silent.

## Amendment 2026-10-31 — key 16's interim under spec R-0117-a (4) (#4484)

**Status: drafted on the design lane with the #4484 amendment to spec R-0117-a (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), against `main` at `69f7ccf`; it is approved with that amendment.** *(Approved 2026-10-31, #4484 activity 9823: the maintainer approved the #4484 amendment as is, so the wording below is no longer a draft.)*

This is an in-place amendment, as the [ADR README](README.md) describes. Nothing above is rewritten, and no decision of this record changes.

Two sentences of the 2026-10-29 amendment above are read together with spec R-0117-a as amended 2026-10-31. One is the table row that reads "A major enters the table only in a change whose required check runs the whole verify chain and the fresh-machine job on it". The other is the status paragraph's "the host still refuses a major nobody has tested". That second sentence doesn't hold for key `16` (the entry for major 16 in the supported-major table) until the interim ends, because key `16` is admitted although it's untested in the sense of item (4).

The clause carries a named interim exception to its item (4) for key `16`. The exception ends in the change that lands the fresh-machine job of the spec's R-0120-g (maintainer rulings 2026-10-31, #4484 activities 9744, 9760 and 9766).

The status paragraph's other sentences are unchanged. So is the rejected alternative that "the host would admit a major nobody has tested": it refers to an open set of majors, which the interim doesn't create. The spec's note is the requirement text; this note only points to it.

## Amendment 2026-12-29 — a new major's first floor, and three obligations (#5168)

**Status: records the #5168 amendment of 2026-12-28 to the V0 substrate spec (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), made with #4376.** The maintainer accepted that amendment's three listed risks on 2026-12-29 (#5168 activity 16597). Its other items were decided at author level, on the anchors the spec's clauses name.

This is an in-place amendment, as the [ADR README](README.md) describes. Nothing above is rewritten, and each superseded phrase is quoted here with what replaces it. The spec is the requirement text. The policy stands: floors come from security history, and there are twelve obligations.

| Superseded text | Replaced by | Anchor |
|---|---|---|
| Amendment 2026-10-29, floors row: "or that major's `.0` when it lists none" | Or that major's `.1` when it lists none. A beta or release candidate reports the same version number as the `.0` (INFERRED), so a floor of `.0` would admit a pre-release server. **Cost:** a new major is refused until its first minor release (spec R-0117-a (3)) | P-SecurityLayered: a check that cannot tell denies; V-Simplicity |
| Decision Outcome: "`max_connections` arithmetic including the pool-rebuild transient" | The arithmetic also counts `reserved_connections`, beside `superuser_reserved_connections` (spec R-0117-j item 4) | V-Honesty |
| Decision Outcome: "the owner credential unreachable from the serving uid and the ident map" | Still so. The ident map may now also map the OS user that runs `mnemra init` to the serving role, because `init` ends with a check made as that role; [P-0027](P-0027-db-authorization-role-separation.md) records the accepted risk (spec R-0117-j item 5) | V-Honesty; P-LeastAuthority |
| Decision Outcome: "the server log treated as content-bearing unless `log_error_verbosity = terse`" | The server log is treated as content-bearing at every setting. `terse` drops the `DETAIL` line, but an error's own message can still quote a value (INFERRED) (spec R-0117-j item 12) | V-Honesty |

*Rejected, kept with its reason:* reading the version string for "beta" or "rc". It would take one more read and a text match to do what one digit does.

## More Information

- [P-0010](P-0010-storage-substrate-engine.md) §Amendment 2026-10-19 (items DE2 and DE9 "what exits", and the AE6 floors). [P-0027](P-0027-db-authorization-role-separation.md) owns the clauses for the database role model (R-0117-c and R-0117-e). Those are delegated policies too, but they're decided there.
- Accepted risks `AR-0011` (supply chain and storage), `AR-0012` (durability window) and `AR-0013` (hostile operator or other principals) are in the overview register.
- Packaging (who supplies Postgres, pgvector and the host binary) belongs to #4019, not to this ADR.
