//! The one Postgres connection-URL parser (V0 R-0119-a, R-0119-d,
//! R-0120-a(7)).
//!
//! The host, the test fixture, the teardown executor and the engine-construction
//! lint call [`parse`] with a [`Mode`]; none of them parses a URL itself. The
//! driver never receives URL text: [`ConnectionTarget::connect_options`] builds
//! its options field by field from the parse result.
//!
//! No production caller yet. The items are reachable through the public module
//! path, so the module carries no `allow(dead_code)`.
//!
//! **Contract.** The grammar is closed: what is not listed is refused. No error
//! carries URL text. The one piece of input an error echoes is a query key, and
//! only when it is shaped like a key (see [`ConfigError`]).
//!
//! The parser is written against the standard library rather than the `url`
//! crate: that crate normalises what it reads (a port written `01` becomes `1`),
//! and `sentinel` mode requires the text as written.

use sqlx::postgres::{PgConnectOptions, PgSslMode};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;

mod open;

const APPLICATION_NAME: &str = "mnemra-host";
const DEFAULT_PORT: u16 = 5432;
const HARNESS_DATABASE: &str = "postgres";
const SENTINEL_HOST: &str = "127.0.0.1";
const SENTINEL_PORT: &str = "1";
/// R-0119-a's query allowlist. `sentinel` mode admits none of them.
const QUERY_KEYS: [&str; 4] = ["host", "port", "sslmode", "sslrootcert"];
/// The values the driver knows. On TCP only `verify-full` passes the floor.
const SSL_MODES: [&str; 6] = [
    "disable",
    "allow",
    "prefer",
    "require",
    "verify-ca",
    "verify-full",
];

/// Which of the four R-0120-a(7) rows applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// R-0119-a and R-0119-d. The caller says whether a password file is
    /// configured; this module reads neither the environment nor a file.
    Host { password_file_configured: bool },
    /// The test superuser: TCP at the floor, no password in the URL.
    Superuser,
    /// The test harness: as `Superuser`, with a userinfo password permitted and
    /// the database fixed to `postgres`.
    Harness,
    /// The lint's never-connecting target: loopback port 1 and nothing else.
    Sentinel,
}

/// Why a URL was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    MalformedUrl,
    SchemeForbidden,
    UserMissing,
    PasswordInUrl,
    HostMissing,
    HostInvalid,
    MultiHost,
    PortInvalid,
    PortConflict,
    DatabaseMissing,
    DatabaseInvalid,
    FragmentForbidden,
    QueryKeyForbidden,
    DuplicateKey,
    EncodingInvalid,
    SocketUrl,
    HarnessDatabase,
    SslmodeBelowFloor,
    SslmodeInvalid,
    SslrootcertMissing,
    SslrootcertRelative,
    PasswordOverSocket,
}

/// What an unconfigured connection is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Url,
    PasswordFile,
}

impl Reason {
    /// The `reason` string of `config_rejected`.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::MalformedUrl => "malformed_url",
            Reason::SchemeForbidden => "scheme_forbidden",
            Reason::UserMissing => "user_missing",
            Reason::PasswordInUrl => "password_in_url",
            Reason::HostMissing => "host_missing",
            Reason::HostInvalid => "host_invalid",
            Reason::MultiHost => "multi_host",
            Reason::PortInvalid => "port_invalid",
            Reason::PortConflict => "port_conflict",
            Reason::DatabaseMissing => "database_missing",
            Reason::DatabaseInvalid => "database_invalid",
            Reason::FragmentForbidden => "fragment_forbidden",
            Reason::QueryKeyForbidden => "query_key_forbidden",
            Reason::DuplicateKey => "duplicate_key",
            Reason::EncodingInvalid => "encoding_invalid",
            Reason::SocketUrl => "socket_url",
            Reason::HarnessDatabase => "harness_database",
            Reason::SslmodeBelowFloor => "sslmode_below_floor",
            Reason::SslmodeInvalid => "sslmode_invalid",
            Reason::SslrootcertMissing => "sslrootcert_missing",
            Reason::SslrootcertRelative => "sslrootcert_relative",
            Reason::PasswordOverSocket => "password_over_socket",
        }
    }
}

/// A refusal. Holds no URL text apart from an offending query key.
///
/// `key` is `None` for a segment with no `=` and for a key that is not a short
/// ASCII identifier: such a segment may be a piece of a mistyped value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// `config_rejected { reason, key? }`
    Rejected { reason: Reason, key: Option<String> },
    /// `connection_not_configured { missing? }`
    NotConfigured { missing: Missing },
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Rejected { reason, key } => {
                write!(f, "config_rejected {{ reason: \"{}\"", reason.as_str())?;
                if let Some(key) = key {
                    write!(f, ", key: \"{key}\"")?;
                }
                f.write_str(" }")
            }
            ConfigError::NotConfigured { missing } => {
                f.write_str("connection_not_configured")?;
                match missing {
                    Missing::Url => Ok(()),
                    Missing::PasswordFile => f.write_str(" { missing: \"password_file\" }"),
                }
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// How an admitted target is reached (R-0119-d). TCP carries its CA, so a TCP
/// target below `verify-full` cannot be represented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    Tcp { host: String, root_cert: PathBuf },
    Socket { dir: PathBuf },
}

/// A userinfo password, redacted in `Debug`. Private and interim: the redacting
/// secret type of plan task T5 (#4161) replaces it.
#[derive(Clone, PartialEq, Eq)]
struct UrlPassword(String);

impl std::fmt::Debug for UrlPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// An admitted URL that may be connected to. Only [`parse`] builds one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionTarget {
    user: String,
    port: u16,
    database: String,
    transport: Transport,
    url_password: Option<UrlPassword>,
}

/// The result of an admitted URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedUrl {
    Connect(ConnectionTarget),
    /// Admitted in `sentinel` mode. It offers no way to build options.
    Sentinel,
}

impl ConnectionTarget {
    pub fn user(&self) -> &str {
        &self.user
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn database(&self) -> &str {
        &self.database
    }

    pub fn transport(&self) -> &Transport {
        &self.transport
    }

    /// The driver options for this target, built field by field.
    ///
    /// `file_password` is the R-0119-b secret. It is sent on TCP only
    /// (R-0119-d), and a userinfo password, which only `harness` mode admits,
    /// takes precedence over it.
    ///
    /// **Never log the returned options or format them with `{:?}`:** the
    /// driver's `Debug` prints the password.
    ///
    /// **Limit:** this builder alone cannot meet R-0119-a's "SHALL NOT let the
    /// driver read any `PG*` environment variable". The driver's constructor
    /// still seeds itself from them. The password is closed here: it is set on
    /// every target, empty when there is none, so `PGPASSWORD` never survives.
    /// `PGOPTIONS`, `PGSSLCERT` and `PGSSLKEY` are not closed, having no setter
    /// that clears them. For those the requirement holds only once the host
    /// scrubs `PG*` at start and test processes refuse them; this module does
    /// neither.
    ///
    /// The constructor used is the one that skips the `~/.pgpass` lookup.
    pub fn connect_options(&self, file_password: Option<&str>) -> PgConnectOptions {
        let options = PgConnectOptions::new_without_pgpass()
            .username(&self.user)
            .port(self.port)
            .database(&self.database)
            .application_name(APPLICATION_NAME);
        match &self.transport {
            Transport::Tcp { host, root_cert } => {
                let url_password = self.url_password.as_ref().map(|p| p.0.as_str());
                options
                    .host(host)
                    .ssl_mode(PgSslMode::VerifyFull)
                    .ssl_root_cert(root_cert)
                    .password(url_password.or(file_password).unwrap_or(""))
            }
            // The driver applies `ssl_mode` on a socket too, and its default is
            // `Prefer`. `Disable` keeps the startup message first.
            Transport::Socket { dir } => options
                .socket(dir)
                .ssl_mode(PgSslMode::Disable)
                .password(""),
        }
    }
}

/// Parse `url` under `mode`. Reads no environment variable and no file.
///
/// The grammar is checked before the transport floor, so a URL that is both
/// malformed and below the floor reports the grammar.
///
/// # Errors
///
/// [`ConfigError`] for anything outside the mode's grammar.
pub fn parse(url: &str, mode: Mode) -> Result<ParsedUrl, ConfigError> {
    if url.is_empty() {
        return Err(ConfigError::NotConfigured {
            missing: Missing::Url,
        });
    }
    let parts = split(url)?;
    match mode {
        Mode::Sentinel => sentinel(&parts).map(|()| ParsedUrl::Sentinel),
        Mode::Host { .. } | Mode::Superuser | Mode::Harness => {
            connecting(&parts, mode).map(ParsedUrl::Connect)
        }
    }
}

/// The URL cut at its delimiters. Nothing is decoded yet.
struct Parts<'a> {
    userinfo: Option<&'a str>,
    hostport: &'a str,
    /// Without the leading `/`.
    path: &'a str,
    /// `None` when the URL has no `?`.
    query: Option<Vec<(&'a str, Option<&'a str>)>>,
}

fn refuse(reason: Reason) -> ConfigError {
    ConfigError::Rejected { reason, key: None }
}

fn split(url: &str) -> Result<Parts<'_>, ConfigError> {
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(refuse(Reason::MalformedUrl));
    }
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
        .ok_or_else(|| refuse(Reason::SchemeForbidden))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (before_query, query) = match tail.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (tail, None),
    };
    let query: Option<Vec<_>> = query.map(|query| {
        query
            .split('&')
            .map(|segment| match segment.split_once('=') {
                Some((key, value)) => (key, Some(value)),
                None => (segment, None),
            })
            .collect()
    });

    // A password holding an unencoded `/`, `?` or `#` ends the authority early
    // and leaves its `@` behind. Refuse that before any segment can be echoed as
    // a key. Only the two path-valued keys may carry a literal `@`.
    let stray_at = before_query.contains('@')
        || query.iter().flatten().any(|&(key, value)| {
            let path_valued = matches!(key, "host" | "sslrootcert") && value.is_some();
            !path_valued && (key.contains('@') || value.is_some_and(|v| v.contains('@')))
        });
    if stray_at {
        return Err(refuse(Reason::MalformedUrl));
    }
    if tail.contains('#') {
        return Err(refuse(Reason::FragmentForbidden));
    }

    let (userinfo, hostport) = match authority.split_once('@') {
        Some((userinfo, hostport)) => (Some(userinfo), hostport),
        None => (None, authority),
    };
    if hostport.contains('@') {
        return Err(refuse(Reason::MalformedUrl));
    }
    Ok(Parts {
        userinfo,
        hostport,
        path: before_query.strip_prefix('/').unwrap_or(before_query),
        query,
    })
}

/// Echo a key only when it is shaped like one.
fn forbidden_key(key: &str, value: Option<&str>) -> ConfigError {
    let key_shaped = value.is_some()
        && key.len() <= 32
        && key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    ConfigError::Rejected {
        reason: Reason::QueryKeyForbidden,
        key: key_shaped.then(|| key.to_string()),
    }
}

/// R-0120-f(ii): loopback port 1, a plain database name, nothing else.
fn sentinel(parts: &Parts<'_>) -> Result<(), ConfigError> {
    if let Some(userinfo) = parts.userinfo
        && (userinfo.is_empty() || userinfo.contains(','))
    {
        return Err(refuse(Reason::MalformedUrl));
    }
    if parts.hostport.contains(',') {
        return Err(refuse(Reason::MultiHost));
    }
    let (host, port) = split_hostport(parts.hostport)?;
    if host != SENTINEL_HOST {
        return Err(refuse(Reason::HostInvalid));
    }
    if port != Some(SENTINEL_PORT) {
        return Err(refuse(Reason::PortInvalid));
    }
    if let Some(&(key, value)) = parts.query.iter().flatten().next() {
        return Err(forbidden_key(key, value));
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if parts.path.is_empty() || !parts.path.chars().all(plain) {
        return Err(refuse(Reason::DatabaseInvalid));
    }
    Ok(())
}

/// The `host`, `superuser` and `harness` rows.
fn connecting(parts: &Parts<'_>, mode: Mode) -> Result<ConnectionTarget, ConfigError> {
    let (user, password) = match parts.userinfo {
        Some(userinfo) => match userinfo.split_once(':') {
            Some((user, password)) => (user, Some(password)),
            None => (userinfo, None),
        },
        None => ("", None),
    };
    if password.is_some() && mode != Mode::Harness {
        return Err(refuse(Reason::PasswordInUrl));
    }
    if user.is_empty() {
        return Err(refuse(Reason::UserMissing));
    }
    if parts.hostport.contains(',') {
        return Err(refuse(Reason::MultiHost));
    }
    let (host, authority_port) = split_hostport(parts.hostport)?;
    let query = Query::read(parts)?;

    if parts.path.contains('/') {
        return Err(refuse(Reason::DatabaseInvalid));
    }
    let user = decode(user)?;
    // An encoded `:` would carry a password into the user name.
    if user.contains(':') {
        return Err(refuse(Reason::PasswordInUrl));
    }
    let url_password = password.map(decode).transpose()?.map(UrlPassword);
    let database = decode(parts.path)?;
    let socket_dir = query.host.map(decode).transpose()?;
    let sslmode = query.sslmode.map(decode).transpose()?;
    let root_cert = query.sslrootcert.map(decode).transpose()?;

    let port = match (authority_port, query.port) {
        (Some(_), Some(_)) => return Err(refuse(Reason::PortConflict)),
        (Some(port), None) => port_number(port)?,
        (None, Some(port)) => port_number(&decode(port)?)?,
        (None, None) => DEFAULT_PORT,
    };
    // Exactly one host component: an authority host, or `host=/dir`.
    let socket_dir = match (host.is_empty(), socket_dir) {
        (false, Some(_)) => return Err(refuse(Reason::MultiHost)),
        (false, None) => None,
        (true, None) => return Err(refuse(Reason::HostMissing)),
        (true, Some(dir)) if dir.is_empty() => return Err(refuse(Reason::HostMissing)),
        (true, Some(dir)) if dir.contains(',') => return Err(refuse(Reason::MultiHost)),
        (true, Some(dir)) if !dir.starts_with('/') => return Err(refuse(Reason::HostInvalid)),
        (true, Some(dir)) => Some(dir),
    };
    if mode == Mode::Harness && database != HARNESS_DATABASE {
        return Err(refuse(Reason::HarnessDatabase));
    }
    if database.is_empty() {
        return Err(refuse(Reason::DatabaseMissing));
    }

    let transport = match socket_dir {
        Some(dir) => {
            if matches!(mode, Mode::Superuser | Mode::Harness) {
                return Err(refuse(Reason::SocketUrl));
            }
            if sslmode.is_some_and(|m| !SSL_MODES.contains(&m.as_str())) {
                return Err(refuse(Reason::SslmodeInvalid));
            }
            // Unused on a socket, and refused all the same.
            if root_cert.is_some_and(|path| !path.is_empty() && !path.starts_with('/')) {
                return Err(refuse(Reason::SslrootcertRelative));
            }
            if mode
                == (Mode::Host {
                    password_file_configured: true,
                })
            {
                return Err(refuse(Reason::PasswordOverSocket));
            }
            Transport::Socket { dir: dir.into() }
        }
        None => {
            if sslmode.as_deref() != Some("verify-full") {
                return Err(refuse(Reason::SslmodeBelowFloor));
            }
            let root_cert = root_cert
                .filter(|path| !path.is_empty())
                .ok_or_else(|| refuse(Reason::SslrootcertMissing))?;
            // A trust anchor must not depend on the working directory.
            if !root_cert.starts_with('/') {
                return Err(refuse(Reason::SslrootcertRelative));
            }
            if mode
                == (Mode::Host {
                    password_file_configured: false,
                })
            {
                return Err(ConfigError::NotConfigured {
                    missing: Missing::PasswordFile,
                });
            }
            Transport::Tcp {
                host: host.to_string(),
                root_cert: root_cert.into(),
            }
        }
    };
    Ok(ConnectionTarget {
        user,
        port,
        database,
        transport,
        url_password,
    })
}

/// Split at the port and check the host's shape. An empty host is returned as
/// such; brackets are removed from an IPv6 literal.
fn split_hostport(hostport: &str) -> Result<(&str, Option<&str>), ConfigError> {
    let invalid = || refuse(Reason::HostInvalid);
    if let Some(bracketed) = hostport.strip_prefix('[') {
        let (host, after) = bracketed.split_once(']').ok_or_else(invalid)?;
        if host.parse::<Ipv6Addr>().is_err() {
            return Err(invalid());
        }
        return match after.strip_prefix(':') {
            Some(port) => Ok((host, Some(port))),
            None if after.is_empty() => Ok((host, None)),
            None => Err(invalid()),
        };
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (hostport, None),
    };
    // No `%`, so nothing in an authority host is ever percent-decoded.
    let named = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    if host.is_empty() || (host.chars().all(named) && is_name_or_ipv4(host)) {
        Ok((host, port))
    } else {
        Err(invalid())
    }
}

/// A dotted IPv4 address, or a name a resolver cannot read as a number: every
/// label is non-empty with no `-` at either end, and the last is neither
/// decimal nor `0x`-prefixed.
fn is_name_or_ipv4(host: &str) -> bool {
    if host.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    let well_formed = host
        .split('.')
        .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'));
    let numeric_end = host.rsplit('.').next().is_some_and(|last| {
        last.starts_with("0x") || last.starts_with("0X") || last.chars().all(|c| c.is_ascii_digit())
    });
    well_formed && !numeric_end
}

/// Decimal, no sign, no leading zero, `1..=65535`.
fn port_number(text: &str) -> Result<u16, ConfigError> {
    let plain = !text.starts_with('0') && text.chars().all(|c| c.is_ascii_digit());
    match text.parse::<u16>() {
        Ok(port) if plain => Ok(port),
        Ok(_) | Err(_) => Err(refuse(Reason::PortInvalid)),
    }
}

/// The allowlisted query values, still encoded.
#[derive(Default)]
struct Query<'a> {
    host: Option<&'a str>,
    port: Option<&'a str>,
    sslmode: Option<&'a str>,
    sslrootcert: Option<&'a str>,
}

impl<'a> Query<'a> {
    fn read(parts: &Parts<'a>) -> Result<Self, ConfigError> {
        let pairs = parts.query.as_deref().unwrap_or_default();
        // The whole allowlist is checked before any repetition.
        if let Some(&(key, value)) = pairs.iter().find(|(key, _)| !QUERY_KEYS.contains(key)) {
            return Err(forbidden_key(key, value));
        }
        let mut query = Query::default();
        for &(key, value) in pairs {
            let slot = match key {
                "host" => &mut query.host,
                "port" => &mut query.port,
                "sslmode" => &mut query.sslmode,
                "sslrootcert" => &mut query.sslrootcert,
                other => return Err(forbidden_key(other, value)),
            };
            if slot.replace(value.unwrap_or("")).is_some() {
                return Err(ConfigError::Rejected {
                    reason: Reason::DuplicateKey,
                    key: Some(key.to_string()),
                });
            }
        }
        Ok(query)
    }
}

/// Strict RFC 3986 percent-decoding: `+` is literal, and a bad escape, a
/// non-UTF-8 result or a control character is refused.
fn decode(text: &str) -> Result<String, ConfigError> {
    let invalid = || refuse(Reason::EncodingInvalid);
    let hex = |byte: Option<u8>| byte.and_then(|b| char::from(b).to_digit(16));
    let mut bytes = text.bytes();
    let mut out = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let (Some(high), Some(low)) = (hex(bytes.next()), hex(bytes.next())) else {
            return Err(invalid());
        };
        // Both digits are below 16, so the value fits a byte.
        out.push((high * 16 + low) as u8);
    }
    match String::from_utf8(out) {
        Ok(decoded) if !decoded.chars().any(char::is_control) => Ok(decoded),
        Ok(_) | Err(_) => Err(invalid()),
    }
}

#[cfg(test)]
mod tests;
