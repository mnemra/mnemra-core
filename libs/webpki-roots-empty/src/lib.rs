//! The `webpki-roots` interface `sqlx` reads, with nothing in it (#4161 T2a;
//! V0 R-0117-f(i)).
//!
//! **Contract.** [`TLS_SERVER_ROOTS`] stays empty. `sqlx` starts its root store
//! from this slice and then adds the file `sslrootcert` names, so an entry here
//! would be a CA trusted beside the operator's. The test
//! `public_root_store_is_empty` in `mnemra-host` fails on any entry.

use rustls_pki_types::TrustAnchor;

/// No public trust anchors.
pub const TLS_SERVER_ROOTS: &[TrustAnchor<'static>] = &[];
