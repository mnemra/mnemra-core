---
modulation: cold-start
---

# Frame: One shared mnemra service over HTTPS

**Date:** 2026-12-24
**Status:** locked (the maintainer approved at the Frame-exit gate, 2026-12-28, #4127 activities 16132 and 16257)
**Intake:** `docs/intent/https-shared-service.md` (locked, tag `brief/https-shared-service/intent-locked`)
**Task:** #4127

## Stage 2a — Elicitation

The maintainer confirmed this shape on 2026-12-24 ("Yes to both", #4127 activity 15957). Items marked **[P]** are Puck's additions for the Architect to test, not his words.

- **E1 One process.** One long-running host serves every session. Each request's credential is checked before the MCP library sees the request.
- **E2 Certificate.** The service makes its own certificate, valid only for its own addresses, and clients trust that certificate directly. No certificate authority. **[P]** The next certificate is placed in clients' trust files before it is used, because a session does not re-read that file.
- **E3 Identity.** One credential per role, chosen when a session starts. A session with no role is refused with a clear message. **[P]** Reads that do not attach are available, so a hook does not lock out the session it serves.
- **E4 Session credentials live only in 1Password.** Not copied to the operating-system keychain or to a file. Cost accepted: sessions cannot connect while 1Password is locked. How often it asks for approval is not yet tested. *(Both cost sentences are superseded by ESC-2 A: one unlocking token sits in the login keychain, so sessions connect while 1Password is locked, without prompts.)*
- **E5 On the Mac.** The service and PostgreSQL start at login and restart after a crash. The service runs from an installed copy, separate from any development checkout.
- **E6 Management is local.** Issuing, listing and revoking credentials are commands on the serving machine, never reachable from an agent session's connection.
- **E7 Before everyday use.** A nightly backup and one tested restore, and a visible warning 14 days before the certificate expires.
- **E8 Move to the Linux server.** Copy the data, prove every record matches, issue new credentials. Going back after the first write on the server loses that write.
- **E9 The service's private key [P].** An owner-only file on the machine it runs on, because the service starts with nobody present. The maintainer opts in or refuses by name at Frame exit. *(He opted in: ESC-1.)*

Evidence: #4127 activities 15757, 15920, 15923, 15927 and 15940.

## How to read this Frame

- **SVC-n** decisions, **RD-n** routine ones, **ESC-n** choices put to the maintainer, **PB-n** checks owed before the Spec locks, **QH-n** quality scenarios. Missing numbers are under "Cut in review". V0, SR and CW as in the intake; a "session role" is CW's role-instance.
- **MEASURED** = read in code or crate source, true at `90124a1`. **INHERITED** = from a cited probe, record or ruling, not re-run. **INFERRED** = reasoned. Nothing was built or run for this Frame.
- **‡ = specified in V0, not built.** #4161 delivers it. Today `mnemra init` is the only command (MEASURED `cmd/mnemra/main.rs`).
- *Reopens* names what would change a decision; unless a detector is named, whoever meets it raises it.
- Every ESC item below is decided except ESC-5 and ESC-9. Text resting on either takes the recommended side.

## Quality-attribute scenarios

Priority, from the intake: integrity and attribution, confidentiality of credentials and keys, availability.

| ID | Stimulus and environment | Response | Measure |
|---|---|---|---|
| QH-1 | A network device answers for the service's name | the session refuses and sends no credential | 0 requests reach it |
| QH-2 | A credential is revoked while its session works | the next request is refused | 0 later successes |
| QH-3 | A second session starts in a role whose first is still working | `poll` refuses it | 0 state changes by it |
| QH-4 | The host process is killed in everyday use | it restarts; an open session's next call succeeds | within 60 s |
| QH-5 | PostgreSQL stops with sessions open | every request is refused until it returns | 0 requests served on a remembered login |
| QH-6 | A caller with no credential sends slowly or a lot | dropped at a time or size bound | 0 body bytes read |
| QH-7 | The certificate nears expiry, or backups stop, and nobody reads logs | a daily notification | 14 days or more before expiry; within 37 h of the last good backup |
| QH-8 | The database is lost; the last nightly run succeeded | the tested restore is followed | at most 24 h of writes lost |

No availability objective is set beyond QH-4 and QH-8, a recorded decision under `P-ReliabilityTarget`: one operator notices an outage on the next call. A second person reopens it.

## Data flow diagram

Names follow `docs/src/architecture/overview.md`; † marks elements already there. `DF-mcp-https` replaces `DF-mcp-stdio`.

```d2
TB-client: {
  EE-agent-session
  P-credential-helper
  P-session-hook: "P-session-hook (#5141)"
  DS-client-trust: "DS-client-trust (current + next certificate)"
  DS-vault-unlock: "DS-vault-unlock (ESC-2)"
}
TB-vault: "TB-vault (off the local network)" {
  DS-credential-vault
}
TB-lan: {
  EE-lan-device
}
TB-mnemra-host: "TB-mnemra-host †" {
  P-listener
  P-authentication
  P-mcp-adapter
  P-core
  P-health-handler: "P-health-handler † (owner-only socket)"
}
TB-operator-local: "TB-operator-local (serving machine)" {
  EE-operator: "EE-operator †"
  P-manage-cli
  P-backup-handler: "P-backup-handler † (nightly)"
}
TB-fs-secrets: "TB-fs-secrets †" {
  DS-tls-key: "DS-tls-key (current + next)"
}
TB-fs-service: {
  DS-install
  DS-logs
}
TB-postgres: "TB-postgres †" {
  DS-credential-table: "DS-credential-table (hashes, role binding)"
  DS-pg-content: "DS-pg-content †, DS-pg-state †"
}
TB-fs-backup: "TB-fs-backup †" {
  DS-fs-backup: "DS-fs-backup †"
  DS-backup-status
  DS-move-export
}
TB-off-machine: {
  DS-backup-copy: "DS-backup-copy (ESC-5)"
}
TB-plugin-sandbox: "TB-plugin-sandbox †" {
  P-plugin-instance: "P-plugin-instance †"
}

TB-client.DS-vault-unlock -> TB-client.P-credential-helper: DF-vault-unlock
TB-vault.DS-credential-vault -> TB-client.P-credential-helper: DF-credential-read
TB-client.P-credential-helper -> TB-client.EE-agent-session: DF-credential-header
TB-client.DS-client-trust -> TB-client.EE-agent-session: DF-trust-read
TB-client.P-session-hook -> TB-client.EE-agent-session: DF-hook-inject (stored content)
TB-client.P-session-hook <-> TB-mnemra-host.P-listener: DF-hook-call
TB-client.EE-agent-session <-> TB-mnemra-host.P-listener: DF-mcp-https
TB-lan.EE-lan-device -> TB-mnemra-host.P-listener: DF-lan-connect
TB-fs-secrets.DS-tls-key -> TB-mnemra-host.P-listener: DF-tls-key-read
TB-mnemra-host.P-listener -> TB-mnemra-host.P-authentication: DF-http-request
TB-postgres.DS-credential-table -> TB-mnemra-host.P-authentication: DF-credential-lookup
TB-mnemra-host.P-authentication -> TB-mnemra-host.P-mcp-adapter: DF-authenticated-request
TB-mnemra-host.P-mcp-adapter -> TB-mnemra-host.P-core: DF-core-call
TB-mnemra-host.P-core <-> TB-postgres.DS-pg-content: DF-substrate-rw †
TB-mnemra-host.P-core <-> TB-plugin-sandbox.P-plugin-instance: DF-plugin-invoke †, DF-host-fn-call †
TB-mnemra-host.P-core -> TB-fs-service.DS-logs: DF-telemetry-emit †
TB-mnemra-host.P-core -> TB-operator-local.EE-operator: DF-notify
TB-fs-service.DS-install -> TB-mnemra-host.P-core: DF-install-load
TB-operator-local.EE-operator -> TB-operator-local.P-manage-cli: DF-cli-invoke †
TB-operator-local.EE-operator -> TB-mnemra-host.P-health-handler: DF-health-probe †
TB-operator-local.P-manage-cli -> TB-postgres.DS-credential-table: DF-credential-manage (owner role)
TB-operator-local.P-manage-cli -> TB-postgres.DS-pg-content: DF-init, DF-restore
TB-operator-local.P-manage-cli -> TB-vault.DS-credential-vault: DF-credential-issue (pipe)
TB-operator-local.P-manage-cli -> TB-fs-secrets.DS-tls-key: DF-key-generate
TB-operator-local.P-manage-cli -> TB-client.DS-client-trust: DF-trust-distribute
TB-postgres.DS-pg-content -> TB-operator-local.P-backup-handler: DF-backup-read †
TB-operator-local.P-backup-handler -> TB-fs-backup.DS-fs-backup: DF-backup-write †
TB-operator-local.P-backup-handler -> TB-fs-backup.DS-backup-status: DF-backup-status
TB-fs-backup.DS-backup-status -> TB-mnemra-host.P-core: DF-backup-status-read
TB-fs-backup.DS-fs-backup -> TB-off-machine.DS-backup-copy: DF-backup-copy
TB-operator-local.P-manage-cli <-> TB-fs-backup.DS-move-export: DF-move-export (SSH between machines)
```

On the Mac one OS account holds everything but the vault, the plugin sandbox and any off-machine copy, so the other zones separate nothing from a same-user program. On the Linux server every line is a real boundary. `DF-hook-inject` is the shortest path for PROPOSED-1: #5141 must label injected content with its source and present it as data.

## Operating constraints

- Security wins over Simplicity where they pull apart (`P-SecurityLayered` → `V-Security`): a lookup on every request, a name at every launch.
- Otherwise the smallest mechanism that meets the criterion (`P-Defer` → `V-Simplicity`): no authorization server, private CA, admin HTTP surface, push, rate limiter or configuration file.
- Instruments ship with the listener (`P-Defer` ↔ `P-InstrumentBefore`: the latter wins on production surfaces).
- Error codes -4001 to -4007 and the tool schemas do not change (`P-LockContract` → `V-MigrationCost`).

## Rationale chain

Every session should meet one always-running mnemra the same way, wherever it runs. Each criterion and constraint is carried by:

- **Criteria.** 1 Shared: SVC-1, SVC-12. 2 HTTPS only: SVC-2, SVC-17, SVC-20. 3 Verified server: SVC-3, SVC-4. 4 Authenticated callers: SVC-6, SVC-8. 5 Operator-managed: SVC-6, SVC-11, ESC-8. 6 Local only: SVC-17. 7 Unattended: SVC-12, SVC-13. 8 Survive restart: SVC-8, SVC-9. 9 Distinct: SVC-9, **with #5145**. 10 Move: SVC-16. 11 Renewal: SVC-4, SVC-6, SVC-15. 12 Connecting: SVC-7, SVC-9, ESC-9 on Linux. 13 Diagnosable: SVC-21.
- **Constraints.** 1 HTTPS: SVC-5, SVC-18. 2 One host: SVC-1, SVC-12. 3 Credential first: SVC-1, SVC-8. 4 Control plane off: SVC-11. 5 Platforms: SVC-5, SVC-12, SVC-13. 6 Durable storage: everyday use waits for #4161. 7 stdio rules: SVC-18. 8 No key vouches for others: SVC-3. 9 Key custody: RD-2, RD-3, ESC-1. 10 Health socket: SVC-20. 11 Revision: SVC-17. 12 Own account: SVC-13. 13 Bounds: SVC-17. 14 Client credential: SVC-7, SVC-19, ESC-9. 15 Standard: SVC-13. 16 One way in: SVC-2, SVC-19.

## Decisions

### Layers

**SVC-1 One process, four layers, one direction: listener → authentication → MCP adapter → core.** *Anchors: E1; `P-SecurityLayered` (a check the caller can skip is never the boundary; `tools/list` is unauthenticated today, MEASURED `libs/mnemra-host/mcp/server.rs`).*
- *Listener:* peer filter, TLS, HTTP limits. *Authentication:* ahead of the MCP library; reads and removes the `Authorization` header, attaches the caller's context. *Adapter:* tool names, schemas, revision, error mapping; refuses a request without that context. *Core:* itself checks permission, verb exposure, health and arguments.
- The `_meta` token is removed with no fallback.
- *Against:* login inside the MCP handler, as today (the library parses unchecked input); a reverse proxy (a second service to patch, which must still pass identity inward).
- *Reopens:* the library stops handing request context to handlers (it does in 3.9.0, MEASURED); the authentication tests catch it.

**SVC-2 The core carries no MCP types.** *Anchors: intake constraint 16; `P-GuaranteeByMechanism`; `P-MinBlastRadius`.*
- *Now:* login; the permission, verb-exposure, health, coordination-action and cursor checks in `libs/mnemra-host/mcp/server.rs` and `mcp/dispatch.rs`; the `rmcp` types in `libs/mnemra-host/coordination/session_plane.rs`, `leases.rs` and `messages.rs`. The stdio transport and its gate are deleted.
- *When next touched:* module renames; splitting schema text from adapter code.
- *Held by* a lint: no `rmcp` path in the host library's production code outside `mcp/`. Tests, comments and #5141's client are out of its range.
- *Against:* moving login only (a second frontend skips the rest); a separate core crate (more change, same boundary).
- *Reopens:* a frontend that is not MCP (non-goal 6).

### Certificate and TLS

**SVC-3 One self-signed certificate per machine, trusted directly.** *Anchors: E2; intake constraint 8; `V-Simplicity`; `P-LeastAuthority`.*
- `CA:FALSE`, server use only, for names the operator gives. Mac: `localhost` and `127.0.0.1`; clients use the address. Linux server: its network name, never `localhost`. The key is made where it is used and never copied, by backups included (SVC-12).
- **Critical name constraints cover DNS names and IP addresses on every certificate**; one with no IP address excludes all IPv4 and IPv6. A `rustls` client accepts certificates signed by a trusted leaf's key (INHERITED, activity 15940), and its verifier skips any name type left out (MEASURED in its source).
- *Departure:* RFC 5280 allows name constraints on CA certificates only. Without them constraint 8 fails for the client command.
- *Against:* a private CA, the ordinary way (its key can vouch for any site; he chose none); a public CA (needs a public name); client certificates (a second secret).
- *Reopens:* PB-5, or a third serving name.

**SVC-4 Clients always trust two certificates, the current and the next.** *Anchors: E2; intake criterion 11; `V-Reliability`; `V-Reversibility`.*
- E2's [P] item holds, made permanent: a session does not see changes to its trust file (INHERITED, activity 15927). The first pair lasts one and two years, each later one two, so only a session open over a year is cut off.
- *Renewal:* one command checks that keys and certificates match, promotes "next", makes a new one, and writes the complete two-certificate file. The operator **restarts the service first**, which ends no session (INHERITED, activity 15940) and serves a certificate every client already trusts, then installs the file on every client.
- *A forgotten client* shows early: this feature adds both fingerprints and expiries to `/ready`‡, to compare with each client's file; on the Mac the command compares. *A missed renewal* still works late, since "next" is already trusted.
- The file travels to another machine over SSH with a verified host key.
- *Suspected key theft, in this order:* stop every session; replace both keys; restart the service; revoke every credential (the thief may have collected them); install the new trust file on every client; on the Mac, revoke the vault's service-account token, make a new one and repeat first install's two refusal checks, because whoever read the keys could read it too; only then reissue credentials and start sessions. A session left running still trusts the stolen keys and would send the thief its new credential. Renewal and theft replacement each leave a record, as SVC-6's acts do.
- *Against:* live reload on a signal (a failed-reload state, to save a restart of seconds); renewing with the same key (INFERRED not to help); adding "next" only near expiry (cuts off older sessions); automatic switching by the service (nobody learns that clients need the new file).
- *Reopens:* the client starts re-reading its trust file.

**SVC-5 TLS 1.3 and HTTP/1.1 only, on `rustls` with `aws-lc-rs` for the whole binary, database TLS included.** *Anchors: `V-Security`; `V-Consistency`.*
- `rustls` deprecates `ring` for lacking post-quantum support, and `aws-lc-rs` is its default (MEASURED, 0.23.49). Its licences are on this repository's allow list (read, gate not run). The verifier must carry the RUSTSEC-2026-0382 fix. Its C code is ESC-6.
- *Against:* staying on `ring`; two providers (which one runs becomes an accident).
- *Reopens:* the advisory or licence gate goes red.

### Credentials and identity

**SVC-6 Opaque credentials, looked up on every request.** *Anchors: intake criteria 4 and 5; `P-LeastAuthority`; `V-Simplicity`.*
- P-0008's shape stays: 32 random bytes, only a hash stored, no cache.
- **The session role lives in a new table keyed by credential id.** The migration guard rejects any `ALTER TABLE` (MEASURED `libs/mnemra-host/schema/migrations.rs`) and is not narrowed. The new table has no workspace column, so it needs no row-security statement either. No other decision here alters a table.
- *Issue* writes the value once, to a pipe and never a terminal, and prints the id apart; the vault item holds both, so an orphaned row can be found. The operator runs it himself, outside any session: an agent's shell output is also a pipe.
- *List* never shows the value or hash. *Revoke* deletes the rows; the next request fails, and leases run out on their own clock. *Replace* is issue, store, revoke: the session gets 401, the helper reruns, the call succeeds (INHERITED). Each act leaves a record on the serving machine, before any row is deleted.
- *Against:* signed tokens (revocation needs a block list); a cache (revocation lags); expiry (non-goal 11).
- *Reopens:* a second person issues credentials.

**SVC-7 A helper reads the session's credential from 1Password.** *Rests on ESC-2 A.* *Anchors: E4; intake constraint 14; floor FL-2, FL-5.*
- The launch sets the role. Claude Code runs the helper on connect and after a 401. Setup is user-level, never in a repository. No secret is passed as an argument.
- It never fails silently: no role, no session name and an unreadable vault each send a fixed placeholder that the service answers in words. A helper that exits with an error shows a misleading message (INHERITED, activity 15940).
- *Against:* a static header from the environment (the secret sits there, and a 401 does not recover); copies in a file or keychain (E4).
- *Reopens:* PB-3.

**SVC-8 What is refused, in order.** *Anchors: intake criterion 4; `P-SecurityLayered` (a control that errors denies).*

| Condition | Answer | Database |
|---|---|---|
| Peer outside the ranges; not TLS; failed handshake | closed, no MCP response | no |
| Wrong path, method, `Host` or `Origin` | 4xx, fixed body | no |
| Credential missing, malformed or a placeholder | 401; a placeholder's says what to fix | no |
| Well-formed credential while not ready‡ or draining‡ | 503, fixed body, constant `Retry-After` | no |
| The lookup fails or exceeds its own short bound | 503 | tried |
| Credential unknown, or its permission is not exactly `agent` with a bound role | 401 | yes |
| Session name missing or malformed | 400 saying so | yes |

- **With the database down every request is refused**, `tools/list` included, which retires V0 R-0118-h's answers. Reasons go to the health socket and the log.
- *CW R-0074:* a write refused at login gets the 503, not R-0074-b's structured error, which remains for a store lost after login. The client contract treats both as unavailable. The lookup counts inside its 10 s bound, and its acceptance test moves.
- *Against:* 401 for everything (the helper reruns for the wrong fault; a lookup error does this today); a static tool list while not ready.
- *Reopens:* PB-4.

**SVC-9 A session is its role plus a random name minted at launch.** *Anchors: intake criterion 9; CW R-0064-c; E3.*
- One credential per role cannot meet criterion 9 alone. The credential id is today's session identity and a second attach by it is a renewal (MEASURED `libs/mnemra-host/coordination/session_plane.rs`), so two sessions in one role would silently share leases and messages.
- The launch also sets a random name, sent in a second header. The host derives the session identity from workspace, role and name into the existing `session_id` column, so replacing a credential detaches nobody.
- A second session gets `actor_live_attached` and the time the attachment ends. `poll` accepts only the credential's own role, else `attachment_mismatch`.
- **Hooks and subagents are their parent session** (same environment, same header; INHERITED). This meets E3's [P] item: a hook cannot lock out its own session, and messages it receives stay in later polls until dealt with. Stated in the procedure and tested.
- **Prerequisites: the commit the Spec pins must contain both.**
  - *#5145, landed on `main` as `90124a1`.* Every successful coordination operation now renews the attachment (CW R-0064-d). Before, only `poll` did, and a working session could lose its role.
  - *#5166, open.* A content call waits for a free plugin slot instead of failing at once. Today there are five, and a sixth call at the same moment gets `plugin_not_registered` (MEASURED at `90124a1`, `libs/mnemra-host/plugin/pool.rs`, `libs/mnemra-host/plugin/trap_recovery.rs`).
  - *Related, not a prerequisite:* #5157, a write that might be lost after a timeout during `BEGIN`; read in the source, not reproduced.
- The name is not a secret. It separates honest sessions, not a holder of that role's credential. Two sessions on one job need two roles.
- *Against:* the credential alone (above); a credential per launch (a management act each time); a handle from `poll` (identity would travel through the model); the MCP session id (gone in this revision).
- *Reopens:* PB-1 or PB-2, or a client offers an authenticated session identity. The relaunch wait is ESC-4.

### Management

**SVC-11 Management commands run on the serving machine only.** *Anchors: E6; intake criterion 5, constraint 4; `P-LeastAuthority`; `P-GuaranteeByMechanism`.*
- Credential commands use the database's owner role, as `mnemra init` does; certificate commands the service's account; backup, restore and manifest the instance's administrator. None is a tool, and no socket has a route for them.
- **A new permission, `agent`:** an enumerated list of content and coordination verbs; any other host or plugin verb is denied. The listener accepts `agent` only. Today writing needs `admin`, and an unknown scope falls back to reading everything (MEASURED `libs/mnemra-host/auth/role.rs`); both end.
- **The serving role reads the credential tables and cannot write them, and the host checks it.** The instance check‡ gains a hard clause: any insert, update, delete or truncate right there, by table or column, means not ready. A test grants back each right, on each credential table in turn, and expects that. An owner-run migration and `--setup-sql`‡ both apply it, so a re-run cannot undo it. The migration revokes all and grants read back, since the guard also rejects the word `TRUNCATE`.
- That stops a serving process tricked into running a session's SQL, not a compromised one on the Mac (ESC-8).
- Records that give an agent-facing act to `admin` (policy fields, report authoring, `admin-only` rows) must say `agent` or "local command"; until then it is refused.
- *Against:* an admin route on a socket (no caller); `admin` on the listener (one stolen credential manages the server); `read_observer` on the listener (no consumer).
- *Reopens:* managing from another machine, or a read-only client, becomes a real need.

### Running it

**SVC-12 On the Mac: login agents and an installed copy.** *Anchors: E5; intake criterion 7; `V-Reliability`.*
- PostgreSQL and mnemra start at login and restart after a crash, in any order; the host retries the database‡. A bad setting or a taken port leaves it up, not ready‡ with the reason, retrying. The service writes JSON records to stderr, kept in an owner-only file (mode `0600`) that it bounds.
- It runs from a versioned directory outside any checkout, built from committed source, with a link naming the current version. The host finds its files relative to itself, no longer by the build checkout's path (MEASURED `libs/mnemra-host/mnemra_host.rs`).
- Configuration is environment variables holding no secret; the database address follows V0 R-0119‡. A peer-authenticated socket‡ means no database password. PostgreSQL's usual Mac defaults need three changes: a private socket directory, no TCP listener, no `trust` lines (INFERRED).
- **The first install waits for a newer PostgreSQL major.** Homebrew packages pgvector only for majors newer than the one V0 R-0117-a's supported-major table admits during its interim (INHERITED, #4161 activity 16109), and the host refuses a major that is not in the table‡. The interim ends with #4161's fresh-machine change (task T24 of its plan); #5164 then adds the major this service runs on. Approved with this Frame. The table names the majors and this record does not (#4249).
- **Upgrade:** install the new version and confirm the previous one is present → disable the service → back up, verified → with the *new* binary, `check-db`‡ and `init --dry-run`‡ → `init` → move the link → enable → `mnemra ready`‡ and one real call.
- **Way back:** with no migration, move the link. After one, restore the pre-upgrade backup: every write since is lost and every credential is reissued.
- **No system backup may copy the keys, the move export or the live database directory**, whatever ESC-5 decides.
- **First install** is one ordered procedure, written with the Spec. It sets those exclusions, puts the service-account token in the keychain from a prompt or stdin, never as a command argument, tries a write and a second vault with the vault's service account (both must be refused), and ends in a test notification and one real call.
- *Against:* a system-wide daemon (needs root); containers (a virtual machine for two processes), also as a way round the wait for the newer major; building pgvector from source for the major admitted today (a compiled library to rebuild by hand at each PostgreSQL upgrade, to save a wait); running from the checkout (a branch switch changes the live service).
- *Reopens:* a second Mac, or #4019.

**SVC-13 On the Linux server: a systemd service under its own account.** *Anchors: intake constraints 12 and 15; `P-LeastAuthority`.*
- V0 R-0118-k‡ holds the unit's content; its readiness and watchdog signals are owed work the Mac run does not exercise. Installed files are root-owned.
- **Separation rule, locked.** No account that sessions run under can reach the database owner role, the superuser, the **serving** role, the instance administrator's account or the service account, by peer map, access-rule line, group or `sudo`. The service account cannot reach the owner role or superuser. So the operator manages the server from a login no session uses.
- **Its test**, before everyday use, from a session account: connecting as each role, becoming each account, reading the key, backups, export or any database password, and writing the binary, plugins or service definition are all refused. The owner and superuser connections are also tried from the service account.
- The database is reached by peer socket. A password file would need its own named opt-in.
- *Waits for the rebuild and the published standard (#5131), which constraint 15 makes a block:* distribution, PostgreSQL's install, containers, firewall, hardening, and the **notification route, owed before everyday use there**. Everything else follows SVC-4, SVC-12 and SVC-15.
- *Against:* the operator's own account (constraint 12); locking the details now.
- *Reopens:* a departure from the standard that touches a decision here.

### Backup and the move

**SVC-15 A nightly backup, watched by the service.** *Anchors: E7; `V-Reliability`; `V-Observability` (detect an expected signal that goes missing).*
- `mnemra backup`, specified as a `not_supported` stub (V0 R-0011-d‡), becomes real. A scheduler that catches up after sleep runs it as the instance's administrator, because forced row security‡ hides rows from other roles.
- **It takes a manifest on the dump's own snapshot** and stores them together: a row count and digest per table. A restore can then be proved although sessions kept writing.
- **It verifies before it prunes:** write under a temporary name, read the whole archive, rename, then keep the 14 newest verified ones. A failed or partial one never counts. The latest pre-upgrade archive stays until the next upgrade.
- **Credential rows are not dumped**; their empty tables are. After a restore by any other route, all credentials are revoked.
- **Restore:** roles and grants (`check-db --setup-sql`‡) → an empty database with the extension, no `init` → restore → manifest matches → `init --dry-run`‡ shows nothing pending → issue credentials and update the vault. **Done once into a scratch database before everyday use.**
- **The running service watches, not the job.** The job writes its last result where the service can read it. The service checks hourly, and shows a notification and logs it at most daily per cause: the last backup failed; none is good within 36 hours, or ever; the served certificate has under 30 days left; disk space is low. A stopped service shows on the next call.
- *Against:* the job reporting on itself (silent when it stops); continuous archiving (a second system, to save under a day); copying the live data directory.
- *Reopens:* a day's loss is felt, or a dump outgrows its nightly window.

**SVC-16 The move: copy, prove, switch.** *Anchors: E8; intake criterion 10; `V-Reversibility`.*

*Before:* constraint 15's check is approved; #2167 (sessions when the service is away) is answered; the server's PostgreSQL major and pgvector are at least the Mac's; its binary is from the same commit; its backup and notification work.
1. **Disable** the Mac's service and nightly agents, so nothing restarts them. PostgreSQL stays up.
2. Make an owner-only export and manifest with the backup command. Copy over SSH.
3. Restore as in SVC-15. The manifests must match: tables come from the catalog, only credential tables are excluded, rows sort by bytes, and time-zone, date and number formats are pinned, since the two systems differ.
4. Make the server's own keys and certificates, issue new credentials, start, point sessions at it.
5. Read back sample artifacts through the service. The manifest proves messages and leases, since `poll` writes.
6. Delete both copies of the export, **also if the move is abandoned**. Remove the Mac's certificates from trust files and its keys from disk.
7. After the server's first tested restore, check the Mac database still matches its manifest, then drop it and its backups.

- *Way back:* until a session first writes to the server, `poll` included, re-enable the Mac's agents. After that, going back loses what the server took (E8).
- *Against:* replication (non-goal 10); an application-level export (a second format to prove).
- *Reopens:* the manifests differ for a reason other than data.

### What the listener refuses

**SVC-17 Loopback by default, and bounded before login.** *Anchors: intake criteria 2 and 6, constraints 11 and 13; `P-SecurityLayered`.*
- Listens on `127.0.0.1` unless given an address **and** explicit ranges; one without the other is not ready. The filter uses the real peer address, so nothing in front may rewrite it.
- *Before login:* 10 s for the handshake, 10 s and 32 KiB for headers, 256 connections, no body read. Every refusal closes the connection. *After:* 16 MiB per body (today's stdio cap, MEASURED `libs/mnemra-host/mcp/transport.rs`), 32 requests at once, 60 s each. Starting values; the Spec locks that each bound exists and is tested.
- Each tested by its opposite being refused: revision 2026-07-28 only; no legacy sessions; per-request metadata required; no `initialize`; `Host` list; `Origin` check. One path, `POST`, plain JSON.
- *Against:* rate limiting and lockout (non-goal 11); refusing public ranges in configuration (stops no in-scope actor).
- *Reopens:* the refusal log shows a legitimate call meeting a bound.

**SVC-18 Every rule tied to stdio, and every trip-wire.** *Anchors: intake constraint 7; `P-PreserveDecisionSpace`; `P-Defer`.*

| Rule or trip-wire | Disposition, and what reopens it |
|---|---|
| Incoming size cap | **Holds**: 16 MiB, HTTP 413 |
| Parse-error reply | **Holds** after login, with P-0012's log rules |
| Initialize gate | **Retired**: no handshake in this revision; SVC-17's settings replace it |
| Drain on stop | **Holds**‡ on `SIGTERM`, 10 s. Stop on stdin end is **retired** |
| microVM posture | **Fires; not adopted**, no gain for one operator. New trigger: packaging for others (#4019) |
| REST surface | **Fires; not built** (constraint 16). New trigger: non-goal 6 |
| Push transport (CW R-0072-c) | **Fires; not built**, polling meets every criterion. New trigger: a designed request. The merger question tied to it stays closed |
| Accepted risk R-0003 | **Retires** with stdio; TLS gives the confidentiality it lacked |
| Signing custody (P-0005) | **Does not fire**: one service at a time, no key travels |
| Offline mode (#2167, CW) — *not in the intake's list* | **Fires at the Linux move**, which requires its answer |
| V0's no-TCP-port test (HS-6‡) — *not in the intake's list* | Becomes "the MCP port is the only one" |
| ADR slot `P-MCPWriteSemantics` — *not in the intake's list* | **Partly answered:** size cap, framing, transport (SVC-17 and here); rate limits not built (non-goal 11). Write conflicts, deletion rules and duplicate detection (KG-18) stay in the slot, **parked** until #4585 decides what moves to mnemra. Threat rows citing it are re-pointed |

### Client command, probes, records

**SVC-19 mnemra ships the client command as its own small binary**, calling the same address. Direction only; #5141 designs it. *Anchors: intake constraint 16; `P-LeastAuthority`; `V-Consistency`.*
- *Requirements it inherits (constraint 14):* read the credential from the store itself, never an argument or environment variable; print it at no level; no option to skip the certificate check. *Warnings:* one TLS-verifier path brings a refused licence (INHERITED); vault reads on every hook would exhaust ESC-2's daily quota.
- *Against:* a subcommand of the server binary (management on every client); each consumer writing its own.
- *Reopens:* #5141 finds the two cannot be separate.

**SVC-20 P-0032: the owner-only socket‡ is the only probe surface** for `/health`, `/ready` and `/metrics`; `mnemra ready`‡ is its command form. The TCP listener serves MCP only. Closes P-0010 AE5. *Anchors: intake constraint 10; `P-LeastAuthority`.*
- *Against:* an open health route on the listener (tells the network what is wrong); a second TCP port (criterion 2).
- *Reopens:* #5131's check calls for a network probe.

**SVC-21 Every refusal leaves a record that says why, and every write one that says who.** *Anchors: intake criterion 13; `P-InstrumentBefore`; `V-DataMinimization`.*
- *Refused:* time, peer, and one reason from a closed list with an entry for each cause in SVC-8 (each placeholder and draining included), plus `certificate_expired`, a failed handshake while the served certificate is past expiry. A test compares the list with the code. Repeats from one peer are counted.
- *Allowed:* credential id, role, session identity, peer, action, outcome, duration, **and for a write the id of the artifact written**. So a stolen credential in use can be noticed, and a writer traced while the log lasts. Nothing records this today (MEASURED `libs/mnemra-host/mcp/server.rs`). It is a log record apart from the per-verb metric, from which V0 R-0004-a bars ids. Never content or headers.
- Peer addresses, session identities and artifact ids are kept only as long as the log.
- *Metrics, added by this feature:* those reasons, backup age, certificate days left, free disk, served version.
- The credential type cannot be printed, and the header is marked sensitive. A test seeds a credential, sets the most verbose level, drives every refusal, and finds no match.
- *Against:* telling the caller the reason; a separate audit store.
- *Reopens:* a failed connection the records do not explain.

## Cut in review

- **SVC-10, reads that need no attachment.** Puck's addition (E3's [P] item), not something the maintainer asked for. SVC-9 meets the need without it, and it rested on `message list`, which is not built (#2393). A separate credential for hooks stays rejected: it would rival its session. E3's [P] sentence stays above as the record and no longer applies.
- **SVC-14, lease clocks across sleep.** Nothing changes: leases use the database's clock and fail closed (PB-7). Pausing clocks was rejected, because a crashed holder would keep its lease. *Reopens:* work lost to a lease that expired in sleep; **parked**, reviewed when #4585 decides what moves to mnemra.
- **ESC-7, a stored author on each artifact.** Not built. The intake asked whether a reader can tell who wrote something: **messages name their sender; artifacts do not. The operator can trace a writer in SVC-21's records, only while the log is kept.** Filed as #5146. It needs a new table and a changed read result, and a misled session would still sign as itself.
- **A limit on each credential's parallel calls.** Puck's addition after the 2026-12-28 approval, not something the maintainer asked for. To work it needs an amendment to CW R-0073-c, a place beside R-0074-b and -c, new refusal rows and a rule for releasing permits, for a risk below the bar. KG-19 records the risk instead.
- **RD-8, RD-9** were not routine: now KG-18 and ESC-9. Also cut: running the move in reverse, log bounding by the backup job, live certificate reload.

## Bounded option-space for the Spec

*May choose:* names and the port; SVC-17's values, with a reason; refusal wording; the manifest's row digest; how session identity is derived, if SVC-9's outcomes hold.

*May not:* add a listener, transport, route or agent-facing tool; accept a credential outside the header; remember a login; skip a certificate check; put a secret in configuration; widen `agent`; narrow the migration guard.

## Checks owed before the Spec locks

Short throwaway probes on invented data.

| ID | Question | If it fails |
|---|---|---|
| PB-1 | Can the helper send two headers? | The name goes in a static header; it is not secret |
| PB-2 | Do an interactive session, its hooks and a background subagent send role and name? | SVC-9 returns to this Frame |
| PB-3 | Does the chosen ESC-2 route work without prompts, in the client's time limit, **and with no internet**? Is it refused a write and a second vault? Started as ESC-2's conditions say, can a session's shell reach any other vault? Does the real issue pipeline work, and exit non-zero on failure? At the client's most verbose logging, does a seeded credential or unlocking token reach any log or transcript? | ESC-2 returns to him with the result; a leak blocks the Spec (FL-2) |
| PB-4 | What does a session do on 400, 401 with a message, 503, and **when it starts before the service**? Does it recover? | SVC-8's codes change; the refusals stand |
| PB-5 | Do Claude Code and a `rustls` client accept both of SVC-3's certificate shapes in a two-certificate file, and refuse one signed by its key for another DNS name, IPv4 or IPv6 address? | A one-use CA whose key is deleted, which needs him (E2) |
| PB-6 | Does the TLS provider build on both platforms and pass the licence and advisory gate? | ESC-6 returns to him |
| PB-7 | After sleeping past a lease's expiry and the nightly run, does the session recover and the backup run? | The procedure says what to do |

## Consultations

- 2026-12-24, probes: #4127 activities 15757, 15920, 15923, 15927, 15940. Warden on the research: 15860.
- 2026-12-24, review round 1, Warden, Cerberus and Bolt: activity 15973. Round 2, Warden and Cerberus, on the revision. Round 3, both, on the next revision: no new blocker or high finding (activity 15982).
- 2026-12-28, Warden and Cerberus on the change recording his answers: three high findings, all on the parallel-call limit, since cut (activity 16153).

## Routine decisions (batched)

- **RD-1** The credential table keeps the name `admin_tokens`; the guard refuses a rename, which buys accuracy only.
- **RD-2** The private key has no default path, so naming the file is the opt-in (FL-1).
- **RD-3** The key file follows V0 R-0119-b's bare-host rule‡ only: a regular file, owned by the service's account, mode `0600`, checked on the opened file at every read. Its group-readable mounted-secret shape is refused.
- **RD-4** Certificates are made by a Rust library inside mnemra (`P-RustDefault`).
- **RD-5** Both service definitions set `MNEMRA_ENV=production`.
- **RD-6** The first-run token file goes with the `admin` token (ESC-3); the procedure deletes old files and `admin` rows.
- **RD-7** Tests that drive the binary over stdio move to HTTPS with a certificate per run.
- **RD-10** Callers without MCP tools stay where they are until #5141.

## Escalated decisions

On 2026-12-28 the maintainer was asked which he approved: the PostgreSQL plan (#4161), this design, or both. The points below had been put to him in plain words the same day. His answer: *"both as mnemra won't be used until both those and more are available"* (#4127 activity 16132, which lists what it covers).

- **What he accepted is each point as that activity words it.** The details and costs below are this design's own description, not words put to him.
- **Decided by it:** ESC-1, ESC-2, ESC-3, ESC-4, ESC-6, ESC-8, each as recommended; the two risks above the bar; KG-1 to KG-18, as a list of 14; who the design protects against, as described to him; SVC-12's wait for a newer PostgreSQL major; and publishing this Frame in the public repository.
- **Decided the same day by a second answer,** *"yes to all"* (#4127 activity 16257, which holds the three questions): the bar; KG-19; and what mnemra does not defend against, with the two habits ESC-2 depends on.
- **Not covered:** everything under "Open after Frame exit".

**ESC-1 The private keys sit in owner-only files (E9). Decided: A.** The service starts with nobody present, so the machine must hold them.
- *A, chosen.* An explicit opt-in, by name, to certificate keys in owner-only files on both machines. In this design that is the current and the next key. *Cost:* whoever reads one can pose as this service, collect his sessions' credentials and use them. On the Mac that is any program running as him.
- *B, rejected.* The login keychain: no answer for Linux, and much the same exposure.

**ESC-2 How a session reaches 1Password. Decided: A.** Session credentials sit in their own vault, and that vault's read-only key, a service-account token, sits in the Mac's login keychain. Vendor behaviour is from documentation (INHERITED), not tested; PB-3 tests it.

| | A, chosen. Service account, token in the login keychain | B, rejected. His own sign-in | C, rejected. Service account, token kept in 1Password, released at each launch |
|---|---|---|---|
| Prompts | none | each new terminal, and after 10 idle minutes | at least one per launch |
| Connects while 1Password is locked | yes | no | running sessions only |
| Kept outside 1Password | that token | nothing | nothing at rest; the token is in each session's environment |
| A session's own shell can reach | every mnemra credential | **every vault on the account**, up to 12 hours | as A, **or every vault** if the launch shares its approval |
| FL-5 | met | **not met**; approval cannot waive it | met only if the launch does not share its approval; untested |

- *Conditions:* the account is read-only, on a vault of mnemra items only. The shell row holds only if two more hold, and the procedures state both:
  - 1Password's desktop command-line integration is off, or he refuses every prompt he did not start. With it on, a session's shell can raise an ordinary sign-in prompt, and one approval opens every vault (INFERRED).
  - No session is started from a terminal in which he signed in to `op` as himself. Issuing, replacing and first install use their own terminal, closed afterwards.
- *Cost, a change from E4:* a keychain item opens every session credential; sessions connect while 1Password is locked, so locking it does not cut them off; there is a new long-lived secret, which works from any machine until he revokes it. The token is entered as SVC-12 says, and the procedure holds a revoke-and-reissue step; whether 1Password can expire the token was not checked.
- *Limit:* personal and family plans allow about **333 reads a day**; the daily limit is per account and shared with any other use of it. Reading may need the internet (PB-3).
- *Why not B:* it fails FL-5, which approval cannot waive.
- *Why not C:* it is safe only if the token is released where the session cannot share the approval, which nobody has tried. Hooks, subagents and child processes also inherit the token, and one print of the environment puts it in the transcript and at the model provider (INFERRED); A needs a deliberate keychain read.
- *Reopens:* PB-3 fails on A. It then returns to him, with C, after a probe of its own, as the alternative.

**ESC-3 Retire the admin token. Decided: A.** V0 R-0011-c asks for it on destructive commands because a matching OS account alone is not enough.
- *A, chosen.* Retire it; the owner database role is the gate. *Cost:* a written second check goes. Whoever holds that role can change the database directly, so what protects it is who can reach it: SVC-13's rule and test on Linux, **nothing on the Mac** (ESC-8).
- *B, rejected.* Keep it in a separate vault, piped to each command: one more secret, for a check that can be walked around.

**ESC-4 A session name, and the wait after a relaunch. Decided: A.** The random name adds to the shape he confirmed on 2026-12-24; criterion 9 fails without it. Quitting does not free a role: a relaunch can use content at once, but waits for messages and leases up to 10 minutes from the old session's last coordination call.
- *A, chosen.* Accept the wait. *Cost:* felt at each quick relaunch.
- *B, not now.* Add a "leave" action at session end: a change to the coordination spec, and #5141 must exist to call it. *Reopens:* the wait grates once #5141 exists; he is the one who feels it.

**ESC-5 A backup copy off the machine. OPEN.** He was told it is needed before everyday use; the destination will be asked separately. The nightly archives share a disk with the database.
- *A.* He names one destination, encrypted before anything leaves. A Mac system backup can serve if it includes the archives and keeps SVC-12's exclusions. *Cost:* all stored content exists in one more place, and nothing watches that copy's age.
- *B.* Same disk only. *Cost:* losing the disk loses everything. SVC-12's exclusions still apply.
- *Recommendation:* A. **Blocks everyday use**, not the Spec or the build.

**ESC-6 Two departures from the all-Rust default. Decided: both accepted.** The TLS provider is C with a Rust interface and needs a C toolchain. The credential helper is a few lines of shell, until #5141's binary replaces it.
- *Rejected:* `ring`, which is partly C too and lacks SVC-5's post-quantum support; the pure-Rust provider, which is young (INFERRED).

**ESC-8 On the Mac, a session's shell can make itself a credential. Decided: A, until the Linux server replaces the Mac service.** One account runs the service, PostgreSQL and the sessions, so any of them can reach the owner role. V0 R-0117-j item 5‡ says the service must not, and no login setting fixes that within one account.
- *A, chosen.* Accepted as point 4 of the 2026-12-28 question, which activity 16132 records as "accept the Mac session-takeover risk until the server move". Register row `AR-0023`. `init` uses the socket as the owner role. *Cost:* a misled session with a shell can issue credentials, change or delete anything stored, replace the installed program, and edit or delete the logs, so SVC-21's records prove nothing against it. SVC-11 still stops attempts made through mnemra. *Ends:* once a session has written to the server. Until then SVC-16's way back can re-enable the Mac service. It does not carry to the server, where ACTOR-5 is in scope and SVC-13's separation rule applies.
- *B, rejected.* A separate Mac account for the service and PostgreSQL. It would also put the keys, database and backups out of the sessions' reach. It lost on administrator rights at install, a start at boot rather than login, and a change to E5, for one machine and a bounded time.

**ESC-9 Where a session on the Linux server keeps its unlocking token. OPEN: not put to him.** A server without a desktop has no login keychain (INFERRED), and his ruling keeps credentials out of files. **Blocks the first session run on that server**, nothing else.
- *A.* An owner-only file holding only a separate, read-only service account's token, opted in by name. *Cost:* any program under that session account can read it, and it opens **every role's credential in the vault**, not one session's. It works from any machine until revoked, though the credentials work only from allowed addresses, and it spends the shared daily limit. The helper checks the file's owner and mode at every read.
- *B.* No sessions on that machine. *Cost:* less use of the server.
- *Recommendation:* A, when he first wants a session there.

## Open after Frame exit

| Open | What it blocks |
|---|---|
| PB-1 to PB-7, and #5166 (SVC-9) | The Spec's lock |
| ESC-5, the off-machine backup and its destination | Everyday use on the Mac |
| ESC-9, the unlocking token on the Linux server | The first session run on that server |

## Risk profile (resolved)

Touches a trust boundary: listener, authentication, TLS keys, credentials on a network. Warden's security-mode review ran on rounds 1 to 3 and on the change that recorded the 2026-12-28 answers. Warden's confirmation read of the corrections closed every finding. The edits that record the second answer came after it.

## Threat-model scope

**Deployment.** One operator, a home network, his own agent sessions as clients. First on his Mac, answering that Mac only; then on a home Linux server under its own account, answering configured local ranges. Never internet-facing.

- ACTOR-1 — unauthenticated device on the local network — in — home networks hold guest, appliance and possibly compromised devices
- ACTOR-2 — on-path attacker on the local network — in — credentials and context cross the network
- ACTOR-3 — holder of a stolen or leaked credential — in — credentials are used on several machines
- ACTOR-4 — misled agent session, acting through mnemra with its own credential — in — it reads untrusted content and can call every action its credential allows. Its own shell and files are ACTOR-5 on the serving machine, ACTOR-11 on a client
- ACTOR-5 — programs under the operator's account, or any account sessions run under, on the serving machine, a session's own shell included — out on the Mac, in on the Linux server — the Mac's service and sessions share one account — retires, Mac only: runtime isolation from same-user processes, which can read the keys, the unlocking token, the database and backups, use the owner role, edit the logs, and replace the installed copy
- ACTOR-6 — attacker on the internet — out — never internet-facing — retires: none; the router is the boundary, and mnemra does not check it
- ACTOR-7 — OS accounts on the serving machine other than the service's and those in ACTOR-5 — out — single operator — retires: none; TLS, the credential and file modes still apply
- ACTOR-8 — web page in a browser on the network — out — holds no credential, and the certificate name check defeats rebinding — retires: none; the `Origin` check stays because MCP requires it
- ACTOR-9 — root or physical access to the serving machine or database — out — that is the operator — retires: protection of stored data from the machine's owner
- ACTOR-10 — malicious plugin or dependency — out — unchanged by this feature — retires: none; signing and supply-chain gates stand
- ACTOR-11 (new) — a session's shell, or any same-user program, on a client machine that is not the serving machine — out — it is the operator's own account; the Mac becomes such a client after the move — retires: runtime isolation from same-user processes, which can read the unlocking token and edit the trust file
- ACTOR-12 (new) — someone who gets hold of an off-machine backup — in — ESC-5 creates that copy

ACTOR-1 and ACTOR-2 bind from the Linux run on; the Mac service is loopback only.

**Bar.** Above the bar: high/high, high/medium, medium/high. Every other cell is below, low/high included.

Signed actor set: "both as mnemra won't be used until both those and more are available" (2026-12-28, #4127 activity 16132) and "yes to all" (2026-12-28, #4127 activity 16257). The first covered who the design protects against. The second covered what mnemra does not defend against: programs running as him on the Mac or on any machine his sessions run from, and anyone with admin rights or physical access to the machine running mnemra. Both were put to him in plain words. ACTOR-5, ACTOR-9 and ACTOR-11 are this design's record of the second.

Signed bar: "yes to all" (2026-12-28, #4127 activity 16257). Put to him in plain words: a risk needs his own sign-off when it is likely with at least moderate harm, or moderately likely with severe harm; everything else goes on the known-gaps list, unlikely but severe included. The cells above are this design's record of that.

Signed known gaps: "both as mnemra won't be used until both those and more are available" (2026-12-28, #4127 activity 16132), for the 14 from KG-1 to KG-18, offered as a list he did not ask to see; and "yes to all" (2026-12-28, #4127 activity 16257), for KG-19, described to him in plain words.

**Risks above the bar.** Each was put to him as its own point, and **he accepted both on 2026-12-28** (#4127 activity 16132).
- *PROPOSED-1, accepted — `DS-pg-content` T — a misled session writes text that another reads and acts on — ACTOR-4 (ACTOR-3 at low/high) — medium/high.* Sharing context is the product, so this cannot be removed. In place: the role is fixed by the credential (SVC-9), and nothing an agent can call through mnemra manages it (SVC-11). **A reader cannot see who wrote an artifact. The operator can trace a writer only while the log is kept (SVC-21), and on the Mac a session's shell can edit that log (ESC-8).**
- *PROPOSED-2, accepted — `DS-pg-content` I — a misled session reads the whole workspace and sends it out with its own tools — ACTOR-4 (ACTOR-3 at low/high) — medium/high.* Every session sees everything (non-goal 3), and stored content may hold secrets. The record shows that a read happened, not which artifact was read (SVC-21).

## Floor check

Read against the five items in the `threat-modeling` skill, puck 0.7.57, whose wording is provisional. Re-run 2026-12-28 on his answers: FL-1 and FL-5 change from not met to met.

- FL-1 Secrets at rest: met by design. He opted in, by name, to certificate keys in owner-only files on both machines (ESC-1 A); each file is owner-only and checked at every read (RD-3). The rest needs no opt-in: the vault holds session credentials, the login keychain holds the token that unlocks it, the server holds hashes, the Mac database has no password, and the token file goes with the admin token (ESC-3, RD-6). **The opt-in covers those keys only.** Two later ones need their own, where they arise: ESC-9's file, and a Linux database password (SVC-13).
- FL-2 Once read ("never goes to disk, argv or logs"): met by design in the service. **The client's own logs are unproven until PB-3**; a leak there blocks the Spec.
- FL-3 Redaction and failure: met by design. The credential type cannot be printed (SVC-21), and a credential failure is refused in words and recorded (SVC-7, SVC-8).
- FL-4 Secret detection: met on this wording: "A secret check runs before egress, on each egress path the deployment uses; the paths not covered are named; … `not met` if no path is covered, or if there is no egress path and no pre-commit check." This counts the repository push as an egress path of this work, and it is covered: GitHub push protection is enabled (INHERITED, measured by Puck 2026-12-24). **Paths not covered:** tool results, logs, backups, the move export, the off-machine copy. **Remaining gaps:** a mnemra credential is random with no recognisable shape, so no scanner detects one even on the push path (INFERRED); and there is no local pre-commit check.
- FL-5 Store isolation: met, on this reading: the dedicated vault and service account are required of the store that holds the session credentials, and ESC-2 A gives them. The token that unlocks that vault sits in the login keychain, a store FL-1 allows by name and one that has no service accounts. This reads the floor's text; it is not a waiver, which FL-5 does not allow. It holds if PB-3 shows the account refused a second vault, and while ESC-2's two conditions are kept. Those are habits mnemra cannot check. He was told so, and that programs running as him could read the token, and accepted both (#4127 activity 16257).

## Known gaps

**All 15 are accepted** (2026-12-28; the signed line is under "Threat-model scope").

Warden's list, with KG-18 added. KG-4 became PROPOSED-2. KG-13, KG-16 and KG-17 are closed by SVC-4's verified channel, SVC-21's fields and SVC-12's exclusions.

- KG-1 — `P-listener` D — a device holds the 256 slots, and keeps them by reconnecting — ACTOR-1 — low/medium — home network; refusals name the peer
- KG-2 — `P-authentication` S — a stolen session credential works until revoked, from any allowed address — ACTOR-3 — low/high — no expiry (non-goal 11); revocation is immediate
- KG-3 — `DS-credential-vault` I — a session's shell reads another role's credential and acts as it — ACTOR-5 on the server, ACTOR-11 on a client — medium/medium — roles separate honest sessions
- KG-5 — `P-core` E — a subagent acts with its parent's leases and messages — ACTOR-4 — medium/low — same headers; stated and tested
- KG-6 — `P-listener` I — an unchecked device learns the port is open and whether the service is ready — ACTOR-1 — medium/low — no reason or version given
- KG-7 — `DS-client-trust` T — editing a client's trust file, or its switch that disables certificate checks, defeats the server check — ACTOR-5 on the server, ACTOR-11 on a client — low/high — the service cannot see client configuration
- KG-8 — `P-authentication` D — random well-formed values force database lookups — ACTOR-1 — low/medium — no rate limit (non-goal 11)
- KG-9 — `DF-mcp-https` D — an on-path device drops or resets connections — ACTOR-2 — low/medium — sessions fail visibly
- KG-10 — `DS-pg-content` D — a credential holder fills the store; `poll` and `claim list` answers are unbounded — ACTOR-3, ACTOR-4 — low/medium — CW's stated non-bound
- KG-11 — `DS-tls-key` I — stolen current and next keys stay trusted until every client file is edited — ACTOR-2 — low/high — a directly trusted certificate cannot be revoked
- KG-12 — `P-core` D — leases of a revoked or misled session last until expiry — ACTOR-3, ACTOR-4 — low/medium — bounded by lease duration
- KG-14 — `DS-logs` D — one device using many addresses defeats repeat counting and fills the log; a session or a stolen credential rolls it by making calls; either shortens how far back a writer can be traced — ACTOR-1, ACTOR-3, ACTOR-4 — low/medium — the log is bounded
- KG-15 — `P-mcp-adapter` D — 32 requests of 16 MiB held at once — ACTOR-3, ACTOR-4 — low/low — bounded by SVC-17
- KG-18 — `P-core` T — a dropped connection makes a stored write look failed, so sending it again stores it twice — ACTOR-2 — low/medium — a crash, the 10 s drain and the 60 s request bound do the same with no attacker; duplicate detection belongs to `P-MCPWriteSemantics` (SVC-18)
- KG-19 — `P-core` D — one credential's parallel calls take the database connections, plugin slots and request slots, so other sessions' calls fail visibly until it stops or is revoked; a session whose coordination write fails stops (CW R-0074-a) and has to be restarted — ACTOR-3, ACTOR-4 — medium/medium — a limit was cut ("Cut in review"); if #5157 is real, flooding makes a lost write more likely

## Accepted and deferred risks

Accepted by the maintainer 2026-12-28 (#4127 activity 16132). None is deferred.

- `AR-0021` — PROPOSED-1: a misled session writes text that another session reads and acts on.
- `AR-0022` — PROPOSED-2: a misled session reads the whole workspace and sends it out.
- `AR-0023` — ESC-8: on the Mac, a session's shell can take over the service. Ends once a session has written to the server. Not rated, because ACTOR-5 is out of scope there.

The rows are in `docs/src/architecture/overview.md`, "Accepted risks". `AR-0020` is used by a draft that has not landed (#4444).

## Records to amend

The intake's search, without `docs/_published/`, matches 61 files besides this feature's two. Lines were sampled and reviewers found records it misses, so **this list is not proven complete**; the amendment task reads every hit and checks each decision against V0, SR and CW. · = already on the intake's list.

| Record | What changes |
|---|---|
| V0, login and roles | R-0004-h·, R-0005-f·, R-0006-b, R-0008· (-c, -e, -f, -g), R-0009-a, -c·, -d, -e, -f, R-0011-c·, -d·, R-0013-e, R-0014-d, R-0015-d, -e, R-0117-c, R-0118-d |
| V0, transport and running | R-0004-a and R-0020-g (note: SVC-21's separate record), R-0004-g (HS-6), R-0010-a·, -c·, -e·, -g, R-0116-h·, R-0117-j, R-0118-b, -f (certificate fields, new metrics), -h·, -k·, -l·, R-0119-b (note), R-0120-g, R-0121-a·, -c·; API Contract transport, token and `host_not_ready` rows·; stdio scenarios·; Out of Scope (streamable HTTP, non-loopback listener) |
| SR | R-0022-a·, -c·, HTTP non-goal·, transport line· |
| CW | R-0063-a, -b·, R-0064-b, -c·, -e·, R-0072-a, -c·, R-0073-b, R-0074-a, -b; API Contract; Out of Scope (push, offline) |
| ADRs, substance | P-0006, P-0008·, P-0009, P-0010· (AE5, AE9), P-0012·, P-0022·, P-0027, P-0032 (new) |
| ADRs, one-line pointer | P-0004, P-0005, P-0013· (one citation only), P-0014, P-0015, P-0021, P-0024, P-0026, P-0028, P-0029; `placeholder-resolution.md`; the ADR `README.md` |
| Other specs | Retrieval cluster and reporting engine (stdio wording, `admin` acts); ingestion (`admin` commands) |
| Product and architecture | `docs/src/intent/mnemra-core.md`·; `docs/src/intent/mnemra-core-frame.md`·; `docs/src/architecture/overview.md`· (constraints, diagram, boundaries, threat rows, R-0003, REST note) |
| Reader-facing | `README.md`·; a new operating procedure; `CLAUDE.md` |
| Not amended | Closed intakes and Frames of other features, verify verdicts, matches that mean something else |

## Intent self-report

**Reading of the job.** The test is the move: a session changes its address, credential and trust, and nothing else.

**Strain, by criterion.**
- *5:* on the Mac a session's credential cannot issue another, but its shell can (ESC-8).
- *6:* an outside peer gets no bytes, yet the operating system completes the connection. Silence there needs the server's firewall (#5131).
- *7 on the Mac:* not observable until #5164 adds the PostgreSQL major (SVC-12).
- *7 on Linux, and 10:* not observable until the server is rebuilt. E7's visible warning has no Linux route yet (SVC-13).
- *8:* KG-18. *9:* rests on ESC-4 A. *12:* open for sessions on the Linux server until ESC-9.
- *11:* renewal ends no session under a year old. Replacing a stolen key ends them all.

**Gaps in the intake, reported and not edited.** Its trip-wire list omits three items (SVC-18) and its record list those without · above. **Order of work:** the Spec pins a commit that contains #5145 and #5166. The build waits for #4161, which delivers every ‡ item. The first install on the Mac also waits for #5164. Before everyday use there: ESC-5 answered and its copy running if he chooses one, one tested restore and one test notification. Before the move to the Linux server: #5131's check approved, #2167 answered and its notification route working (SVC-13, SVC-16); before everyday use there, also SVC-13's separation test.

## Dismissed review flags

None. Every finding from rounds 1 to 3 became a fix, a cut or an escalation, except one withdrawn by its reviewer: FL-4, reported as a blocker on superseded floor wording and recorded above against the current text.

## Carried review findings (decomposer override)

None.
