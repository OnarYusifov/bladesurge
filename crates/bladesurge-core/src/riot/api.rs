//! The local API of Riot Client.
//!
//! The core knows only the three uses and the types of their answers. The app
//! makes the HTTP calls, reads the fields and gives back these types. An
//! error holds no URL, no body and no password.

use std::fmt;

use zeroize::Zeroizing;

use super::lockfile::LockfilePassword;

/// The state of the sign-in, from `GET /rso-auth/v1/session`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionKind {
    /// The account is signed in.
    Authenticated,
    /// Riot Client waits for a user name and a password.
    NeedsCredentials,
    /// Riot Client waits for a second factor.
    NeedsMultifactor,
    /// Another state.
    Other,
}

/// The answer of the session call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionState {
    /// The state of the sign-in.
    pub kind: SessionKind,
    /// The value of `persistLogin`: the sign-in survives a restart.
    pub persist_login: bool,
}

/// The wrong form of a PUUID. The error does not show the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PuuidError;

/// The identifier of a Riot account (a PUUID).
///
/// The memory is erased on drop. The type has no `Display`. Its `Debug` shows
/// a placeholder. [`Puuid::expose`] gives the value.
#[derive(PartialEq, Eq)]
pub struct Puuid(Zeroizing<String>);

impl Puuid {
    /// The maximum length of a PUUID.
    pub const MAX_LEN: usize = 64;

    /// Examine the form: 1 to 64 characters, only ASCII letters, digits and
    /// `-`. The function copies the text into a buffer that erases itself.
    /// The caller erases its own copy.
    pub fn parse(text: &str) -> Result<Self, PuuidError> {
        let good = !text.is_empty()
            && text.len() <= Self::MAX_LEN
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if good {
            Ok(Self(Zeroizing::new(text.to_owned())))
        } else {
            Err(PuuidError)
        }
    }

    /// Give the value to the code that compares or stores it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Puuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Puuid(<hidden>)")
    }
}

/// The call that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiCall {
    /// The set-up of the connection.
    Connect,
    /// The state of the sign-in.
    SessionState,
    /// The identifier of the active account.
    ActivePuuid,
    /// The clean close.
    Quit,
}

/// The kind of an API failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiErrorKind {
    /// The client did not accept the connection.
    Unreachable,
    /// The client did not answer in time.
    Timeout,
    /// The connection closed during the call: a reset, an abort or an end of
    /// the stream. A close of Riot Client can cause this.
    Closed,
    /// The client answered with an HTTP status that is not a success.
    Status,
    /// The answer has not the expected form, or the field is missing.
    BadAnswer,
    /// Another failure.
    Other,
}

/// An API failure. It holds only the call and the kind, with a code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApiError {
    /// The call that failed.
    pub call: ApiCall,
    /// The kind of the failure.
    pub kind: ApiErrorKind,
    /// The HTTP status, if the client answered.
    pub status: Option<u16>,
    /// The code of the operating system, if there is one.
    pub os_code: Option<i32>,
}

/// The three uses of the local API of Riot Client.
pub trait RiotClientApi {
    /// `GET /rso-auth/v1/session`: read `type` and `persistLogin`.
    fn session_state(&self) -> Result<SessionState, ApiError>;

    /// Give the PUUID of the active account.
    ///
    /// The app reads `sub` from `GET /riot-client-auth/v1/userinfo`. If the
    /// answer has no `sub`, it reads `subject` from
    /// `GET /rso-auth/v1/authorization`. A value with a wrong form gives the
    /// kind `BadAnswer`.
    fn active_puuid(&self) -> Result<Puuid, ApiError>;

    /// `POST /process-control/v1/process/quit`: the clean close.
    fn quit(&self) -> Result<(), ApiError>;
}

/// The way to connect to Riot Client with the data of the lockfile.
pub trait ApiConnector {
    /// Make a client for `https://127.0.0.1:<port>` with the user `riot` and
    /// the password. Make no call yet. The client must not keep the password
    /// longer than its own life.
    fn connect<'a>(
        &'a self,
        port: u16,
        password: &LockfilePassword,
    ) -> Result<Box<dyn RiotClientApi + 'a>, ApiError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_puuid_is_accepted() {
        let puuid = Puuid::parse("00000000-0000-4000-8000-000000000000").expect("parse");
        assert_eq!(puuid.expose(), "00000000-0000-4000-8000-000000000000");
        assert!(Puuid::parse("a").is_ok());
        assert!(Puuid::parse(&"a".repeat(64)).is_ok());
    }

    #[test]
    fn a_wrong_puuid_is_refused() {
        for text in [
            "",
            "with space",
            "with/slash",
            "dot.dot",
            "line\n",
            "umlaut-\u{e4}",
        ] {
            assert_eq!(Puuid::parse(text).unwrap_err(), PuuidError, "{text:?}");
        }
        assert!(Puuid::parse(&"a".repeat(65)).is_err());
    }

    #[test]
    fn the_puuid_shows_no_value() {
        let puuid = Puuid::parse("00000000-0000-4000-8000-000000000000").expect("parse");
        assert!(!format!("{puuid:?}").contains("0000-4000"));
        let error = Puuid::parse("bad value 0000-4000").unwrap_err();
        assert!(!format!("{error:?}").contains("0000-4000"));
    }
}
