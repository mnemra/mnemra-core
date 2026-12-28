//! The driver's TLS, proven against a listener inside the test (V0 R-0117-f(i),
//! R-0119-a, R-0119-c, R-0119-d; #4161 plan task T2a). No Postgres.
//!
//! Every connection goes through the library: T2's parser, then
//! `ConnectionTarget::connect`. Certificates are generated per run.
//!
//! A refused certificate reaches the caller as `sqlx::Error::Io` wrapping the
//! `rustls` error, not as `sqlx::Error::Tls`: `sqlx` reports a failed handshake
//! as the I/O error `rustls` returned it. Asserting the `rustls` error also
//! fails these tests if any crate turns on `sqlx`'s native-tls feature, which
//! `sqlx` would use instead, with the operating system's roots.

use mnemra_host::storage::postgres::connection_url::{ConnectionTarget, Mode, ParsedUrl, parse};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, DnType, IsCa, KeyPair};
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::{CertificateError, ServerConfig, ServerConnection, StreamOwned};
use sqlx::postgres::PgSslMode;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

/// The `SSLRequest` message: length 8, request code 80877103.
const SSL_REQUEST: [u8; 8] = [0, 0, 0, 8, 0x04, 0xd2, 0x16, 0x2f];
/// Protocol version 3.0, the code of a startup message.
const PROTOCOL_3: [u8; 4] = [0, 3, 0, 0];
/// `AuthenticationOk` then `ReadyForQuery` (idle).
const ACCEPT_SESSION: [u8; 15] = [b'R', 0, 0, 0, 8, 0, 0, 0, 0, b'Z', 0, 0, 0, 5, b'I'];
const WAIT: Duration = Duration::from_secs(20);

#[test]
fn public_root_store_is_empty() {
    // V0 R-0117-f(i): the operator-supplied CA is the only trust anchor. The
    // driver starts its root store from this slice.
    // Limit: this reads the dev-dependency's resolution, not what sqlx-core links.
    assert_eq!(webpki_roots::TLS_SERVER_ROOTS.len(), 0);
}

// ---- certificates -----------------------------------------------------------

type Ca = CertifiedIssuer<'static, KeyPair>;

fn certificate_authority(common_name: &str) -> Ca {
    let mut params = CertificateParams::new(Vec::<String>::new()).expect("CA params");
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params
        .distinguished_name
        .push(DnType::CommonName, common_name);
    let key = KeyPair::generate().expect("CA key");
    CertifiedIssuer::self_signed(params, key).expect("CA certificate")
}

/// A server configuration whose certificate `ca` signed for `subject_alt_name`.
fn server_config(ca: &Ca, subject_alt_name: &str) -> Arc<ServerConfig> {
    let params =
        CertificateParams::new(vec![subject_alt_name.to_string()]).expect("server cert params");
    let key = KeyPair::generate().expect("server key");
    let cert = params.signed_by(&key, ca).expect("server certificate");
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("protocol versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .expect("server TLS config");
    Arc::new(config)
}

/// `ca`'s certificate in a file of its own, for `sslrootcert`.
fn ca_file(ca: &Ca) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("ca.pem");
    std::fs::write(&path, ca.pem()).expect("write CA file");
    (dir, path)
}

// ---- listeners --------------------------------------------------------------

/// Accept one TCP connection, or give up after `WAIT` so no test hangs.
fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).expect("nonblocking");
    let deadline = Instant::now() + WAIT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).expect("blocking");
                stream.set_read_timeout(Some(WAIT)).expect("read timeout");
                return stream;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("no connection reached the listener: {e}"),
        }
    }
}

/// Run `serve` on one connection to a fresh loopback port.
fn listen<T: Send + 'static>(
    serve: impl FnOnce(TcpStream) -> T + Send + 'static,
) -> (u16, Receiver<T>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let (tx, rx) = channel();
    thread::spawn(move || tx.send(serve(accept(&listener))));
    (port, rx)
}

fn first_eight(stream: &mut impl Read) -> [u8; 8] {
    let mut bytes = [0u8; 8];
    stream.read_exact(&mut bytes).expect("eight bytes");
    bytes
}

/// One startup-shaped message, length word included.
fn read_message(stream: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut length = [0u8; 4];
    stream.read_exact(&mut length)?;
    let total = u32::from_be_bytes(length) as usize;
    if !(8..=10_000).contains(&total) {
        return Err(std::io::Error::new(
            ErrorKind::InvalidData,
            format!("implausible message length {total}"),
        ));
    }
    let mut message = vec![0u8; total];
    message[..4].copy_from_slice(&length);
    stream.read_exact(&mut message[4..])?;
    Ok(message)
}

struct TlsHeard {
    first: [u8; 8],
    /// Whether the listener's side of the TLS handshake finished. Until it has,
    /// no application data from the client can have been read.
    handshake_complete: bool,
    /// The first message decrypted from the TLS session, or why there is none.
    startup: std::io::Result<Vec<u8>>,
}

/// Answer `S`, run the server side of TLS, and accept a session that starts.
fn listen_tls(config: Arc<ServerConfig>) -> (u16, Receiver<TlsHeard>) {
    listen(move |mut stream| {
        let first = first_eight(&mut stream);
        stream.write_all(b"S").expect("answer S");
        let session = ServerConnection::new(config).expect("server session");
        let mut tls = StreamOwned::new(session, stream);
        let startup = read_message(&mut tls);
        if startup.is_ok() {
            tls.write_all(&ACCEPT_SESSION).expect("accept session");
            tls.flush().expect("flush");
        }
        TlsHeard {
            first,
            handshake_complete: !tls.conn.is_handshaking(),
            startup,
        }
    })
}

fn heard<T>(rx: &Receiver<T>) -> T {
    rx.recv_timeout(WAIT).expect("the listener reported")
}

/// TLS was asked for, and the client closed before the handshake finished.
/// A length-check error in `read_message` needs a finished handshake, so it
/// cannot pass here, and neither can a read that timed out.
///
/// No alert is expected. `rustls` queues one behind a `ChangeCipherSpec` and
/// makes one last write; `sqlx`'s socket adapter writes one buffer per call, so
/// the listener sees the close alone.
fn assert_refused_before_startup(heard: TlsHeard) {
    assert_eq!(heard.first, SSL_REQUEST);
    assert!(!heard.handshake_complete, "the handshake finished");
    let error = heard.startup.expect_err("no startup message");
    assert_eq!(error.kind(), ErrorKind::UnexpectedEof, "{error:?}");
}

// ---- client -----------------------------------------------------------------

fn target(url: &str, password_file_configured: bool) -> ConnectionTarget {
    let mode = Mode::Host {
        password_file_configured,
    };
    match parse(url, mode).expect("the URL is admitted") {
        ParsedUrl::Connect(target) => target,
        ParsedUrl::Sentinel => panic!("a host URL is not a sentinel"),
    }
}

fn tcp_target(host: &str, port: u16, root_cert: &std::path::Path) -> ConnectionTarget {
    let url = format!(
        "postgres://mnemra@{host}:{port}/mnemra?sslmode=verify-full&sslrootcert={}",
        root_cert.display()
    );
    target(&url, true)
}

/// Connect once and drop the connection, keeping only the outcome.
async fn connect(target: &ConnectionTarget) -> Result<(), sqlx::Error> {
    let password = uuid::Uuid::new_v4().to_string();
    tokio::time::timeout(WAIT, target.connect(Some(&password)))
        .await
        .expect("the connection attempt ended")
        .map(drop)
}

fn refused_certificate(outcome: Result<(), sqlx::Error>) -> CertificateError {
    let Err(sqlx::Error::Io(io)) = outcome else {
        panic!("expected the driver's handshake error, got {outcome:?}");
    };
    match io.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>()) {
        Some(rustls::Error::InvalidCertificate(reason)) => reason.clone(),
        other => panic!("expected a certificate refusal, got {other:?} from {io:?}"),
    }
}

/// The parameters of a startup message, in order.
fn startup_parameters(message: &[u8]) -> Vec<(&str, &str)> {
    assert_eq!(message[4..8], PROTOCOL_3, "a startup message");
    let mut words = message[8..]
        .split(|&b| b == 0)
        .map(|w| std::str::from_utf8(w).expect("UTF-8 parameter"));
    let mut parameters = Vec::new();
    while let Some(key) = words.next().filter(|key| !key.is_empty()) {
        parameters.push((key, words.next().expect("a value for every key")));
    }
    parameters
}

fn assert_startup_is_ours(message: &[u8]) {
    let parameters = startup_parameters(message);
    for expected in [
        ("user", "mnemra"),
        ("database", "mnemra"),
        ("application_name", "mnemra-host"),
    ] {
        assert!(
            parameters.contains(&expected),
            "{expected:?} missing from {parameters:?}"
        );
    }
}

// ---- TCP --------------------------------------------------------------------

#[tokio::test]
async fn verify_full_sends_the_startup_message_inside_tls() {
    // Given a server certificate for 127.0.0.1 signed by the configured CA
    let ca = certificate_authority("driver-tls CA");
    let (_dir, root_cert) = ca_file(&ca);
    let (port, rx) = listen_tls(server_config(&ca, "127.0.0.1"));
    // When the host connects with sslmode=verify-full
    let outcome = connect(&tcp_target("127.0.0.1", port, &root_cert)).await;
    // Then TLS is asked for first, and the session starts inside it
    let heard = heard(&rx);
    assert_eq!(heard.first, SSL_REQUEST);
    assert!(heard.handshake_complete);
    assert_startup_is_ours(&heard.startup.expect("a startup message inside TLS"));
    outcome.expect("the handshake and the session complete");
}

#[tokio::test]
async fn verify_full_accepts_a_certificate_naming_the_configured_hostname() {
    // Given a server certificate for the DNS name `localhost`
    let ca = certificate_authority("driver-tls CA");
    let (_dir, root_cert) = ca_file(&ca);
    let (port, rx) = listen_tls(server_config(&ca, "localhost"));
    // When the host connects to that name
    let outcome = connect(&tcp_target("localhost", port, &root_cert)).await;
    // Then the session starts inside TLS
    let heard = heard(&rx);
    assert_eq!(heard.first, SSL_REQUEST);
    assert!(heard.handshake_complete);
    assert_startup_is_ours(&heard.startup.expect("a startup message inside TLS"));
    outcome.expect("the handshake and the session complete");
}

#[tokio::test]
async fn a_certificate_from_another_ca_is_refused() {
    // Given sslrootcert names a CA that did not sign the server certificate
    let signer = certificate_authority("driver-tls signing CA");
    let configured = certificate_authority("driver-tls other CA");
    let (_dir, root_cert) = ca_file(&configured);
    let (port, rx) = listen_tls(server_config(&signer, "127.0.0.1"));
    // When the host connects
    let outcome = connect(&tcp_target("127.0.0.1", port, &root_cert)).await;
    // Then the handshake fails and no startup message is read
    assert_eq!(
        refused_certificate(outcome),
        CertificateError::UnknownIssuer
    );
    assert_refused_before_startup(heard(&rx));
}

#[tokio::test]
async fn a_certificate_for_another_host_is_refused() {
    // Given the right CA signed a certificate that does not name the host
    let ca = certificate_authority("driver-tls CA");
    let (_dir, root_cert) = ca_file(&ca);
    let (port, rx) = listen_tls(server_config(&ca, "db.example.invalid"));
    // When the host connects to 127.0.0.1
    let outcome = connect(&tcp_target("127.0.0.1", port, &root_cert)).await;
    // Then the handshake fails on the name and no startup message is read
    let reason = refused_certificate(outcome);
    assert!(
        matches!(
            reason,
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
        ),
        "refused for {reason:?}"
    );
    assert_refused_before_startup(heard(&rx));
}

#[tokio::test]
async fn a_server_without_tls_is_refused_and_hears_nothing_in_clear() {
    // Given a listener that answers the SSLRequest with `N`
    let ca = certificate_authority("driver-tls CA");
    let (_dir, root_cert) = ca_file(&ca);
    let (port, rx) = listen(|mut stream| {
        let first = first_eight(&mut stream);
        stream.write_all(b"N").expect("answer N");
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).expect("the client closed");
        (first, rest)
    });
    // When the host connects
    let outcome = connect(&tcp_target("127.0.0.1", port, &root_cert)).await;
    // Then it refuses, having sent the SSLRequest and nothing else
    let Err(sqlx::Error::Tls(refusal)) = outcome else {
        panic!("expected a TLS refusal, got {outcome:?}");
    };
    assert_eq!(refusal.to_string(), "server does not support TLS");
    assert_eq!(heard(&rx), (SSL_REQUEST, Vec::new()));
}

// ---- unix socket ------------------------------------------------------------

#[tokio::test]
async fn a_socket_connection_starts_with_the_startup_message() {
    // Given a listener on a unix socket. `/tmp` keeps the path inside the
    // socket-address limit, which a long TMPDIR would pass.
    let dir = tempfile::Builder::new()
        .prefix("mnemra-tls-")
        .tempdir_in("/tmp")
        .expect("socket directory");
    let listener = UnixListener::bind(dir.path().join(".s.PGSQL.5432")).expect("bind socket");
    let (tx, rx) = channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        stream.set_read_timeout(Some(WAIT)).expect("read timeout");
        let message = read_message(&mut stream).expect("a first message");
        // Only a startup message is answered; an SSLRequest fails the client.
        if message != SSL_REQUEST {
            stream.write_all(&ACCEPT_SESSION).expect("accept session");
        }
        tx.send(message)
    });
    let url = format!("postgres://mnemra@/mnemra?host={}", dir.path().display());
    let target = target(&url, false);
    // The driver's default is `Prefer`, which asks for TLS.
    assert!(matches!(
        target.connect_options(None).get_ssl_mode(),
        PgSslMode::Disable
    ));
    // When the host connects
    let outcome = connect(&target).await;
    // Then the first bytes are a startup message, never an SSLRequest
    assert_startup_is_ours(&heard(&rx));
    outcome.expect("the session completes");
}
