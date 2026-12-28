//! Spec-derived tests for the connection-URL parser. No server. The parser
//! reads no environment, but the driver's option constructor reads `PG*`, so
//! the builder tests assume none is set in the test process.
//!
//! The tests sit in their own file because the driver-source check reads the
//! module's file, which therefore must not hold the names it bans.

use super::*;
use sqlx::postgres::PgSslMode;
use std::path::Path;

const HOST: Mode = Mode::Host {
    password_file_configured: true,
};
const HOST_NO_FILE: Mode = Mode::Host {
    password_file_configured: false,
};
const FLOOR: &str = "sslmode=verify-full&sslrootcert=/ca.pem";

fn rejected(reason: Reason) -> ConfigError {
    ConfigError::Rejected { reason, key: None }
}

fn rejected_key(reason: Reason, key: &str) -> ConfigError {
    ConfigError::Rejected {
        reason,
        key: Some(key.to_string()),
    }
}

fn rendered(err: &ConfigError) -> String {
    format!("{err} {err:?}")
}

/// Every case is checked, so one failure does not hide the rest.
fn assert_refusals(mode: Mode, cases: &[(&str, ConfigError)]) {
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(url, want)| {
            let got = parse(url, mode);
            (got.as_ref() != Err(want))
                .then(|| format!("{mode:?} {url}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn target(url: &str, mode: Mode) -> ConnectionTarget {
    match parse(url, mode) {
        Ok(ParsedUrl::Connect(target)) => target,
        other => panic!("{mode:?} {url}: expected a connect target, got {other:?}"),
    }
}

fn tcp(host: &str) -> Transport {
    Transport::Tcp {
        host: host.to_string(),
        root_cert: "/ca.pem".into(),
    }
}

// --- the grammar rows every connecting mode shares (R-0119-a, R-0120-a(7)) ---

/// `{u}` is the userinfo and `{db}` the database each mode otherwise admits.
fn shared_grammar_cases(user: &str, db: &str) -> Vec<(String, ConfigError)> {
    use Reason::*;
    let base = format!("postgres://{user}@127.0.0.1:5432/{db}?{FLOOR}");
    let at = |authority_and_path: &str| format!("postgres://{authority_and_path}?{FLOOR}");
    vec![
        (
            format!("mysql://{user}@127.0.0.1/{db}?{FLOOR}"),
            rejected(SchemeForbidden),
        ),
        (format!("{user}@127.0.0.1/{db}"), rejected(SchemeForbidden)),
        (at(&format!("127.0.0.1/{db}")), rejected(UserMissing)),
        (at(&format!("@127.0.0.1/{db}")), rejected(UserMissing)),
        (at(&format!("{user}@/{db}")), rejected(HostMissing)),
        (at(&format!("{user}@h%41/{db}")), rejected(HostInvalid)),
        (at(&format!("{user}@::1/{db}")), rejected(HostInvalid)),
        (at(&format!("{user}@[nope]/{db}")), rejected(HostInvalid)),
        (at(&format!("{user}@h1,h2/{db}")), rejected(MultiHost)),
        (at(&format!("{user}@h1:1,h2:2/{db}")), rejected(MultiHost)),
        (format!("{base}&host=/run/pg"), rejected(MultiHost)),
        (at(&format!("{user}@h:/{db}")), rejected(PortInvalid)),
        (at(&format!("{user}@h:0/{db}")), rejected(PortInvalid)),
        (at(&format!("{user}@h:05432/{db}")), rejected(PortInvalid)),
        (at(&format!("{user}@h:+1/{db}")), rejected(PortInvalid)),
        (at(&format!("{user}@h:65536/{db}")), rejected(PortInvalid)),
        (format!("{base}&port=5432"), rejected(PortConflict)),
        (at(&format!("{user}@h/a/b")), rejected(DatabaseInvalid)),
        (format!("{base}#x"), rejected(FragmentForbidden)),
        (
            format!("{base}&sslmode"),
            rejected_key(DuplicateKey, "sslmode"),
        ),
        (
            format!("{base}&sslmode=require"),
            rejected_key(DuplicateKey, "sslmode"),
        ),
        (
            format!("{base}&sslmode=verify-full"),
            rejected_key(DuplicateKey, "sslmode"),
        ),
        (
            format!("{base}&sslrootcert=/zzqq-dup-value"),
            rejected_key(DuplicateKey, "sslrootcert"),
        ),
        (
            format!("{base}&password=zzqq-pw-one&password=zzqq-pw-two"),
            rejected_key(QueryKeyForbidden, "password"),
        ),
        // the allowlist is checked before repetition, whatever the order
        (
            format!("{base}&sslmode=require&frobnicate=1"),
            rejected_key(QueryKeyForbidden, "frobnicate"),
        ),
        (
            format!("{base}&password=secret"),
            rejected_key(QueryKeyForbidden, "password"),
        ),
        (
            format!("{base}&hostaddr=10.0.0.9"),
            rejected_key(QueryKeyForbidden, "hostaddr"),
        ),
        (
            format!("{base}&options=-c%20role%3Dx"),
            rejected_key(QueryKeyForbidden, "options"),
        ),
        (
            format!("{base}&sslkey=/k"),
            rejected_key(QueryKeyForbidden, "sslkey"),
        ),
        (
            format!("{base}&sslcert=/c"),
            rejected_key(QueryKeyForbidden, "sslcert"),
        ),
        (
            format!("{base}&passfile=/p"),
            rejected_key(QueryKeyForbidden, "passfile"),
        ),
        (
            format!("{base}&frobnicate=secretvalue"),
            rejected_key(QueryKeyForbidden, "frobnicate"),
        ),
        // keys are matched as written: no case folding, no percent-decoding
        (
            format!("{base}&SSLMODE=require"),
            rejected_key(QueryKeyForbidden, "SSLMODE"),
        ),
        (format!("{base}&%68ost=/x"), rejected(QueryKeyForbidden)),
        // a segment with no `=`, or an odd shape, may be a piece of a value
        (format!("{base}&zzqqpiece"), rejected(QueryKeyForbidden)),
        (format!("{base}&zz:qq=1"), rejected(QueryKeyForbidden)),
        (format!("{base}&"), rejected(QueryKeyForbidden)),
        (
            format!("postgres://{user}@h/%zz?{FLOOR}"),
            rejected(EncodingInvalid),
        ),
        (
            format!("postgres://{user}@h/{db}?sslmode=verify-full&sslrootcert=/a%00"),
            rejected(EncodingInvalid),
        ),
        (format!("{base} "), rejected(MalformedUrl)),
        (at(&format!("{user}@x@h/{db}")), rejected(MalformedUrl)),
        // an unencoded `?` in a password moves its tail into the query
        (at(&format!("u:zz?qq=1@h/{db}")), rejected(MalformedUrl)),
    ]
}

fn assert_shared(mode: Mode, user: &str, db: &str) {
    let cases = shared_grammar_cases(user, db);
    let cases: Vec<(&str, ConfigError)> = cases
        .iter()
        .map(|(url, err)| (url.as_str(), err.clone()))
        .collect();
    assert_refusals(mode, &cases);
}

#[test]
fn host_mode_enforces_the_closed_grammar() {
    assert_shared(HOST, "u", "m");
}

#[test]
fn superuser_mode_enforces_the_closed_grammar() {
    assert_shared(Mode::Superuser, "u", "m");
}

#[test]
fn harness_mode_enforces_the_closed_grammar() {
    assert_shared(Mode::Harness, "u", "postgres");
}

// --- per-mode rows ---

#[test]
fn host_mode_refusals() {
    use Reason::*;
    let socket = "postgres://u@/m?host=/run/pg";
    let tcp_url = "postgres://u@127.0.0.1/m";
    assert_refusals(
        HOST,
        &[
            ("postgres://u:secret@h/d", rejected(PasswordInUrl)),
            ("postgres://u:@h/d", rejected(PasswordInUrl)),
            ("postgres://:secret@h/d", rejected(PasswordInUrl)),
            (
                "postgres://u@h/d?password=secret",
                rejected_key(QueryKeyForbidden, "password"),
            ),
            ("postgres://u@h1,h2/d", rejected(MultiHost)),
            (tcp_url, rejected(SslmodeBelowFloor)),
            (
                "postgres://u@127.0.0.1/m?sslmode=require",
                rejected(SslmodeBelowFloor),
            ),
            // with a CA present, only the mode stands between this and a connect
            (
                "postgres://u@127.0.0.1/m?sslmode=require&sslrootcert=/p",
                rejected(SslmodeBelowFloor),
            ),
            (
                "postgres://u@127.0.0.1/m?sslmode=verify-ca&sslrootcert=/p",
                rejected(SslmodeBelowFloor),
            ),
            (
                "postgres://u@127.0.0.1/m?sslmode=VERIFY-FULL&sslrootcert=/p",
                rejected(SslmodeBelowFloor),
            ),
            (
                "postgres://u@127.0.0.1/m?sslmode=verify-full",
                rejected(SslrootcertMissing),
            ),
            (
                "postgres://u@127.0.0.1/m?sslmode=verify-full&sslrootcert=",
                rejected(SslrootcertMissing),
            ),
            (socket, rejected(PasswordOverSocket)),
            (
                "postgres://u@/m?host=/run/pg&sslmode=zzqq",
                rejected(SslmodeInvalid),
            ),
            ("postgres://u@/m?host=relative", rejected(HostInvalid)),
            ("postgres://u@/m?host=", rejected(HostMissing)),
            ("postgres://u@/m?host=/a,/b", rejected(MultiHost)),
            ("postgres://u@h", rejected(DatabaseMissing)),
            ("postgres://u@h/", rejected(DatabaseMissing)),
            (
                "",
                ConfigError::NotConfigured {
                    missing: Missing::Url,
                },
            ),
        ],
    );
    assert_refusals(
        HOST_NO_FILE,
        &[(
            &format!("{tcp_url}?{FLOOR}"),
            ConfigError::NotConfigured {
                missing: Missing::PasswordFile,
            },
        )],
    );
}

#[test]
fn superuser_mode_refusals() {
    use Reason::*;
    assert_refusals(
        Mode::Superuser,
        &[
            ("postgres://u@/postgres?host=/tmp", rejected(SocketUrl)),
            ("postgres://u:secret@h/d", rejected(PasswordInUrl)),
            (
                "postgres://u@h/d?password=x",
                rejected_key(QueryKeyForbidden, "password"),
            ),
            (
                "postgres://u@h/d?sslmode=require&sslrootcert=/ca",
                rejected(SslmodeBelowFloor),
            ),
            ("postgres://u@h/d", rejected(SslmodeBelowFloor)),
            (
                "postgres://u@h/d?sslmode=verify-full",
                rejected(SslrootcertMissing),
            ),
            ("postgres://u@h?x=1", rejected_key(QueryKeyForbidden, "x")),
            ("postgres://u@h", rejected(DatabaseMissing)),
            ("postgres://u@h/", rejected(DatabaseMissing)),
        ],
    );
}

#[test]
fn harness_mode_refusals() {
    use Reason::*;
    assert_refusals(
        Mode::Harness,
        &[
            ("postgres://h:pw@/postgres?host=/tmp", rejected(SocketUrl)),
            (
                &format!("postgres://h:pw@127.0.0.1/mnemra?{FLOOR}"),
                rejected(HarnessDatabase),
            ),
            (
                &format!("postgres://h:pw@127.0.0.1?{FLOOR}"),
                rejected(HarnessDatabase),
            ),
            (
                "postgres://h:pw@127.0.0.1/postgres?sslmode=require",
                rejected(SslmodeBelowFloor),
            ),
            (
                "postgres://h:pw@127.0.0.1/postgres?sslmode=verify-full",
                rejected(SslrootcertMissing),
            ),
            (
                "postgres://h:pw@127.0.0.1/postgres?sslmode=verify-full&sslrootcert=/ca&sslmode=require",
                rejected_key(DuplicateKey, "sslmode"),
            ),
        ],
    );
}

#[test]
fn sentinel_mode_refusals() {
    use Reason::*;
    assert_refusals(
        Mode::Sentinel,
        &[
            // the five R-0120-f(ii) seeds
            ("postgres://u@127.0.0.1:15432/x", rejected(PortInvalid)),
            (
                "postgres://u@127.0.0.1:1/x?port=1",
                rejected_key(QueryKeyForbidden, "port"),
            ),
            (
                "postgres://u@127.0.0.1:1/x?host=/tmp",
                rejected_key(QueryKeyForbidden, "host"),
            ),
            (
                "postgres://u@127.0.0.1:1,db.example:5432/x",
                rejected(MultiHost),
            ),
            ("postgres://u@localhost:5432/realdb", rejected(HostInvalid)),
            // one per refusal reason
            ("mysql://u@127.0.0.1:1/x", rejected(SchemeForbidden)),
            ("postgres://u@localhost:1/x", rejected(HostInvalid)),
            ("postgres://u@[::1]:1/x", rejected(HostInvalid)),
            ("postgres://u@127.0.0.1/x", rejected(PortInvalid)),
            ("postgres://u@127.0.0.1:01/x", rejected(PortInvalid)),
            ("postgres://u@127.0.0.1:1", rejected(DatabaseInvalid)),
            ("postgres://u@127.0.0.1:1/", rejected(DatabaseInvalid)),
            ("postgres://u@127.0.0.1:1/a-b", rejected(DatabaseInvalid)),
            ("postgres://u@127.0.0.1:1/a%62", rejected(DatabaseInvalid)),
            ("postgres://u@127.0.0.1:1/x#f", rejected(FragmentForbidden)),
            ("postgres://u@127.0.0.1:1/x?", rejected(QueryKeyForbidden)),
            (
                "postgres://u@127.0.0.1:1/x?sslmode=a&sslmode=b",
                rejected_key(QueryKeyForbidden, "sslmode"),
            ),
            ("postgres://@127.0.0.1:1/x", rejected(MalformedUrl)),
            ("postgres://a,b@127.0.0.1:1/x", rejected(MalformedUrl)),
            ("postgres://a@b@127.0.0.1:1/x", rejected(MalformedUrl)),
        ],
    );
}

/// A relative trust anchor would depend on the working directory, so it is
/// refused wherever it is written, on a socket URL too.
#[test]
fn every_connecting_mode_refuses_a_relative_sslrootcert() {
    for (mode, db) in [
        (HOST, "m"),
        (Mode::Superuser, "m"),
        (Mode::Harness, "postgres"),
    ] {
        for path in ["ca.pem", "./ca.pem", "certs/ca.pem", "..%2Fca.pem"] {
            let url = format!("postgres://u@127.0.0.1/{db}?sslmode=verify-full&sslrootcert={path}");
            assert_refusals(mode, &[(&url, rejected(Reason::SslrootcertRelative))]);
        }
    }
    assert_refusals(
        HOST_NO_FILE,
        &[(
            "postgres://u@/m?host=/run/pg&sslrootcert=ca.pem",
            rejected(Reason::SslrootcertRelative),
        )],
    );
    assert_eq!(
        rejected(Reason::SslrootcertRelative).to_string(),
        r#"config_rejected { reason: "sslrootcert_relative" }"#
    );
}

// --- admit cases ---

#[test]
fn host_mode_admits_tcp_at_the_floor() {
    for (authority, host, port) in [
        ("127.0.0.1", "127.0.0.1", 5432),
        ("db.example:6000", "db.example", 6000),
        ("my_db-1", "my_db-1", 5432),
        ("[::1]:5433", "::1", 5433),
        ("10.1.2.3", "10.1.2.3", 5432),
        ("1.db-x.example", "1.db-x.example", 5432),
        ("node-1", "node-1", 5432),
    ] {
        for scheme in ["postgres", "postgresql"] {
            let t = target(&format!("{scheme}://u@{authority}/m?{FLOOR}"), HOST);
            assert_eq!(t.transport(), &tcp(host), "{authority}");
            assert_eq!((t.user(), t.port(), t.database()), ("u", port, "m"));
        }
    }
    let t = target(&format!("postgres://u@h/m?port=6001&{FLOOR}"), HOST);
    assert_eq!(t.port(), 6001);
}

#[test]
fn host_mode_admits_a_peer_socket_without_a_password_file() {
    let t = target(
        "postgres://mnemra@/mnemra?host=/var/run/postgresql",
        HOST_NO_FILE,
    );
    assert_eq!(
        t.transport(),
        &Transport::Socket {
            dir: "/var/run/postgresql".into()
        }
    );
    assert_eq!(
        (t.user(), t.port(), t.database()),
        ("mnemra", 5432, "mnemra")
    );
}

#[test]
fn classification_comes_from_the_parsed_fields_not_the_url_text() {
    // "host=/" inside a value does not make a socket target
    let t = target(
        "postgres://u@127.0.0.1/m?sslmode=verify-full&sslrootcert=/host=/x@y",
        HOST,
    );
    assert_eq!(
        t.transport(),
        &Transport::Tcp {
            host: "127.0.0.1".into(),
            root_cert: "/host=/x@y".into(),
        }
    );
    // the key is matched after splitting, the value after percent-decoding
    let t = target("postgres://u@/m?host=%2Frun%2Fpg", HOST_NO_FILE);
    assert_eq!(
        t.transport(),
        &Transport::Socket {
            dir: "/run/pg".into()
        }
    );
}

#[test]
fn superuser_mode_admits_tcp_at_the_floor() {
    let t = target(
        &format!("postgres://su@127.0.0.1:5555/m?{FLOOR}"),
        Mode::Superuser,
    );
    assert_eq!(t.transport(), &tcp("127.0.0.1"));
    assert_eq!((t.user(), t.port()), ("su", 5555));
}

#[test]
fn harness_mode_admits_the_ci_harness_url_and_redacts_its_password() {
    let secret = "9f1c0a7b";
    let t = target(
        &format!("postgres://h:{secret}@127.0.0.1:5432/postgres?{FLOOR}"),
        Mode::Harness,
    );
    assert_eq!(t.transport(), &tcp("127.0.0.1"));
    assert_eq!((t.user(), t.database()), ("h", "postgres"));
    assert!(!format!("{t:?}").contains(secret));
    let options = format!("{:?}", t.connect_options(Some("other")));
    assert!(options.contains(&format!("password: Some(\"{secret}\")")));
    assert!(!options.contains("Some(\"other\")"));
}

/// The sentinel literals live in other test files; the `contains` check keeps
/// these copies from drifting away from them.
#[test]
fn sentinel_mode_admits_the_three_literals_in_the_tree() {
    let literals = [
        (
            include_str!("../../../tests/health_listener.rs"),
            "postgres://health_red_test:health_red_test@127.0.0.1:1/health_red_test",
        ),
        (
            include_str!("../../../tests/coordination_failclosed.rs"),
            "postgres://coord_red_ac3:coord_red_ac3@127.0.0.1:1/coord_red_ac3",
        ),
        (
            include_str!("../../../tests/host_fn_allowlist_enforcement.rs"),
            "postgres://unused@127.0.0.1:1/unused",
        ),
    ];
    for (source, literal) in literals {
        assert!(source.contains(&format!("\"{literal}\"")), "{literal}");
        assert_eq!(parse(literal, Mode::Sentinel), Ok(ParsedUrl::Sentinel));
    }
    assert_eq!(
        parse("postgresql://127.0.0.1:1/x", Mode::Sentinel),
        Ok(ParsedUrl::Sentinel)
    );
}

// --- the options builder ---

#[test]
fn builder_sets_each_field_for_tcp() {
    let t = target(&format!("postgres://u@db.example:6000/m?{FLOOR}"), HOST);
    let options = t.connect_options(Some("from-file-1"));
    assert_eq!(options.get_host(), "db.example");
    assert_eq!(options.get_port(), 6000);
    assert_eq!(options.get_username(), "u");
    assert_eq!(options.get_database(), Some("m"));
    assert_eq!(options.get_socket(), None);
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    assert_eq!(options.get_application_name(), Some("mnemra-host"));
    assert_eq!(options.get_options(), None, "no search_path");
    let debug = format!("{options:?}");
    assert!(debug.contains("/ca.pem"));
    assert!(debug.contains("password: Some(\"from-file-1\")"));
}

#[test]
fn builder_never_sets_a_password_on_a_socket() {
    let t = target("postgres://u@/m?host=/run/pg", HOST_NO_FILE);
    let options = t.connect_options(Some("from-file-2"));
    assert_eq!(
        options.get_socket().map(PathBuf::as_path),
        Some(Path::new("/run/pg"))
    );
    assert_eq!(options.get_application_name(), Some("mnemra-host"));
    assert_eq!(options.get_options(), None);
    // the driver applies `ssl_mode` on a socket too, and defaults to `Prefer`
    assert!(matches!(options.get_ssl_mode(), PgSslMode::Disable));
    let debug = format!("{options:?}");
    assert!(!debug.contains("from-file-2"));
    assert!(debug.contains(r#"password: Some("")"#), "{debug}");
}

/// The driver's constructor seeds the password from `PGPASSWORD`, so the
/// builder sets one on every target, empty when it has none.
#[test]
fn builder_sets_an_empty_password_when_it_has_none() {
    let tcp_url = format!("postgres://u@h/m?{FLOOR}");
    for (url, mode) in [
        (tcp_url.as_str(), HOST),
        (tcp_url.as_str(), Mode::Superuser),
        ("postgres://u@/m?host=/run/pg", HOST_NO_FILE),
    ] {
        let debug = format!("{:?}", target(url, mode).connect_options(None));
        assert!(debug.contains(r#"password: Some("")"#), "{url}: {debug}");
    }
}

// --- decoding ---

#[test]
fn decode_is_strict_percent_decoding() {
    for (text, want) in [("a%40b", "a@b"), ("%C3%9F", "ß"), ("a+b", "a+b")] {
        assert_eq!(decode(text), Ok(want.to_string()), "{text}");
    }
    for text in ["%", "%4", "%4g", "%ff", "%0a"] {
        assert_eq!(
            decode(text),
            Err(rejected(Reason::EncodingInvalid)),
            "{text}"
        );
    }
}

#[test]
fn encoded_fields_reach_the_target_and_the_options_decoded() {
    let t = target(
        &format!("postgres://h%40x:p%40ss@127.0.0.1/postgres?{FLOOR}"),
        Mode::Harness,
    );
    assert_eq!(t.user(), "h@x");
    let options = t.connect_options(None);
    assert_eq!(options.get_username(), "h@x");
    assert!(format!("{options:?}").contains(r#"password: Some("p@ss")"#));

    let t = target(&format!("postgres://u@h/m%40n?{FLOOR}"), HOST);
    assert_eq!(t.database(), "m@n");
    assert_eq!(t.connect_options(None).get_database(), Some("m@n"));
}

/// An encoded `:` would carry a password into the user name, which is logged.
#[test]
fn a_decoded_user_holding_a_colon_is_a_password_in_the_url() {
    for (mode, db) in [
        (HOST, "m"),
        (Mode::Superuser, "m"),
        (Mode::Harness, "postgres"),
    ] {
        let url = format!("postgres://u%3Asecret@h/{db}?{FLOOR}");
        assert_refusals(mode, &[(&url, rejected(Reason::PasswordInUrl))]);
    }
}

/// A host that is neither a name nor a dotted IPv4 address is not left to the
/// resolver to interpret.
#[test]
fn every_connecting_mode_refuses_an_ambiguous_host() {
    for (mode, db) in [
        (HOST, "m"),
        (Mode::Superuser, "m"),
        (Mode::Harness, "postgres"),
    ] {
        let urls: Vec<String> = [
            "127.1",
            "2130706433",
            "0x7f.1",
            "256.1.1.1",
            "127.0.0.0x1",
            ".",
            "-",
            "a..b",
            "db.example.",
            "-a.example",
            "a-.example",
        ]
        .iter()
        .map(|host| format!("postgres://u@{host}/{db}?{FLOOR}"))
        .collect();
        let cases: Vec<(&str, ConfigError)> = urls
            .iter()
            .map(|url| (url.as_str(), rejected(Reason::HostInvalid)))
            .collect();
        assert_refusals(mode, &cases);
    }
}

/// R-0119-a: the driver's URL parser is never called. Checked on the module's
/// executable tokens, so comments and strings do not count.
#[test]
fn module_never_hands_url_text_to_the_driver() {
    use proc_macro2::{TokenStream, TokenTree};

    fn flatten(stream: TokenStream, out: &mut Vec<String>) {
        for tree in stream {
            match tree {
                TokenTree::Group(group) => flatten(group.stream(), out),
                other => out.push(other.to_string()),
            }
        }
    }

    let source: TokenStream = include_str!("../connection_url.rs")
        .parse()
        .expect("the module tokenizes");
    let mut tokens = Vec::new();
    flatten(source, &mut tokens);
    assert!(tokens.iter().any(|t| t == "PgConnectOptions"), "control");

    for banned in [
        "from_str",
        "from_url",
        "FromStr",
        "connect",
        "connect_lazy",
        "PgConnection",
        "PgPool",
        "PgPoolOptions",
    ] {
        assert!(!tokens.iter().any(|t| t == banned), "{banned}");
    }
    // `str::parse` can reach the driver's `FromStr` by inference, so each use
    // names its target type, and that type is not the driver's.
    for (i, token) in tokens.iter().enumerate() {
        if token != "parse" || (i > 0 && tokens[i - 1] == "fn") {
            continue;
        }
        let after: Vec<&str> = tokens[i + 1..].iter().take(4).map(String::as_str).collect();
        assert!(
            matches!(
                after.as_slice(),
                [":", ":", "<", "u16" | "Ipv4Addr" | "Ipv6Addr"]
            ),
            "untyped or unexpected parse: {after:?}"
        );
    }
    let constructors: Vec<&str> = tokens
        .windows(4)
        .filter(|w| w[0] == "PgConnectOptions" && w[1] == ":" && w[2] == ":")
        .map(|w| w[3].as_str())
        .collect();
    assert_eq!(constructors, ["new_without_pgpass"]);
    // A child module sits outside this scan, so each one is listed: `open` is
    // scanned below, `tests` is this file.
    let modules: Vec<&str> = tokens
        .windows(2)
        .filter(|w| w[0] == "mod")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(modules, ["open", "tests"]);

    // `open.rs` opens the connection, so it names the driver's connection
    // type. It takes a parsed target, and its one constructor takes options.
    let source: TokenStream = include_str!("open.rs").parse().expect("the file tokenizes");
    let mut tokens = Vec::new();
    flatten(source, &mut tokens);
    for banned in [
        "from_str",
        "from_url",
        "FromStr",
        "parse",
        "connect_lazy",
        "PgConnectOptions",
        "PgPool",
        "PgPoolOptions",
    ] {
        assert!(!tokens.iter().any(|t| t == banned), "{banned}");
    }
    // The one `connect` is the name of the function defined here.
    assert_eq!(tokens.iter().filter(|t| *t == "connect").count(), 1);
    let constructors: Vec<&str> = tokens
        .windows(4)
        .filter(|w| w[0] == "PgConnection" && w[1] == ":" && w[2] == ":")
        .map(|w| w[3].as_str())
        .collect();
    assert_eq!(constructors, ["connect_with"]);
}

// --- the no-echo property (R-0119-a, "without logging the offending value") ---

/// Seeded xorshift; the workspace has no property-testing crate.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Every atom holds a digit or a non-ASCII character; no refusal text does.
const ATOMS: &[&str] = &["Z9q", "7kV", "x4", "α", "ß", "%41", "%zz", "w0"];
/// What a password may hold unencoded. A query value may not hold `&`, which
/// by the grammar starts the next key.
const DELIMITERS: &[&str] = &["", "?", "#", "/", "@", ":", "=", "&", ",", "%"];
const VALUE_DELIMITERS: &[&str] = &["", "?", "/", "@", ":", "=", ",", "%"];

/// Two secrets with the same delimiters in the same places and different text.
fn secret_pair(rng: &mut Rng, delimiters: &[&str]) -> (String, String) {
    let (mut a, mut b) = (String::new(), String::new());
    for _ in 0..1 + rng.below(5) {
        let delimiter = delimiters[rng.below(delimiters.len())];
        let i = rng.below(ATOMS.len());
        a.push_str(ATOMS[i]);
        a.push_str(delimiter);
        // `%41` and `%zz` decode differently, so the pair swaps like for like
        b.push_str(if ATOMS[i].starts_with('%') {
            ATOMS[i]
        } else {
            ["Q8m", "3rT", "j2", "γ"][rng.below(4)]
        });
        b.push_str(delimiter);
    }
    (a, b)
}

#[test]
fn no_refusal_echoes_a_byte_of_a_password_or_query_value() {
    // `{}` is the secret. Each template is refused in every mode.
    const PASSWORD: &[&str] = &[
        "postgres://u:{}@h/d?frobnicate=1",
        "postgres://u:{}@h1,h2/postgres",
        "postgres://u:{}@127.0.0.1:1/postgres#f",
    ];
    const VALUE: &[&str] = &[
        "postgres://u@h/d?password={}",
        "postgres://u@h/d?hostaddr={}",
        "postgres://u@h/d?options={}",
        "postgres://u@h/d?frobnicate={}",
        "postgres://u@h/d?sslmode={}",
        "postgres://u@h/d?sslrootcert={}&sslrootcert={}",
        "postgres://u@h/d?port={}",
        "postgres://u@h/d?host={}",
        "postgres://u@h/d?sslmode=verify-full&sslrootcert={}#f",
        "postgres://u@h/d?password={}&password={}",
    ];
    let modes = [
        HOST,
        HOST_NO_FILE,
        Mode::Superuser,
        Mode::Harness,
        Mode::Sentinel,
    ];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let templates = PASSWORD
        .iter()
        .map(|t| (*t, DELIMITERS))
        .chain(VALUE.iter().map(|t| (*t, VALUE_DELIMITERS)));
    for (template, delimiters) in templates {
        for _ in 0..300 {
            let (a, b) = secret_pair(&mut rng, delimiters);
            for mode in modes {
                let url_a = template.replace("{}", &a);
                let url_b = template.replace("{}", &b);
                let err_a = parse(&url_a, mode).expect_err(&url_a);
                let err_b = parse(&url_b, mode).expect_err(&url_b);
                assert!(
                    matches!(err_a, ConfigError::Rejected { .. }),
                    "{mode:?} {url_a}: {err_a:?}"
                );
                assert_eq!(rendered(&err_a), rendered(&err_b), "{mode:?} {url_a}");
                assert!(
                    rendered(&err_a)
                        .chars()
                        .all(|c| c.is_ascii() && !c.is_ascii_digit()),
                    "{mode:?} {url_a}: {err_a:?}"
                );
            }
        }
    }
}

/// The wire forms the spec writes.
#[test]
fn refusals_render_in_the_spec_shape() {
    assert_eq!(
        parse("postgres://u@h/d?password=x", HOST)
            .expect_err("refused")
            .to_string(),
        r#"config_rejected { reason: "query_key_forbidden", key: "password" }"#
    );
    assert_eq!(
        parse("postgres://u:x@h/d", HOST)
            .expect_err("refused")
            .to_string(),
        r#"config_rejected { reason: "password_in_url" }"#
    );
    assert_eq!(
        parse(&format!("postgres://u@h/d?{FLOOR}"), HOST_NO_FILE)
            .expect_err("refused")
            .to_string(),
        r#"connection_not_configured { missing: "password_file" }"#
    );
    assert_eq!(
        parse("", HOST).expect_err("refused").to_string(),
        "connection_not_configured"
    );
}
