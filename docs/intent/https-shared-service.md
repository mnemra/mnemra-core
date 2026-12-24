---
spec_type: code
frame_relevant: true
---

# Intake: One shared mnemra service over HTTPS

**Date:** 2026-12-24
**Status:** locked (maintainer approved at the intake gate, 2026-12-24, #4127 activity 15914)
**Consumer:** mixed: agent sessions that use mnemra, the operator who runs it, and the agents that build it
**Kind:** server (long-running network service)
**Task:** #4127

Short names: V0 = `docs/specs/2026-05-24-mnemra-core-v0-substrate.md`; SR = `docs/specs/2026-06-30-signing-to-runnable.md`; CW = `docs/specs/2026-07-06-coordination-wedge.md`.

## Read-back

Quoted lines are the maintainer's words. Lines marked **[P]** began as Puck's reading or addition; the maintainer approved this document at the intake gate on 2026-12-24. The security section is a draft that he signs at Frame exit.

- **Job.** "change the model so its acts like remote even when local. I have multiple sessions running always" (2026-10-19).
- **Kind.** A server, not a program each session starts.
- **Transport.** "i want it simple single path so always https over TLS" (2026-10-19); "make it an https version only even local." (2026-12-24)
- **Earliest real run.** His Mac first, then his home Linux server (2026-12-24, his order; machine name withheld because this file is public).
- **Reach.** "local network only" (2026-12-24).
- **End state [P].** One service at a time. The Linux service replaces the Mac service, and what was stored on the Mac moves with it. While the service is on the Mac, only that Mac uses it.
- **Attended [P].** No. It starts with the machine and recovers from a crash unattended. On the Mac, "starts with the machine" means once the operator has logged in.
- **What stays [P].** Plugins and their signed grants, a credential check on every request, the move to operator-run PostgreSQL (#4161), and the owner-only health socket.
- **Who could attack it [P].** Other devices on the local network, someone holding a stolen credential, and an agent session misled by content it read. Not, on the Mac: other programs running as the same user. On the Linux server those are in scope, and the service gets its own account (constraint 12). The separate account is his ruling (2026-12-24); leaving same-user programs out on the Mac is Puck's proposal. See the draft actor set.
- **Outside systems.** Claude Code as the MCP client, and a small client command for callers without MCP tools. The official MCP Rust SDK, already in use, is the server side.
- **Promise words [P].**
  - *HTTPS only:* an MCP client can reach the service over HTTPS and no other way. The shipped binary has no plain-HTTP network listener and no stdio transport.
  - *Always running:* after a reboot or a crash, a tool call succeeds with nobody acting beyond logging in on the Mac.
  - *Same local and remote:* pointing a session at another machine changes its address, credential and certificate trust, and nothing else.
  - *Local network only:* the service answers only peers in the address ranges the operator configured, which default to the same machine. Router forwarding, tunnels, VPNs and proxies are the operator's, and the service cannot detect them.

## JTBD

Several agent sessions work at once, and later from more than one machine. Today each session starts its own mnemra host, so there is no single running service for them to share, and no way to reach mnemra from another machine. The operator needs every session to read and write the same context, wherever the session runs, without starting or tending mnemra per session.

## Non-goals

1. Reach from the internet, or a supported way to reach the service from away, a VPN included **[P]**.
2. Choosing which mnemra features "usable v0" contains (#4585).
3. More than one human user, the four-level tenancy work (#4278), or hiding one session's content from another. All sessions share one workspace.
4. Packaging and installers (#4019), beyond what the two real runs need.
5. Changing PostgreSQL's connection rules, set by P-0026.
6. A separate plain HTTPS API, for now. Revisit if a client appears that cannot reasonably speak MCP, such as a web front end.
7. High availability: one instance, with a short outage on restart accepted.
8. Keeping stdio as a fallback, debugging or test transport in the shipped binary.
9. Serving other machines from the Mac.
10. Running the Mac and Linux services side by side, or keeping two stores in step.
11. OAuth **[P]**; see the deviation below. Automatic token expiry, certificate revocation lists, and rate limiting or lockout on authentication **[P]**.

**Deviation from a standard: OAuth.** The MCP specification (Authorization; revision 2025-11-25, and per #5125 unchanged on this point in 2026-07-28) makes authorization optional, and says HTTP-based implementations SHOULD conform to its OAuth-based scheme. This service uses credentials the operator issues instead, carried in the `Authorization: Bearer` header the specification requires. Reason: one operator issues every credential, so an authorization server would be one more service to run and secure, with no second party to delegate to. Revisit when a second person uses the service or it is reachable beyond the local network.

## Success criteria

"A real session" means Claude Code itself, not a test client.

1. **Shared.** Two real sessions connected at once use one host process; what one writes, the other reads on its next call.
2. **HTTPS only.** On one run: a tool call over HTTPS succeeds, a plain-HTTP request to the same port gets no MCP response, a host started with a pipe on stdin serves nothing over it, and the MCP port is the only TCP port the service process listens on.
3. **Verified server.** With the documented client setup, a real session connects when it trusts the certificate issuer, and refuses when it does not or when the name is wrong. That setup never disables certificate checking.
4. **Authenticated callers.** A real session's tool call succeeds with a valid credential and fails on its next request after the operator revokes it, with no service restart. With a missing, wrong or revoked credential, every MCP request, `tools/list` and `tools/call` included, gets a refusal and nothing more, also while the service is not ready.
5. **Operator-managed credentials.** The operator can issue a credential with a role, list credentials, and revoke one, without any agent-facing verb doing so, and no credential a session holds can issue, list or revoke one.
6. **Local network only.** By default the service accepts connections from the same machine only. Serving other machines takes an explicit setting of allowed address ranges, and a peer outside them gets no response.
7. **Unattended.** After a machine restart, and after the host process is killed, a tool call succeeds with no human action beyond logging in on the Mac, and returns what was written before. PostgreSQL starting unattended is part of this. Observed on macOS and on Linux.
8. **Sessions survive a restart.** A real session open across a service restart completes its next call once the service is back, without being restarted, and reads what it wrote before.
9. **Sessions are distinct.** Two concurrent real sessions attach under two coordination roles, and neither can release the other's lease or take the other's messages. A second session declaring a role that is already attached is refused. Whether a subagent counts as its parent session is stated and tested.
10. **Move.** Every stored record, coordination state included, reads back from the Linux service equal to a read taken on the Mac before the move, and the Mac service is then off. No credential issued by the Mac service works on the Linux service. The exported data is readable by the operator only and is removed after the move. A session follows by changing only its address, credential and certificate trust.
11. **Renewal.** The operator renews the certificate, and replaces a credential, by a written procedure. Certificate renewal does not end open sessions, and the service's own records warn of expiry at least 14 days ahead.
12. **Connecting.** A new session or machine is connected by following the written procedure alone.
13. **Diagnosable.** When a session cannot connect, the service's own records show why: refused peer, bad credential, certificate expired, or not ready. No record holds a credential, checked with a seeded one at the most verbose logging level.

## Hard constraints

1. Every connection from an MCP client uses HTTPS with TLS, localhost included.
2. One long-running host serves every session.
3. Every request is checked for a credential before any MCP method is answered. The credential travels in an HTTP header, never in a tool argument, in MCP `_meta`, in a URL or in the model's context. An MCP session id is never a credential. This amends V0 R-0010-c: today's host reads it from `_meta`, which Claude Code is not known to be able to set.
4. Control-plane operations stay off the agent-facing surface (V0 R-0010-g).
5. macOS on Apple silicon and Linux on x86_64.
6. **Real sessions wait for durable storage [P].** No everyday session uses the service until context survives a restart. Today's host deletes its data on exit (#3565); #4161 fixes that, goes ahead as planned, and does not wait for this feature or for #5125.
7. Every limit, refusal and stop rule now attached to the stdio transport holds on HTTPS or is retired by name: the incoming size cap, the parse-error reply, the initialize gate, and drain on stop.
8. The private key of any certificate authority the clients are told to trust is not readable by the service or by agent sessions, or that authority cannot vouch for other sites. Trusting it may otherwise let its holder impersonate any site to a session. This holds on both machines.
9. The service's private keys and credentials are readable by the service's account only, are checked at start, and load with nobody present. On the Mac that account is also the sessions' account, so this protects against other accounts only.
10. The health surface stays the owner-only socket, with no network probe listener. P-0032 records that, closing the deferral at P-0010 AE5.
11. **Latest MCP revision only.** Maintainer, 2026-12-24: "use the latest mcp version, since mnemra isn't used there are no clients using the old way." That is 2026-07-28 today, and a client asking for an older revision is refused. P-0012 and V0 R-0010-a target older revisions and call this one a draft, so both need amending.
12. **Own account on the Linux server.** Maintainer, 2026-12-24: "when we put it on [the Linux server] it will be its own account". There the service runs under an account no agent session runs as, and runs only files those accounts cannot write. From a session's account, reading the service's keys and database password is refused, and so is writing its binary, plugins and service definition. A session account that can become root defeats this.
13. Before a caller is authenticated, the size and duration of what it can send are bounded.
14. The client's credential is stored outside any file a repository carries, readable by its user only, and the connecting procedure (criterion 12) sets that up. The client command reads the credential from that store itself, never from an argument or environment variable, prints it at no logging level, and has no option that skips the certificate check.
15. **Server standard first.** Maintainer, 2026-12-24: before it goes on the Linux server "it should follow standard server rules", meaning "a standard in the world that people use". The service does not run there until the server and the service have been checked, item by item, against the published standard he picks from research #5131. The standard is the starting point; each item not followed is recorded with its reason and what it protects against, and he approves the departures. The Mac run does not wait for it.
16. **One way in, two kinds of caller.** Maintainer, 2026-12-24: "option 2 for now", meaning MCP plus a small client command. Wording for the product brief, approved by him at the intake gate: "Clients reach mnemra one way: MCP over HTTPS, in the latest released version. Agents can use it as tools. Hooks, scripts and agents without MCP tools use a small client command that calls the same address. Login, permissions and the core operations do not depend on MCP. Managing the server is separate and stays local." It replaces the "MCP-native" constraint in `docs/src/intent/mnemra-core.md` and `docs/src/intent/mnemra-core-frame.md`. The command is built as its own task, #5141, and is not part of accepting this feature **[P]**. #5141 blocks moving any hook, script or agent without MCP tools to mnemra; #4585 decides what moves.

**Records this changes.** Locked records change by recorded amendment. Known today, and completed by the Frame with `grep -rniE 'stdio|stdin|streamable|token|credential'` over `docs/` and `README.md`:

- V0: R-0004-h; R-0005-f; R-0008; R-0009-c; R-0010-a, -c, -e; R-0011-c, -d; R-0116-h; R-0118-h, -k, -l; R-0121-a, -c; the API Contract's transport and token lines; the stdio scenarios.
- SR: R-0022-a, -c, its non-goal on HTTP transport, and the transport line.
- CW: R-0063-b, R-0064-c, R-0064-e.
- ADRs: P-0008, P-0010 (AE5, AE9), P-0012, P-0013, P-0022.
- `docs/src/intent/mnemra-core.md`, `docs/src/intent/mnemra-core-frame.md`, `docs/src/architecture/overview.md` (accepted risk R-0003 included), `README.md`.

**Trip-wires this fires.** Each gets a disposition in the Frame: the microVM appliance posture (brief, core Frame, V0 R-0010-e), the REST surface (overview), push transport (CW R-0072-c), retirement of accepted risk R-0003 (overview), and signing custody for a deployment beyond the single instance (P-0005). One service at a time is why the last may not fire.

## Evidence

- The maintainer runs several sessions at once every day and was not aware each would need its own host (2026-10-19, #4018 activity 7787).
- Read in the code at `bd14bb6`: the host takes the token only from `_meta.token`; no production code creates, lists or revokes a token; and coordination uses the token id as the session id, so sessions sharing a token are one principal or are refused.
- Measured 2026-12-24, Claude Code 2.1.358 against a throwaway TLS server (#4127 activity 15757): a private certificate authority works through one setting; an untrusted issuer or a wrong host name is refused; a client certificate can be presented; a token can come from a header or a helper command; a scripted session reconnects after a server restart; one client setting disables certificate checking, which the service cannot see. Not measured: interactive sessions, subagents, the project's own SDK as the server.
- Same probe: two sessions send identical client details, and a protocol session id is not an authenticated identity. Criterion 9 therefore needs an identity mnemra or the session's launcher supplies.

**Questions for the Frame** (research #5138; recommendations there are not rulings): who ships the client command; and what identifies a session. Coordination allows one live attachment per role, so a hook polling with its own credential could lock out the session it serves. The research recommends one credential per role plus a read that does not attach, after a probe of what Claude Code passes to its credential helper.

## Risk profile

Touches a trust boundary: a network listener, authentication, TLS keys, and credentials that now cross a network. Warden's security-mode review is required at the Frame.

## Security implications (draft scope)

**Trigger surfaces:** network listener, authentication and authorization, secrets (bearer tokens, TLS keys), stored context that may hold sensitive data. Multi-tenancy does not apply (one operator, one workspace assumed).

### Deployment

One operator on a home local network. The service runs on a Mac first, serving that Mac only, then on a home Linux server, which serves the local network and replaces the Mac service. Clients are the operator's own agent sessions. It is never internet-facing in v0.

### Draft actor set

ACTOR-4 and ACTOR-5 overlap: a misled session with a shell is also a same-user program. ACTOR-4 is in for what it does through mnemra, and, on the Mac, out for what its own shell and files reach. On the Linux server constraint 12 keeps sessions away from its keys and database password. On the Mac that exposure remains, and the maintainer signs or refuses it at Frame exit. It does not include a certificate authority key: constraint 8 holds on both machines.

| Actor | In/out | Reason | Layer retired (out only) |
|---|---|---|---|
| ACTOR-1 unauthenticated device on the local network | in | a home network also holds guest, appliance and possibly compromised devices | |
| ACTOR-2 on-path attacker on the local network (spoofs or intercepts) | in | credentials and context now cross the network | |
| ACTOR-3 holder of a stolen or leaked credential | in | credentials now live in client configuration on several machines | |
| ACTOR-4 misled agent session, acting through mnemra with its own credential | in | it reads untrusted content and can call every verb its credential allows | |
| ACTOR-5 programs running under the operator's account, or any account agent sessions run under, on the serving machine, including a misled session's own shell and file access **[P]** | out on the Mac; in on the Linux server | on the Mac the service and the sessions share one account; the server is a long-running network service holding its own keys | Mac only: runtime isolation from same-user processes, which can read client credentials, the server key and the database password |
| ACTOR-6 attacker on the internet | out | never internet-facing in v0 | none in the service; the boundary is the operator's router, which mnemra does not verify |
| ACTOR-7 operating-system accounts on the serving machine other than the service's and those in ACTOR-5 | out | single operator | none; TLS and the credential still apply to them |
| ACTOR-8 web page in a browser on a device in the network | out | holds no mnemra credential; the certificate name check defeats DNS rebinding | none; the MCP specification's `Origin` check still applies |
| ACTOR-9 root or physical access to the serving machine or database | out | that is the operator (compare AR-0013) | protection of stored data against the machine's owner |
| ACTOR-10 malicious plugin or dependency | out of this intake | unchanged by it | none; signing and supply-chain gates stand |

### Assets

| Asset | Impact if compromised |
|---|---|
| Stored context: what agents wrote (may include secrets or personal data they read) | high for disclosure; high for tampering, because other sessions act on it |
| Bearer credentials | high: full read and write of the workspace |
| Certificate authority signing key, if a private CA is used | high: clients that trust it accept it for any name, not only mnemra |
| TLS server private key | high: allows impersonating the service and collecting credentials |
| Database credential and plugin signing chain (unchanged by this intake) | high |
| Coordination state: messages, leases, audit | medium |
| Availability of the one service | medium: every session depends on it; a short outage is accepted |
| Logs | medium: must hold no credential or content |

### Items for Architecture Threat Modeling

- Deployment, actor set and assets: as above. The Frame fixes them and they are signed at Frame exit.
- Surfaces: the TLS listener (pre-auth and post-auth); credential issue, storage and revocation; TLS and CA key custody; client trust configuration; session identity and coordination attachment; stored content and messages as a channel between sessions, including a hook that puts stored content into a session at its start; logs; the owner-only health socket (unchanged).
- Trust boundaries to draw: local network to listener; client machine to its trust store and credential store; service to its key files; one session to another through the shared store; service to database (P-0026, unchanged); host to plugin sandbox (unchanged).
- Quality attributes, proposed order: integrity of stored context and attribution; confidentiality of credentials and keys; availability.
- Writer identity: whether it is authenticated or self-declared, whether a reader can tell who wrote stored content and messages, and where that record is kept.
- MCP requires `Origin` validation on Streamable HTTP servers. It is specification conformance, so include it.

## Consultations

- 2026-12-24, client capability: documentation read plus a measured probe (#4127 activities 15747 and 15757).
- 2026-12-24, research #5125, whether MCP is being displaced: constraints 11 and 16. Warden reviewed it (#4127 activity 15860).
- 2026-12-24, research #5138, how Puck will use mnemra: constraint 16 and the questions for the Frame.
- 2026-12-24, Warden, security implications: incorporated above and in criteria 3 to 6, 10, 11 and 13 and constraints 3, 8 to 10 and 12 to 14.

## Dismissed review flags

- Cerberus M1 (core independent of MCP as a success criterion): accepted, so the criterion is cut. Constraint 16 carries it now, in wording the maintainer approved at the intake gate.
- Attribution of each write as its own criterion (r1 criterion 8): cut as unrequested. Criterion 9 carries the need underneath it. Whether a reader can tell who wrote stored content stays a security item for the Frame.
