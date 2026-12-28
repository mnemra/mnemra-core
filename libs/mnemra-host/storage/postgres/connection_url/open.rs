//! Opens a connection from a parsed target (#4161 T2a).
//!
//! Apart from the parser so that the file which reads URL text names no driver
//! connection call. This one sees a [`ConnectionTarget`] and never the URL.

use super::ConnectionTarget;
use sqlx::Connection;
use sqlx::postgres::PgConnection;

impl ConnectionTarget {
    /// Open one connection to this target, from [`Self::connect_options`].
    ///
    /// **No deadline:** this waits as long as the server takes, so the caller
    /// must set one.
    ///
    /// **Limit:** on a socket target this sends its first byte without the peer
    /// check that V0 R-0119-c wants first; #4161 plan task T11 adds that check.
    ///
    /// # Errors
    ///
    /// The driver's error. A server certificate that fails verification arrives
    /// as `sqlx::Error::Io` wrapping the `rustls` error, not as
    /// `sqlx::Error::Tls`.
    pub async fn connect(&self, file_password: Option<&str>) -> Result<PgConnection, sqlx::Error> {
        PgConnection::connect_with(&self.connect_options(file_password)).await
    }
}
