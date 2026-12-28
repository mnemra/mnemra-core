//! The instance check: V0 R-0117 as a pure decision over [`InstanceFacts`]
//! (R-0118-a), the readiness status code (R-0118-f, R-0119-g) and the CI
//! keys-and-reconciliation functions (R-0120-c (7)).
//!
//! Nothing here opens a connection or reads a clock: a caller supplies the
//! facts, the supported-major table and the ages.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::storage::postgres::connection_url::Reason;

#[cfg(test)]
mod tests;

// --- supported table -------------------------------------------------------

/// One supported major and its floor as a `server_version_num`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajorFloor {
    pub major: u32,
    pub floor: u32,
}

/// A pgvector version, ordered numerically component by component.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PgvectorVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl fmt::Display for PgvectorVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The supported majors with their floors, and the one pgvector floor
/// (R-0117-a (2), R-0117-b (2)).
#[derive(Clone, Copy, Debug)]
pub struct SupportTable {
    pub majors: &'static [MajorFloor],
    pub pgvector_floor: PgvectorVersion,
}

// --- facts -----------------------------------------------------------------

/// Why a read produced no value. Closed, so driver text cannot reach a
/// readiness body or a log through it (R-0004-h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The check ran out of time before this value was read (R-0118-a).
    Deadline,
    /// The read was denied or failed; the text is a fixed error class.
    Failed(&'static str),
}

/// One value the probe asked the server for.
pub type Read<T> = Result<T, ReadError>;

/// Attributes of the role the session is running as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoleAttributes {
    pub superuser: bool,
    pub bypassrls: bool,
    pub createrole: bool,
    pub createdb: bool,
    pub replication: bool,
}

/// How the session reached the server.
#[derive(Clone, Debug)]
pub enum Transport {
    /// `ssl` is the backend's own `pg_stat_ssl` row; `verify_full` is whether
    /// the parsed options require `sslmode = verify-full` (R-0119-d).
    Tcp { ssl: Read<bool>, verify_full: bool },
    /// A unix socket whose peer passed the check before the first byte.
    Socket,
}

/// Why there is no session to read from.
#[derive(Clone, Debug)]
pub enum ConnectFailure {
    Unreachable {
        detail: &'static str,
    },
    AuthFailed {
        detail: &'static str,
    },
    ConnectDenied {
        detail: &'static str,
    },
    /// The socket peer check refused; no byte was sent.
    PeerRefused {
        reason: &'static str,
    },
}

/// One manifest table as the catalog holds it.
#[derive(Clone, Debug)]
pub struct RlsTable {
    pub schema: String,
    pub name: String,
    pub enabled: bool,
    pub forced: bool,
}

/// What the probe read over an open session, as the serving role.
#[derive(Clone, Debug)]
pub struct Session {
    pub transport: Transport,
    pub session_user: Read<String>,
    pub current_user: Read<String>,
    pub server_version_num: Read<u32>,
    /// `extversion` of `vector`; `None` when the extension is not installed.
    pub pgvector_version: Read<Option<String>>,
    pub role_attributes: Read<RoleAttributes>,
    /// Relations in the mnemra schema that the current role owns.
    pub owned_relations: Read<Vec<String>>,
    /// Every other role the current role is a member of, directly or not.
    pub memberships: Read<Vec<String>>,
    /// Owner of the mnemra schema; `None` when the schema does not exist.
    pub schema_owner: Read<Option<String>>,
    /// Non-system schemas the current role holds `CREATE` on.
    pub create_schemas: Read<Vec<String>>,
    pub database_create: Read<bool>,
    pub fsync: Read<String>,
    pub full_page_writes: Read<String>,
    pub synchronous_commit: Read<String>,
    pub data_sync_retry: Read<String>,
    /// The manifest tables the catalog holds.
    pub rls_tables: Read<Vec<RlsTable>>,
    /// `(schema, name)` of every mnemra-schema table with the tenant column.
    pub tenant_tables: Read<Vec<(String, String)>>,
    pub server_encoding: Read<String>,
    pub password_encryption: Read<String>,
    pub log_parameter_max_length: Read<String>,
    pub log_parameter_max_length_on_error: Read<String>,
    /// Applied migration versions; `None` when there is no migrations table.
    pub applied_migrations: Read<Option<Vec<u32>>>,
}

/// Everything one check run observed.
#[derive(Clone, Debug)]
pub struct InstanceFacts {
    pub connection: Result<Session, ConnectFailure>,
}

/// What the facts are judged against.
#[derive(Clone, Copy, Debug)]
pub struct Requirements<'a> {
    pub support: &'a SupportTable,
    /// The user name in the configured URL: the role the session must have
    /// logged in as.
    pub serving_role: &'a str,
    /// The role that must own the mnemra schema.
    pub owner_role: &'a str,
    /// The migration versions the binary carries.
    pub migrations: &'a [u32],
    /// `(schema, name)` of every table that must have forced RLS.
    pub rls_manifest: &'a [(&'a str, &'a str)],
}

/// The schema every mnemra relation lives in.
const SCHEMA: &str = "mnemra";

/// The deadline one whole check runs under (R-0118-a).
pub const CHECK_DEADLINE: Duration = Duration::from_secs(10);

/// The longest interval between two checks (R-0118-c, `auth_failed`).
pub const BACKOFF_CAP: Duration = Duration::from_secs(300);

/// Tables that must have forced RLS. Empty until the policies land.
pub const RLS_MANIFEST: &[(&str, &str)] = &[];

// --- results ---------------------------------------------------------------

/// The checked clauses. R-0117-j is not checked and has no variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clause {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    K,
    L,
    /// The report-role presence check (R-0013-e). `decide` does not emit it, and
    /// its id is provisional: the spec gives none (#5168).
    ReportRole,
}

impl Clause {
    /// The hard R-0117 clauses, in the order of the spec's table.
    pub const R0117: [Clause; 11] = [
        Clause::A,
        Clause::B,
        Clause::C,
        Clause::D,
        Clause::E,
        Clause::F,
        Clause::G,
        Clause::H,
        Clause::I,
        Clause::K,
        Clause::L,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Clause::A => "R-0117-a",
            Clause::B => "R-0117-b",
            Clause::C => "R-0117-c",
            Clause::D => "R-0117-d",
            Clause::E => "R-0117-e",
            Clause::F => "R-0117-f",
            Clause::G => "R-0117-g",
            Clause::H => "R-0117-h",
            Clause::I => "R-0117-i",
            Clause::K => "R-0117-k",
            Clause::L => "R-0117-l",
            Clause::ReportRole => "R-0013-e",
        }
    }

    /// The two checks R-0118-f lets report `not_applicable`.
    pub fn may_be_not_applicable(self) -> bool {
        matches!(self, Clause::E | Clause::ReportRole)
    }
}

/// Why a clause is unmet.
///
/// Role, table and schema names and setting values are the server's own text,
/// carried unescaped, as is the text in an unreadable pgvector version's error:
/// whatever prints them escapes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnmetReason {
    PgVersionUnsupported {
        found: u32,
        supported: Vec<MajorFloor>,
        minor_floor: Option<u32>,
    },
    PgvectorMissing,
    PgvectorVersionUnsupported {
        found: PgvectorVersion,
        floor: PgvectorVersion,
    },
    RoleSessionMismatch {
        session_user: String,
        current_user: String,
    },
    RoleOverprivileged {
        attribute: &'static str,
    },
    RoleOwnsRelation {
        table: String,
    },
    RoleMembership {
        role: String,
    },
    RoleSchemaCreate {
        schema: String,
    },
    RoleDatabaseCreate,
    SchemaOwnerMismatch {
        schema: String,
        owner: String,
    },
    DurabilityOff {
        setting: &'static str,
        value: String,
    },
    RlsNotForced {
        table: String,
    },
    RlsManifestMismatch {
        missing: Vec<String>,
        extra: Vec<String>,
    },
    TransportUnencrypted,
    TransportUnauthenticated {
        reason: &'static str,
    },
    EncodingUnsupported {
        found: String,
    },
    SchemaMissing,
    SchemaPendingMigrations {
        count: usize,
    },
    SchemaNewerThanBinary {
        found: u32,
        expected: u32,
    },
    Unreachable {
        detail: &'static str,
    },
    AuthFailed {
        detail: &'static str,
    },
    ConnectDenied {
        detail: &'static str,
    },
    PasswordEncryptionWeak {
        found: String,
    },
    ParameterLoggingOn {
        setting: &'static str,
        value: String,
    },
    UnexpectedNotApplicable,
}

impl UnmetReason {
    /// The spec's name for this reason.
    pub fn code(&self) -> &'static str {
        match self {
            Self::PgVersionUnsupported { .. } => "pg_version_unsupported",
            Self::PgvectorMissing => "pgvector_missing",
            Self::PgvectorVersionUnsupported { .. } => "pgvector_version_unsupported",
            Self::RoleSessionMismatch { .. } => "role_session_mismatch",
            Self::RoleOverprivileged { .. } => "role_overprivileged",
            Self::RoleOwnsRelation { .. } => "role_owns_relation",
            Self::RoleMembership { .. } => "role_membership",
            Self::RoleSchemaCreate { .. } => "role_schema_create",
            Self::RoleDatabaseCreate => "role_database_create",
            Self::SchemaOwnerMismatch { .. } => "schema_owner_mismatch",
            Self::DurabilityOff { .. } => "durability_off",
            Self::RlsNotForced { .. } => "rls_not_forced",
            Self::RlsManifestMismatch { .. } => "rls_manifest_mismatch",
            Self::TransportUnencrypted => "transport_unencrypted",
            Self::TransportUnauthenticated { .. } => "transport_unauthenticated",
            Self::EncodingUnsupported { .. } => "encoding_unsupported",
            Self::SchemaMissing => "schema_missing",
            Self::SchemaPendingMigrations { .. } => "schema_pending_migrations",
            Self::SchemaNewerThanBinary { .. } => "schema_newer_than_binary",
            Self::Unreachable { .. } => "unreachable",
            Self::AuthFailed { .. } => "auth_failed",
            Self::ConnectDenied { .. } => "connect_denied",
            Self::PasswordEncryptionWeak { .. } => "password_encryption_weak",
            Self::ParameterLoggingOn { .. } => "parameter_logging_on",
            Self::UnexpectedNotApplicable => "unexpected_not_applicable",
        }
    }

    /// The operator's next step, where the spec states one.
    pub fn guidance(&self) -> Option<&'static str> {
        match self {
            Self::PgvectorMissing => Some(
                "the operator runs CREATE EXTENSION vector in the configured database; \
                 mnemra does not",
            ),
            Self::SchemaMissing => Some("run mnemra init"),
            Self::SchemaPendingMigrations { .. } => {
                Some("run mnemra init --dry-run, then mnemra init")
            }
            Self::SchemaNewerThanBinary { .. } => Some(
                "run the newer binary, or restore the pre-migration backup; \
                 there is no downgrade path",
            ),
            // The spec's guidance is for a refused socket, not for a TCP
            // connection refused on its `sslmode`.
            Self::TransportUnauthenticated { reason }
                if *reason != Reason::SslmodeBelowFloor.as_str() =>
            {
                Some(
                    "use a socket directory owned by the server's user, with no group \
                 and no other write bit",
                )
            }
            _ => None,
        }
    }
}

/// The outcome of one clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClauseStatus {
    Met,
    Unmet(UnmetReason),
    Unverifiable {
        setting: &'static str,
        error: String,
    },
    NotApplicable {
        why: &'static str,
    },
}

/// One clause and its outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClauseResult {
    pub clause: Clause,
    pub status: ClauseStatus,
}

impl ClauseResult {
    /// This result as readiness reads it: `not_applicable` on a clause that may
    /// not report it becomes `unmet` (R-0118-f).
    pub fn judged(mut self) -> Self {
        if matches!(self.status, ClauseStatus::NotApplicable { .. })
            && !self.clause.may_be_not_applicable()
        {
            self.status = ClauseStatus::Unmet(UnmetReason::UnexpectedNotApplicable);
        }
        self
    }

    /// Whether this result lets the host serve. Anything but `met`, or a
    /// permitted `not_applicable`, does not.
    fn holds(&self) -> bool {
        match self.status {
            ClauseStatus::Met => true,
            ClauseStatus::NotApplicable { .. } => self.clause.may_be_not_applicable(),
            ClauseStatus::Unmet(_) | ClauseStatus::Unverifiable { .. } => false,
        }
    }
}

// --- decision --------------------------------------------------------------

/// Judge every R-0117 clause over `facts`, in [`Clause::R0117`] order.
///
/// Each clause reports the first refusal it meets. A value that could not be
/// read is `unverifiable`, never assumed, and a `not_applicable` on a clause
/// that may not report it is `unmet`.
///
/// This judges one run. R-0117-i's rule that the clause is met only after two
/// consecutive successes belongs to the caller, which holds the history.
pub fn decide(facts: &InstanceFacts, requirements: &Requirements<'_>) -> Vec<ClauseResult> {
    Clause::R0117
        .into_iter()
        .map(|clause| ClauseResult {
            clause,
            status: match &facts.connection {
                Ok(session) => clause_status(clause, session, requirements),
                Err(failure) => without_session(clause, failure),
            },
        })
        .map(ClauseResult::judged)
        .collect()
}

/// With no session, the clause naming the cause is unmet and nothing else was
/// read.
fn without_session(clause: Clause, failure: &ConnectFailure) -> ClauseStatus {
    let (cause, reason) = match *failure {
        ConnectFailure::Unreachable { detail } => (Clause::I, UnmetReason::Unreachable { detail }),
        ConnectFailure::AuthFailed { detail } => (Clause::I, UnmetReason::AuthFailed { detail }),
        ConnectFailure::ConnectDenied { detail } => {
            (Clause::I, UnmetReason::ConnectDenied { detail })
        }
        ConnectFailure::PeerRefused { reason } => {
            (Clause::F, UnmetReason::TransportUnauthenticated { reason })
        }
    };
    if clause == cause {
        ClauseStatus::Unmet(reason)
    } else {
        ClauseStatus::Unverifiable {
            setting: "connection",
            error: reason.code().to_owned(),
        }
    }
}

/// `Err` carries the status of a clause that is not `met`.
type Verdict = Result<(), ClauseStatus>;

fn clause_status(
    clause: Clause,
    session: &Session,
    requirements: &Requirements<'_>,
) -> ClauseStatus {
    let verdict = match clause {
        Clause::A => server_version(&session.server_version_num, requirements.support),
        Clause::B => pgvector(session, requirements.support.pgvector_floor),
        Clause::C => serving_role(session, requirements),
        Clause::D => durability(session),
        Clause::E => row_security(session, requirements.rls_manifest),
        Clause::F => transport(session),
        Clause::G => encoding(session),
        Clause::H => schema_version(session, requirements.migrations),
        // A session exists only if the instance was reached and admitted it.
        Clause::I => Ok(()),
        Clause::K => password_hashing(session),
        Clause::L => parameter_logging(session),
        // Not an R-0117 clause; `decide` never asks for it.
        Clause::ReportRole => Err(ClauseStatus::Unverifiable {
            setting: "report_role",
            error: "not_checked".to_owned(),
        }),
    };
    match verdict {
        Ok(()) => ClauseStatus::Met,
        Err(status) => status,
    }
}

fn read<'a, T>(value: &'a Read<T>, setting: &'static str) -> Result<&'a T, ClauseStatus> {
    let (setting, error) = match value {
        Ok(value) => return Ok(value),
        // A deadline is the check's, not the setting's (R-0118-a).
        Err(ReadError::Deadline) => ("check", "deadline"),
        Err(ReadError::Failed(class)) => (setting, *class),
    };
    Err(ClauseStatus::Unverifiable {
        setting,
        error: error.to_owned(),
    })
}

fn refuse(reason: UnmetReason) -> Verdict {
    Err(ClauseStatus::Unmet(reason))
}

fn server_version(version: &Read<u32>, table: &SupportTable) -> Verdict {
    let found = *read(version, "server_version_num")?;
    let minor_floor = table
        .majors
        .iter()
        .find(|key| key.major == found / 10_000)
        .map(|key| key.floor);
    if minor_floor.is_some_and(|floor| found >= floor) {
        return Ok(());
    }
    let mut supported = table.majors.to_vec();
    supported.sort_by_key(|key| key.major);
    refuse(UnmetReason::PgVersionUnsupported {
        found,
        supported,
        minor_floor,
    })
}

/// Exactly three runs of ASCII digits separated by dots.
fn parse_pgvector(text: &str) -> Option<PgvectorVersion> {
    let mut parts = text.split('.').map(|part| {
        if part.bytes().all(|b| b.is_ascii_digit()) {
            // An empty or overflowing part is not a version.
            part.parse::<u32>().ok()
        } else {
            None
        }
    });
    let version = PgvectorVersion {
        major: parts.next()??,
        minor: parts.next()??,
        patch: parts.next()??,
    };
    parts.next().is_none().then_some(version)
}

fn pgvector(session: &Session, floor: PgvectorVersion) -> Verdict {
    const SETTING: &str = "pgvector_version";
    let Some(text) = read(&session.pgvector_version, SETTING)? else {
        return refuse(UnmetReason::PgvectorMissing);
    };
    let Some(found) = parse_pgvector(text) else {
        return Err(ClauseStatus::Unverifiable {
            setting: SETTING,
            error: format!("not three integer components: {text}"),
        });
    };
    if found < floor {
        return refuse(UnmetReason::PgvectorVersionUnsupported { found, floor });
    }
    Ok(())
}

/// A role name the server reported. An empty one is no name: two empty names
/// would otherwise compare as the same role.
fn role_name<'a>(value: &'a Read<String>, setting: &'static str) -> Result<&'a str, ClauseStatus> {
    let name = read(value, setting)?;
    if name.is_empty() {
        return Err(ClauseStatus::Unverifiable {
            setting,
            error: "empty".to_owned(),
        });
    }
    Ok(name)
}

/// The order matters. The session check comes first, because everything read
/// after it describes the current role only, and `SET ROLE NONE` restores the
/// login role. A role that owns the schema also holds `CREATE` on it, and is
/// reported as the owner mismatch.
fn serving_role(session: &Session, requirements: &Requirements<'_>) -> Verdict {
    let session_user = role_name(&session.session_user, "session_user")?;
    let current_user = role_name(&session.current_user, "current_user")?;
    // Agreeing with each other is not enough: both can be preset to one other role.
    if session_user != requirements.serving_role || session_user != current_user {
        return refuse(UnmetReason::RoleSessionMismatch {
            session_user: session_user.to_owned(),
            current_user: current_user.to_owned(),
        });
    }
    let attributes = read(&session.role_attributes, "role_attributes")?;
    for (attribute, held) in [
        ("superuser", attributes.superuser),
        ("bypassrls", attributes.bypassrls),
        ("createrole", attributes.createrole),
        ("createdb", attributes.createdb),
        ("replication", attributes.replication),
    ] {
        if held {
            return refuse(UnmetReason::RoleOverprivileged { attribute });
        }
    }
    if let Some(table) = read(&session.owned_relations, "owned_relations")?.first() {
        return refuse(UnmetReason::RoleOwnsRelation {
            table: table.clone(),
        });
    }
    // The allowlist of memberships is empty.
    if let Some(role) = read(&session.memberships, "role_memberships")?.first() {
        return refuse(UnmetReason::RoleMembership { role: role.clone() });
    }
    match read(&session.schema_owner, "schema_owner")? {
        // Never the connected role, whatever the configured owner says.
        Some(owner) if owner == requirements.owner_role && owner != current_user => {}
        Some(owner) => {
            return refuse(UnmetReason::SchemaOwnerMismatch {
                schema: SCHEMA.to_owned(),
                owner: owner.clone(),
            });
        }
        None => {
            return Err(ClauseStatus::Unverifiable {
                setting: "schema_owner",
                error: "schema_absent".to_owned(),
            });
        }
    }
    if let Some(schema) = read(&session.create_schemas, "schema_create")?.first() {
        return refuse(UnmetReason::RoleSchemaCreate {
            schema: schema.clone(),
        });
    }
    if *read(&session.database_create, "database_create")? {
        return refuse(UnmetReason::RoleDatabaseCreate);
    }
    Ok(())
}

/// Refuse unless the setting reads as one of `permitted`.
fn durable(value: &Read<String>, setting: &'static str, permitted: &[&str]) -> Verdict {
    let value = read(value, setting)?;
    if permitted.contains(&value.as_str()) {
        return Ok(());
    }
    refuse(UnmetReason::DurabilityOff {
        setting,
        value: value.clone(),
    })
}

fn durability(session: &Session) -> Verdict {
    durable(&session.fsync, "fsync", &["on"])?;
    durable(&session.full_page_writes, "full_page_writes", &["on"])?;
    // Every value but `off`, listed, so an unknown one is refused.
    durable(
        &session.synchronous_commit,
        "synchronous_commit",
        &["local", "on", "remote_write", "remote_apply"],
    )?;
    durable(&session.data_sync_retry, "data_sync_retry", &["off"])
}

fn row_security<'a>(session: &'a Session, manifest: &[(&'a str, &'a str)]) -> Verdict {
    if manifest.is_empty() {
        return Err(ClauseStatus::NotApplicable {
            why: "manifest_tables: 0",
        });
    }
    let found = read(&session.rls_tables, "rls_tables")?;
    let tenants = read(&session.tenant_tables, "tenant_tables")?;
    // Every row for a table, not the first: one unforced row refuses it.
    let rows = |schema: &'a str, name: &'a str| {
        found
            .iter()
            .filter(move |table| table.schema == schema && table.name == name)
    };
    let missing: Vec<String> = manifest
        .iter()
        .filter(|(schema, name)| rows(schema, name).next().is_none())
        .map(|(schema, name)| format!("{schema}.{name}"))
        .collect();
    let extra: Vec<String> = tenants
        .iter()
        .filter(|(schema, name)| !manifest.contains(&(schema.as_str(), name.as_str())))
        .map(|(schema, name)| format!("{schema}.{name}"))
        .collect();
    if !missing.is_empty() || !extra.is_empty() {
        return refuse(UnmetReason::RlsManifestMismatch { missing, extra });
    }
    // Every manifest table carries the tenant column, so a tenant read that
    // lacks one cannot be trusted to have listed the extras.
    if manifest.iter().any(|(schema, name)| {
        !tenants
            .iter()
            .any(|(found_schema, found_name)| found_schema == *schema && found_name == *name)
    }) {
        return Err(ClauseStatus::Unverifiable {
            setting: "tenant_tables",
            error: "manifest_table_absent".to_owned(),
        });
    }
    for (schema, name) in manifest {
        if !rows(schema, name).all(|table| table.enabled && table.forced) {
            return refuse(UnmetReason::RlsNotForced {
                table: format!("{schema}.{name}"),
            });
        }
    }
    Ok(())
}

fn transport(session: &Session) -> Verdict {
    match &session.transport {
        Transport::Socket => Ok(()),
        Transport::Tcp { ssl, verify_full } => {
            // Without `verify-full` the server's identity is not established.
            if !verify_full {
                return refuse(UnmetReason::TransportUnauthenticated {
                    // The parser's name for the same refusal (R-0119-d).
                    reason: Reason::SslmodeBelowFloor.as_str(),
                });
            }
            if *read(ssl, "ssl")? {
                Ok(())
            } else {
                refuse(UnmetReason::TransportUnencrypted)
            }
        }
    }
}

fn encoding(session: &Session) -> Verdict {
    let found = read(&session.server_encoding, "server_encoding")?;
    if found == "UTF8" {
        return Ok(());
    }
    refuse(UnmetReason::EncodingUnsupported {
        found: found.clone(),
    })
}

/// A migration the binary does not carry outranks a pending one: the binary
/// cannot judge a schema it does not know.
fn schema_version(session: &Session, carried: &[u32]) -> Verdict {
    // With nothing to compare against, an empty ledger would read as current.
    let Some(expected) = carried.iter().copied().max() else {
        return Err(ClauseStatus::Unverifiable {
            setting: "migrations",
            error: "binary_carries_none".to_owned(),
        });
    };
    let Some(applied) = read(&session.applied_migrations, "migrations")? else {
        return refuse(UnmetReason::SchemaMissing);
    };
    if let Some(&found) = applied.iter().filter(|v| !carried.contains(v)).max() {
        return refuse(UnmetReason::SchemaNewerThanBinary { found, expected });
    }
    let count = carried.iter().filter(|v| !applied.contains(v)).count();
    if count > 0 {
        return refuse(UnmetReason::SchemaPendingMigrations { count });
    }
    Ok(())
}

fn password_hashing(session: &Session) -> Verdict {
    let found = read(&session.password_encryption, "password_encryption")?;
    if found == "scram-sha-256" {
        return Ok(());
    }
    refuse(UnmetReason::PasswordEncryptionWeak {
        found: found.clone(),
    })
}

fn parameter_logging(session: &Session) -> Verdict {
    for (setting, value) in [
        (
            "log_parameter_max_length",
            &session.log_parameter_max_length,
        ),
        (
            "log_parameter_max_length_on_error",
            &session.log_parameter_max_length_on_error,
        ),
    ] {
        let value = read(value, setting)?;
        if value != "0" {
            return refuse(UnmetReason::ParameterLoggingOn {
                setting,
                value: value.clone(),
            });
        }
    }
    Ok(())
}

// --- obligations and expected failures -------------------------------------

/// The obligations mnemra cannot verify (R-0117-j), heading first.
pub const OBLIGATIONS: &str = concat!(
    "Not verified by mnemra \u{2014} the operator's\n",
    "1. The instance's data directory is on persistent storage, never a container's writable layer or a temporary directory; local or network-backed is your choice.\n",
    "2. Backups and point-in-time recovery are NOT VERIFIED BY MNEMRA, including a verified restore before any migration; restore-from-backup is the only way back after mnemra init.\n",
    "3. The supply chain of the PostgreSQL and pgvector install: OS packages from the distribution's or PostgreSQL's signed repositories, or an image pinned by digest. mnemra verifies nothing about the binaries it talks to.\n",
    "4. max_connections is at least twice mnemra's pool size (default 8), plus 1 for the check's dedicated connection, plus superuser_reserved_connections, plus your own sessions, and 1 more while mnemra init runs.\n",
    "5. The owner credential is unreachable from the serving uid: with peer authentication the ident map maps the host's OS user to the serving role and not to the owner role, and no other OS user to either; no copy of the owner password file is readable by the serving uid.\n",
    "6. pg_hba.conf grants the two roles peer on the socket or scram-sha-256 under hostssl only, never trust, password or md5, and has no host or hostnossl line for them.\n",
    "7. Existing role passwords are SCRAM: set or reset them through \\password after password_encryption = scram-sha-256.\n",
    "8. listen_addresses and the firewall expose the instance only to the hosts that need it.\n",
    "9. The TLS server certificate's expiry and the CA's rotation, with mnemra's sslrootcert updated before the old CA expires.\n",
    "10. PostgreSQL minor-version patching; mnemra reports not ready when its version floor moves ahead of the instance.\n",
    "11. Disk-full protection, and WAL archiving or retention on the instance's volume.\n",
    "12. The server log is treated as content-bearing unless log_error_verbosity = terse: at the default verbosity a constraint violation logs the failing row's values; set terse, or control access to and retention of the log.",
);

/// A known failure a clause's `met` does not cover (R-0120-h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpectedFailure {
    pub clause: Clause,
    pub name: &'static str,
}

/// The single list of expected failures. Empty until the first entry lands.
pub const EXPECTED_FAILURES: &[ExpectedFailure] = &[];

// --- readiness -------------------------------------------------------------

/// Why the accept gate is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateReason {
    Starting,
    Draining,
    BuiltinInitFailed,
}

impl GateReason {
    pub const ALL: [GateReason; 3] = [
        GateReason::Starting,
        GateReason::Draining,
        GateReason::BuiltinInitFailed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            GateReason::Starting => "starting",
            GateReason::Draining => "draining",
            GateReason::BuiltinInitFailed => "builtin_init_failed",
        }
    }
}

/// The `mark_ready` gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Open,
    Closed(GateReason),
}

/// The most recent completed check and how long ago it completed.
#[derive(Clone, Copy, Debug)]
pub struct CompletedCheck<'a> {
    pub results: &'a [ClauseResult],
    /// Measured on a monotonic clock, so a wall-clock step cannot make a stale
    /// check fresh. An age that cannot be computed is [`Duration::MAX`].
    pub age: Duration,
}

/// Everything the readiness status code depends on.
#[derive(Clone, Copy, Debug)]
pub struct ReadinessInputs<'a> {
    pub last_check: Option<CompletedCheck<'a>>,
    /// The scheduled interval in force: the 30 s cadence or the current backoff.
    pub current_interval: Duration,
    pub gate: Gate,
    /// `true` also when the caller could not tell (R-0119-g).
    pub owner_credential_present: bool,
}

/// The `GET /ready` status code: `200` or `503`.
///
/// `200` needs every R-0117 clause reported and holding, a check no older than
/// twice the current interval (at most [`BACKOFF_CAP`]) plus
/// [`CHECK_DEADLINE`], an open gate and no owner credential.
pub fn ready_status(inputs: &ReadinessInputs<'_>) -> u16 {
    let ready = !inputs.owner_credential_present
        && inputs.gate == Gate::Open
        && inputs.last_check.is_some_and(|check| {
            let bound = inputs
                .current_interval
                .min(BACKOFF_CAP)
                .saturating_mul(2)
                .saturating_add(CHECK_DEADLINE);
            check.age <= bound
                && Clause::R0117
                    .iter()
                    .all(|clause| check.results.iter().any(|r| r.clause == *clause))
                && check.results.iter().all(ClauseResult::holds)
        });
    if ready { 200 } else { 503 }
}

// --- keys, reconciliation, coverage major ----------------------------------

/// Which run a server report came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunKind {
    Chain,
    FreshMachine,
}

impl fmt::Display for RunKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RunKind::Chain => "chain",
            RunKind::FreshMachine => "fresh-machine",
        })
    }
}

/// What one run read from its own server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunReport {
    pub run: RunKind,
    /// The image reference the run started. Recorded, never compared.
    pub reference: String,
    pub server_version_num: u32,
}

/// What is wrong with a keys output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeysProblem {
    Absent,
    Unparseable(String),
    NoKey,
}

/// A named failure of the keys, reconciliation or coverage step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportFailure {
    TableKeysUnavailable(KeysProblem),
    RunReportMissing { major: u32, run: RunKind },
    RunMajorNotSupported { major: u32, run: RunKind },
    // The spec requires the next two failures and names neither (#5168).
    DuplicateRunReport { major: u32, run: RunKind },
    NoRunReport,
    CoverageMajorNotHighest { found: u32, highest: u32 },
}

impl fmt::Display for ReportFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TableKeysUnavailable(problem) => {
                f.write_str("table_keys_unavailable { ")?;
                match problem {
                    KeysProblem::Absent => f.write_str("absent")?,
                    KeysProblem::Unparseable(error) => write!(f, "unparseable: {error}")?,
                    KeysProblem::NoKey => f.write_str("no key")?,
                }
                f.write_str(" }")
            }
            Self::RunReportMissing { major, run } => {
                write!(f, "run_report_missing {{ major: {major}, run: {run} }}")
            }
            Self::RunMajorNotSupported { major, run } => {
                write!(
                    f,
                    "run_major_not_supported {{ major: {major}, run: {run} }}"
                )
            }
            Self::DuplicateRunReport { major, run } => {
                write!(f, "duplicate_run_report {{ major: {major}, run: {run} }}")
            }
            Self::NoRunReport => f.write_str("no_run_report"),
            Self::CoverageMajorNotHighest { found, highest } => write!(
                f,
                "coverage_major_not_highest {{ found: {found}, highest: {highest} }}"
            ),
        }
    }
}

/// Which step to run, with its parsed inputs.
#[derive(Clone, Copy, Debug)]
pub enum ReportCommand<'a> {
    Keys {
        table: &'a SupportTable,
    },
    Reconcile {
        keys_output: Option<&'a str>,
        reports: &'a [RunReport],
    },
    CoverageMajor {
        keys_output: Option<&'a str>,
        server_version_num: u32,
    },
}

/// What a step prints and the status it exits with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportOutcome {
    pub report: String,
    pub exit_status: u8,
}

/// Hold the run reports against the keys: one report of each kind for every
/// key, and none for a major that is not a key. Reports are matched on the
/// server's own version, never on the image reference.
fn reconcile(keys: &[MajorFloor], reports: &[RunReport]) -> Vec<ReportFailure> {
    let mut failures = Vec::new();
    if reports.is_empty() {
        failures.push(ReportFailure::NoRunReport);
    }
    for key in keys {
        let major = key.major;
        for run in [RunKind::Chain, RunKind::FreshMachine] {
            let count = reports
                .iter()
                .filter(|r| r.run == run && r.server_version_num / 10_000 == major)
                .count();
            match count {
                0 => failures.push(ReportFailure::RunReportMissing { major, run }),
                1 => {}
                _ => failures.push(ReportFailure::DuplicateRunReport { major, run }),
            }
        }
    }
    for report in reports {
        let major = report.server_version_num / 10_000;
        if !keys.iter().any(|key| key.major == major) {
            failures.push(ReportFailure::RunMajorNotSupported {
                major,
                run: report.run,
            });
        }
    }
    failures
}

/// The failure when the coverage run's server is not on the highest key. With no
/// key there is no highest one, and that fails too.
fn coverage_on_highest(keys: &[MajorFloor], server_version_num: u32) -> Option<ReportFailure> {
    let found = server_version_num / 10_000;
    match keys.iter().map(|key| key.major).max() {
        None => Some(ReportFailure::TableKeysUnavailable(KeysProblem::NoKey)),
        Some(highest) if highest == found => None,
        Some(highest) => Some(ReportFailure::CoverageMajorNotHighest { found, highest }),
    }
}

/// The keys as the one line a later step reads back.
fn keys_line(table: &SupportTable) -> Result<String, ReportFailure> {
    let mut keys = table.majors.to_vec();
    if keys.is_empty() {
        return Err(ReportFailure::TableKeysUnavailable(KeysProblem::NoKey));
    }
    keys.sort_by_key(|key| key.major);
    serde_json::to_string(&keys).map_err(|error| {
        ReportFailure::TableKeysUnavailable(KeysProblem::Unparseable(error.to_string()))
    })
}

fn parse_keys(output: Option<&str>) -> Result<Vec<MajorFloor>, ReportFailure> {
    let unavailable = |problem| Err(ReportFailure::TableKeysUnavailable(problem));
    let Some(text) = output.filter(|text| !text.trim().is_empty()) else {
        return unavailable(KeysProblem::Absent);
    };
    match serde_json::from_str::<Vec<MajorFloor>>(text) {
        Ok(keys) if keys.is_empty() => unavailable(KeysProblem::NoKey),
        Ok(keys) => Ok(keys),
        Err(error) => unavailable(KeysProblem::Unparseable(error.to_string())),
    }
}

/// Exit `0` with nothing to print, or exit `1` naming each failure.
fn outcome_of(failures: &[ReportFailure]) -> ReportOutcome {
    ReportOutcome {
        report: failures
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        exit_status: u8::from(!failures.is_empty()),
    }
}

/// The one library entry to the keys, reconciliation and coverage steps.
pub fn report_command(command: ReportCommand<'_>) -> ReportOutcome {
    match command {
        ReportCommand::Keys { table } => match keys_line(table) {
            Ok(report) => ReportOutcome {
                report,
                exit_status: 0,
            },
            Err(failure) => outcome_of(&[failure]),
        },
        ReportCommand::Reconcile {
            keys_output,
            reports,
        } => match parse_keys(keys_output) {
            Ok(keys) => outcome_of(&reconcile(&keys, reports)),
            Err(failure) => outcome_of(&[failure]),
        },
        ReportCommand::CoverageMajor {
            keys_output,
            server_version_num,
        } => match parse_keys(keys_output) {
            Ok(keys) => outcome_of(coverage_on_highest(&keys, server_version_num).as_slice()),
            Err(failure) => outcome_of(&[failure]),
        },
    }
}
