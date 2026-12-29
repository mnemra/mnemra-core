---
title: "P-0027: DB authorization and role separation"
summary: "Two database roles created by the operator from host-printed SQL: an owner role that owns the schema and is used only by `mnemra init` under its own credential, and a serving role with DML grants only (Amendment 2026-12-29, #5168: read-only on the migrations ledger) — owning nothing, member of nothing, no CREATE anywhere, none of the five dangerous attributes — verified by the host on every instance check, with forced RLS reconciled against the catalog. Control-class ADR 2 of the operator-Postgres amendment; coordinated with the #3591 tenancy/RLS batch."
primary-audience: agent
---

---
status: "accepted"
date: "2026-10-19"
decision-makers: ["the maintainer"]
consulted: ["Warden (security review, rounds 1–4)", "Charon (canon review)"]
informed: ["the #3591 batched amendment (tenancy and RLS)"]
supersedes: null
superseded_by: null
---

# P-0027: DB authorization and role separation

## Status

`accepted`. This [architecture decision record](../glossary.md#adr) (ADR) was authored as `proposed` on 2026-10-19 at the #4018 gate, where ruling 7793 named it ADR 2. The maintainer accepted it the same day (#4018 activity 7800), together with the operator-run Postgres amendment, at commit `08f4b8e`. It coordinates with the #3591 batch of changes. That batch owns the template for row-level security (RLS) policies, the tenant key and the RLS manifest, which lists the tables RLS has to cover (rulings 7262, 7289).

## Context and Problem Statement

PostgreSQL row-level security is the reference implementation for keeping each workspace's data isolated ([P-0010](P-0010-storage-substrate-engine.md) D1). It has three bypasses. Any superuser skips it, and so does any role with `BYPASSRLS`. A table's owner also skips it if the table lacks `FORCE ROW LEVEL SECURITY`.

Who creates the roles has changed. Under the embedded database engine, the host created its own roles as a bootstrap superuser. Under an instance that the operator runs, the host holds no `CREATEROLE` and gets whatever roles the operator made.

The first draft of the amendment used one login role that both owned the schema and served requests. The maintainer rejected it (activity 7771) and ruled for two roles, which confirmed the content of the #3591 amendment (activity 7289).

Warden's security review then found a path to escalate to the owner on clusters upgraded with `pg_upgrade`. On clusters upgraded from version ≤ 14, the `public` schema keeps `CREATE` for `PUBLIC`, meaning every role. So an attacker using SQL injection could plant a function in a schema on the owner's `search_path`. That function would run with the owner's authority at the next `mnemra init`.

## Decision Drivers

- **Least authority as standing capability.** While the serving process serves, it must hold no authority to change the schema. This is `P-LeastAuthority`, the principle that a component holds only the authority its role needs.
- **Verified, never assumed.** Every precondition that RLS depends on is checked on every instance check (the host's check of the database server it was given), and a failed check blocks (maintainer ruling 7261 item 1). This also follows `P-SecurityLayered`, under which security controls compose in independent layers.
- **Opt-out polarity on the enumeration.** The RLS manifest is compared against the database catalog. A tenant-scoped table that's missing from the manifest fails loudly. `P-TrustworthySignal` (a passing check must mean what it reports) is the principle behind this.
- **Simplicity.** Two roles, not four. The embedded design had four `NOLOGIN` roles, and nothing ever connected as them (MEASURED `libs/mnemra-host/schema/init.rs:589-595` at `57cfeca`).

## Considered Options

1. **Two roles created by the operator from `--setup-sql` (chosen).** The owner role is used only by `init`. The serving role has only data manipulation (DML) rights and is verified on every check.
2. **One login role that owns and serves, relying on `FORCE ROW LEVEL SECURITY`.**
3. **Four roles as requirement R-0013-e originally wrote them (host-fns, migration, backup, health-probe), created by the host.**
4. **The operator hand-creates roles with no printed SQL.**

## Decision Outcome

Chosen option: **1.**

The operator runs the SQL printed by `mnemra check-db --setup-sql` once, with their own privileges. That SQL does the following.

- It creates the owner role and the serving role, both as `LOGIN NOSUPERUSER NOBYPASSRLS NOCREATEROLE NOCREATEDB NOREPLICATION`. They're created with `PASSWORD NULL`, and the passwords are then set on the client side through `\password`.
- It runs `REVOKE CREATE ON SCHEMA public FROM PUBLIC`.
- It runs `CREATE SCHEMA mnemra AUTHORIZATION <owner>`.
- Both roles get `CONNECT` and schema `USAGE`.
- It grants DML plus the owner's `ALTER DEFAULT PRIVILEGES` to the serving role.
- Neither role gets `CREATE`.

`mnemra init` runs as the owner with `search_path = pg_catalog, mnemra` and schema-qualified SQL, under an advisory lock. The serving host never holds the owner credential.

On every instance check the host verifies, as the serving role: the five attributes; that the role owns no relation in the mnemra schema; and that it has no membership, direct or transitive, in any other role. The allowlist for that membership check is empty, so predefined `pg_*` roles and the owner role are included. The host also verifies the following.

- The serving role has no `CREATE` on any non-system schema or on the database.
- The mnemra schema is owned by the owner role.
- Every table in the #3591 RLS manifest has both `relrowsecurity` and `relforcerowsecurity` true. The number of tables found equals the number in the manifest, and every table with a tenant column is present in the manifest.

Any failure is a hard not-ready reason.

*Anchors: maintainer rulings 7771 and 7289 (two roles), 7261 (verified, fail closed) and 7262 (RLS in V0); `P-LeastAuthority`; `P-SecurityLayered`; `P-TrustworthySignal`, through reconciliation with opt-out polarity; [P-0010](P-0010-storage-substrate-engine.md) multi-tenancy preconditions 1 to 3.*

**Implemented by** these numbered requirements ([R-codes](../glossary.md#r-codes)) in `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`:

- R-0117-c covers attributes, ownership, membership, `CREATE` and the schema owner.
- R-0117-e covers forced RLS and the reconciliation.
- R-0013-e, as amended, covers the two roles.
- R-0013-a, as amended, covers `init` running as owner, `search_path` and the advisory lock.
- R-0118-d covers `--setup-sql`.
- R-0119-g says that only `init` holds the owner credential.

### Consequences

**Good:** Even if the serving process is fully compromised at the SQL layer, it can't alter the schema. The RLS preconditions are facts the host observes, not assumptions. The owner's `search_path` can't be poisoned from `public`. The first draft also left a residual risk, that "the serving role can `NO FORCE` its own tables", and it disappears.

**Bad / Trade-offs:** The operator has two credentials and two passwords to set. `mnemra init` is a separate step with its own credential. The check can't see a copy of the owner secret stored somewhere else; that's named as obligation R-0117-j item 5 in [P-0030](P-0030-delegated-policy-inventory-supply-chain.md). A compromised host **process** (not only its SQL) that can read the owner's file is out of this ADR's reach. So [P-0029](P-0029-db-credential-files.md) requires the owner credential to be absent at serve time.

## Pros and Cons of the Options

### Option 1 — two roles, operator-created, host-verified (chosen)

- Pro: the serving role owns nothing, which closes the owner's bypass of RLS structurally. It also closes the `CREATE` escalation.
- Pro: every precondition has a test with a deliberately planted failure.
- Con: there's one more credential, and `init` can't share the serving connection.

### Option 2 — one role that owns and serves

- Pro: one credential and one setup step.
- Con: the serving process permanently holds authority over the schema, and `FORCE` is the only thing preventing an RLS bypass. The maintainer rejected this at 7771.

### Option 3 — four host-created roles

- Pro: the finest-grained split.
- Con: it needs `CREATEROLE` or a bootstrap superuser, and the host no longer has either. The four roles were `NOLOGIN` and nothing connected as them. Under the operator model, three of the four have nothing to do (backup belongs to the operator, and probes run as the serving role).

### Option 4 — operator hand-creates every role

- Pro: there's no printed SQL to maintain.
- Con: the result is the same as option 1, with more room for error and nothing that CI exercises. By contrast, the CI job for a fresh machine runs the printed SQL verbatim.

## Amendment 2026-12-29 — the login, the ledger and the owner role's name (#5168)

**Status: records the #5168 amendment of 2026-12-28 to the V0 substrate spec (`docs/specs/2026-05-24-mnemra-core-v0-substrate.md`), made with #4376.** That spec amendment listed three risks, and the maintainer accepted them on 2026-12-29 (#5168 activity 16597). Its other items were decided at author level, on the anchors named in the spec's clauses. This ADR is amended in place, as the [ADR README](README.md) describes. Nothing above is rewritten. Instead, each superseded phrase is quoted below next to its replacement. The spec holds the requirement text. The chosen option still stands: two roles, created by the operator and verified by the host.

| Superseded text | Replaced by | Anchor |
|---|---|---|
| Decision Outcome: "DML plus the owner's `ALTER DEFAULT PRIVILEGES` to the serving role" | One table is an exception. On the migrations ledger, `mnemra.schema_migrations`, the serving role holds `SELECT` alone. The setup SQL grants on all tables and runs before the ledger exists, so `mnemra init` takes the right away. On every run except `--dry-run`, it creates the ledger if it's absent, revokes all rights on it from `PUBLIC` and the serving role, and grants `SELECT` back. This is one transaction, committed before the first migration. If the serving role can write to the ledger (by table or by column, directly or through `PUBLIC`), that's a hard not-ready reason, `ledger_writable` (spec R-0117-c (4), R-0118-d) | P-LeastAuthority; P-GuaranteeByMechanism (enforce a guarantee with something that fails loudly, not with a convention) |
| Decision Outcome: "On every instance check the host verifies, as the serving role: the five attributes; …" | The login is judged first. `session_user` and `current_user` must both equal the user in the address the check connected with, or the result is `role_session_mismatch`. Without this, a superuser login switched to a limited role would be read as the limited role. The check sets `search_path` to `pg_catalog` before its first read, so a schema on the login's own path can't answer in place of the catalog. `mnemra init` makes the same comparison on its owner session before it changes anything (spec R-0117-c (1)) | P-CheckCoversTheClaim (a check supports no conclusion wider than what it examined). Here it's keyed on the login, not on the role the login was switched to |
| Decision Outcome: "the mnemra schema owned by the owner role" | The host learns the owner role's name from a required setting that isn't a secret, `MNEMRA_DATABASE_SCHEMA_OWNER`, which has no default. A schema owned by the connected role itself is refused as `schema_owner_mismatch`, whatever the setting holds. In other cases, if the setting is unset or empty, the check reports `owner_role_not_configured`. The setup SQL takes the owner's name from the same setting. `mnemra init` refuses to run when the setting differs from the owner it connects as (spec R-0117-c (3), (5)) | P-LeastAuthority. The serving host still never holds the owner's address |
| Decision Outcome: "under an advisory lock" | The lock belongs to the session, on the one connection `mnemra init` uses. It's held from before the first change until that connection closes (spec R-0117-h) | V-Reliability (the reliability value) |
| More Information: "R-0117-e reports `not_applicable` while the manifest is empty" | It does so only while no table in the schema carries the tenant column either. A tenant table with an empty manifest is a mismatch, and the host doesn't serve (spec R-0117-e) | P-TrustworthySignal. The first tenant table can't ship unreported |
| Consequences: "named as obligation R-0117-j item 5" (the sentence stands; the item it names is amended: as written it let no OS user but the host's reach the serving role) | The operating system (OS) user that runs `mnemra init` may reach both roles, because `init` ends with a check made as the serving role. The host's OS user still reaches only the serving role, and no other OS user reaches either one. **Accepted risk:** the user that runs `init` can now connect as the serving role. The maintainer accepted this (spec R-0117-j item 5) | V-Honesty (the honesty value); P-LeastAuthority |

*Rejected, kept with reasons:*

- Also revoking the right on the ledger at the end of the setup SQL. It would be a second copy of the statement, for a state the check already reports.
- Granting table by table instead of by default. A table missed from the list would fail at run time.
- A trigger on the ledger. It's a second mechanism where a missing grant is enough.
- No setting for the owner's name, or a default one. Either a schema owned by a third role would pass, or a wrong default would decide the result for a reason the operator never chose.

## More Information

- See [P-0010](P-0010-storage-substrate-engine.md) §Amendment 2026-10-19 (DE2, AE7 ruled). [P-0006](P-0006-v0-tenant-enforcement.md) and [P-0009](P-0009-rls-admin-token.md) own the host-side `WorkspaceCtx` (workspace context) enforcement, and this decision sits beneath it. When the reporting engine is enabled, the setup SQL includes the report role from [P-0020](P-0020-report-execution-context.md).
- The #3591 batch defines the RLS manifest, the policy template and the tenant key. R-0117-e reports `not_applicable` while the manifest is empty.
- The related threat-model rows are in the overview's retype subsection: the serving role (E) and `DF-setup-sql` (T).
