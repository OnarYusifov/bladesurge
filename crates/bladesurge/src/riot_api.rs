//! The local API of Riot Client, with `ureq`.
//!
//! The host is always `127.0.0.1`. The port comes from the lockfile. One
//! function ([`build_url`]) makes each URL, from a fixed path. No host, no
//! scheme and no path comes from outside.
//!
//! The password of the lockfile goes as the user info of the URL. `ureq` turns
//! the user info into the header `Authorization: Basic` (function
//! `SendRequest::do_send_request` of `ureq-proto`). `ureq` and the TLS code of
//! Windows keep their own copies of the password and of the answers. The app
//! cannot erase those copies.
//!
//! No error holds an `ureq` error text, a URL, a header or a body. Each failure
//! becomes an [`ApiError`] with the call, the kind, the status and a code.

use std::io::{self, Read};

use bladesurge_core::riot::api::{
    ApiCall, ApiConnector, ApiError, ApiErrorKind, Puuid, RiotClientApi, SessionKind, SessionState,
};
use bladesurge_core::riot::lockfile::LockfilePassword;
use bladesurge_core::riot::prompts::PhaseError;
use serde::{Deserialize, Deserializer};
use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::{TlsConfig, TlsProvider};
use ureq::{Agent, Error as UreqError};
use zeroize::Zeroizing;

use crate::config;

/// The fixed paths of the local API. No other path is possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiPath {
    /// `GET`: the sign-in state.
    Session,
    /// `GET`: the user information.
    UserInfo,
    /// `GET`: the authorization (the fallback for the identifier).
    Authorization,
    /// `POST`: the clean close.
    Quit,
    /// `GET`: the phase of the LoL client (the lockfile of the LoL client
    /// gives the port and the password).
    GameflowPhase,
}

impl ApiPath {
    fn path(self) -> &'static str {
        match self {
            Self::Session => config::API_PATH_SESSION,
            Self::UserInfo => config::API_PATH_USERINFO,
            Self::Authorization => config::API_PATH_AUTHORIZATION,
            Self::Quit => config::API_PATH_QUIT,
            Self::GameflowPhase => config::API_PATH_GAMEFLOW_PHASE,
        }
    }
}

/// Make the URL of a call: `https://127.0.0.1:<port><path>`.
///
/// With a password, the URL has the user info `riot:<password>@`. Such a URL
/// holds a secret. The result erases itself on drop. The caller must not log
/// it.
pub fn build_url(port: u16, path: ApiPath, password: Option<&str>) -> Zeroizing<String> {
    let host = config::API_HOST;
    let path = path.path();
    Zeroizing::new(match password {
        None => format!("https://{host}:{port}{path}"),
        Some(password) => format!(
            "https://{}:{password}@{host}:{port}{path}",
            config::API_USER
        ),
    })
}

/// Tell if a password can go into the user info of a URL unchanged. Only the
/// unreserved characters of a URL are allowed, so no escape is needed.
fn password_is_url_safe(password: &str) -> bool {
    !password.is_empty()
        && password
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~'))
}

/// The settings of the HTTP client.
///
/// - No proxy. `Config` reads a proxy from the environment by default. The
///   code sets `None`, so the password never goes to a proxy.
/// - No redirect. A redirect comes back as a status that is not a success.
/// - Only HTTPS. No cookie store: the `cookies` feature is off.
/// - No check of the certificate. This is a decision of Onar. It is safe
///   only because the host is always `127.0.0.1` and the port comes from the
///   lockfile of the client on this PC. Riot Client uses a certificate that
///   the system does not trust.
/// - An HTTP status is a value, not an error. The code maps it.
fn agent_config() -> Config {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .disable_verification(true)
        .build();
    Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .https_only(true)
        .http_status_as_error(false)
        .timeout_global(Some(config::API_TIMEOUT))
        .tls_config(tls)
        .build()
}

/// Make an API error without a status.
fn failure(call: ApiCall, kind: ApiErrorKind, os_code: Option<i32>) -> ApiError {
    ApiError {
        call,
        kind,
        status: None,
        os_code,
    }
}

/// Map an I/O error. Only the kind and the code are used.
fn map_io(call: ApiCall, error: &io::Error) -> ApiError {
    let kind = match error.kind() {
        io::ErrorKind::ConnectionRefused => ApiErrorKind::Unreachable,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => ApiErrorKind::Timeout,
        io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::UnexpectedEof => ApiErrorKind::Closed,
        _ => ApiErrorKind::Other,
    };
    failure(call, kind, error.raw_os_error())
}

/// Map an `ureq` error. The code looks at the variant only. It never formats
/// the error.
fn map_ureq(call: ApiCall, error: &UreqError) -> ApiError {
    match error {
        UreqError::Io(error) => map_io(call, error),
        UreqError::Timeout(_) => failure(call, ApiErrorKind::Timeout, None),
        UreqError::HostNotFound | UreqError::ConnectionFailed => {
            failure(call, ApiErrorKind::Unreachable, None)
        }
        UreqError::BodyExceedsLimit(_) => failure(call, ApiErrorKind::BadAnswer, None),
        _ => failure(call, ApiErrorKind::Other, None),
    }
}

/// A text that erases itself on drop. It holds a value of an answer that can
/// be a secret.
struct Secret(Zeroizing<String>);

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // A wrong type (a number, a list, `null`) gives an error here.
        String::deserialize(deserializer).map(|text| Self(Zeroizing::new(text)))
    }
}

/// The only fields of the session answer.
#[derive(Deserialize)]
struct SessionBody {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "persistLogin")]
    persist_login: Option<bool>,
}

/// The only field of the user information.
#[derive(Deserialize)]
struct UserInfoBody {
    sub: Secret,
}

/// The only field of the authorization answer.
#[derive(Deserialize)]
struct AuthorizationBody {
    subject: Secret,
}

/// The field of an answer that holds the PUUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PuuidField {
    /// `sub` of the user information.
    Sub,
    /// `subject` of the authorization.
    Subject,
}

/// Tell if the body is a JSON object. `serde` also reads a list as a struct,
/// so the code looks at the first character before it parses.
fn looks_like_object(body: &[u8]) -> bool {
    body.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{')
}

/// Read the state of the sign-in from the body of the session answer.
///
/// `persistLogin` can be missing when nobody is signed in. A missing value
/// then means `false`. A missing value for an account that is signed in is a
/// bad answer.
pub fn parse_session_state(body: &[u8]) -> Result<SessionState, ApiErrorKind> {
    if !looks_like_object(body) {
        return Err(ApiErrorKind::BadAnswer);
    }
    let parsed: SessionBody = serde_json::from_slice(body).map_err(|_| ApiErrorKind::BadAnswer)?;
    let kind = match parsed.kind.as_str() {
        "authenticated" => SessionKind::Authenticated,
        "needs_credentials" => SessionKind::NeedsCredentials,
        "needs_multifactor_verification" => SessionKind::NeedsMultifactor,
        _ => SessionKind::Other,
    };
    let persist_login = match (parsed.persist_login, kind) {
        (Some(value), _) => value,
        (None, SessionKind::Authenticated) => return Err(ApiErrorKind::BadAnswer),
        (None, _) => false,
    };
    Ok(SessionState {
        kind,
        persist_login,
    })
}

/// Read the PUUID from the body of an answer. The text of the field erases
/// itself after the check of its form.
pub fn parse_puuid_field(body: &[u8], field: PuuidField) -> Result<Puuid, ApiErrorKind> {
    if !looks_like_object(body) {
        return Err(ApiErrorKind::BadAnswer);
    }
    let text = match field {
        PuuidField::Sub => serde_json::from_slice::<UserInfoBody>(body).map(|parsed| parsed.sub),
        PuuidField::Subject => {
            serde_json::from_slice::<AuthorizationBody>(body).map(|parsed| parsed.subject)
        }
    }
    .map_err(|_| ApiErrorKind::BadAnswer)?;
    Puuid::parse(&text.0).map_err(|_| ApiErrorKind::BadAnswer)
}

/// Read the phase from an answer of the LoL client. The body is a JSON string,
/// for example `"ChampSelect"`. The function gives the text without quotes.
/// A phase is a short word: only letters and digits are good.
pub fn phase_from_answer(status: u16, body: &[u8]) -> Result<String, PhaseError> {
    if status != 200 {
        return Err(PhaseError);
    }
    let phase: String = serde_json::from_slice(body).map_err(|_| PhaseError)?;
    let good = !phase.is_empty()
        && phase.len() <= config::PHASE_MAX_LEN
        && phase.bytes().all(|byte| byte.is_ascii_alphanumeric());
    good.then_some(phase).ok_or(PhaseError)
}

/// `GET /lol-gameflow/v1/gameflow-phase` on the local API of the LoL client.
/// The port and the password come from the lockfile of the LoL client. Each
/// failure gives [`PhaseError`]. The call has the same settings as the calls
/// to Riot Client (see [`agent_config`]).
pub fn fetch_gameflow_phase(port: u16, password: &LockfilePassword) -> Result<String, PhaseError> {
    if !password_is_url_safe(password.expose()) {
        return Err(PhaseError);
    }
    let api = UreqApi {
        agent: Agent::new_with_config(agent_config()),
        port,
        password: Zeroizing::new(password.expose().to_owned()),
    };
    // The call kind is only a label of the error. The error is not used.
    let answer = api
        .get(ApiCall::SessionState, ApiPath::GameflowPhase)
        .map_err(|_| PhaseError)?;
    phase_from_answer(answer.status, &answer.body)
}

/// The way to connect with `ureq`.
pub struct UreqConnector;

impl ApiConnector for UreqConnector {
    fn connect<'a>(
        &'a self,
        port: u16,
        password: &LockfilePassword,
    ) -> Result<Box<dyn RiotClientApi + 'a>, ApiError> {
        if !password_is_url_safe(password.expose()) {
            return Err(failure(ApiCall::Connect, ApiErrorKind::Other, None));
        }
        Ok(Box::new(UreqApi {
            agent: Agent::new_with_config(agent_config()),
            port,
            password: Zeroizing::new(password.expose().to_owned()),
        }))
    }
}

/// A client of the local API. It keeps the password only for its own life.
struct UreqApi {
    agent: Agent,
    port: u16,
    password: Zeroizing<String>,
}

/// The status and the body of an answer.
struct Answer {
    status: u16,
    body: Zeroizing<Vec<u8>>,
}

impl UreqApi {
    fn uri(&self, call: ApiCall, path: ApiPath) -> Result<Uri, ApiError> {
        let url = build_url(self.port, path, Some(&self.password));
        Uri::try_from(url.as_str()).map_err(|_| failure(call, ApiErrorKind::Other, None))
    }

    fn read_body(
        call: ApiCall,
        response: &mut ureq::http::Response<ureq::Body>,
    ) -> Result<Zeroizing<Vec<u8>>, ApiError> {
        let max = config::API_MAX_BODY;
        // The buffer has its final size, so no old copy stays after a growth.
        let mut body = Zeroizing::new(Vec::with_capacity(max + 1));
        response
            .body_mut()
            .as_reader()
            .take(max as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|error| map_io(call, &error))?;
        if body.len() > max {
            return Err(failure(call, ApiErrorKind::BadAnswer, None));
        }
        Ok(body)
    }

    fn get(&self, call: ApiCall, path: ApiPath) -> Result<Answer, ApiError> {
        let uri = self.uri(call, path)?;
        let mut response = self
            .agent
            .get(uri)
            .call()
            .map_err(|error| map_ureq(call, &error))?;
        let status = response.status().as_u16();
        let body = Self::read_body(call, &mut response)?;
        Ok(Answer { status, body })
    }

    /// A `GET` that must give status 200 and a body.
    fn get_ok(&self, call: ApiCall, path: ApiPath) -> Result<Zeroizing<Vec<u8>>, ApiError> {
        let answer = self.get(call, path)?;
        if answer.status == 200 {
            Ok(answer.body)
        } else {
            Err(status_error(call, answer.status))
        }
    }
}

fn status_error(call: ApiCall, status: u16) -> ApiError {
    ApiError {
        call,
        kind: ApiErrorKind::Status,
        status: Some(status),
        os_code: None,
    }
}

impl RiotClientApi for UreqApi {
    fn session_state(&self) -> Result<SessionState, ApiError> {
        let call = ApiCall::SessionState;
        let body = self.get_ok(call, ApiPath::Session)?;
        parse_session_state(&body).map_err(|kind| failure(call, kind, None))
    }

    fn active_puuid(&self) -> Result<Puuid, ApiError> {
        let call = ApiCall::ActivePuuid;
        let first = self.get(call, ApiPath::UserInfo)?;
        if first.status == 200
            && let Ok(puuid) = parse_puuid_field(&first.body, PuuidField::Sub)
        {
            return Ok(puuid);
        }
        drop(first);
        // The fallback: the authorization answer has `subject`.
        let body = self.get_ok(call, ApiPath::Authorization)?;
        parse_puuid_field(&body, PuuidField::Subject).map_err(|kind| failure(call, kind, None))
    }

    /// `POST` with an empty body. A status 2xx is a success.
    ///
    /// Riot Client can close the connection while it handles the call. The
    /// error then has the kind `Closed` (a reset, an abort or an end of the
    /// stream). A close during the set-up of the TLS connection gives the same
    /// kind (the test `a_peer_that_closes_at_once_gives_closed` shows this),
    /// so the code cannot tell the two cases apart. The save logic does not
    /// trust this error: it waits for the exit of the processes and looks at
    /// the lockfile before it continues.
    fn quit(&self) -> Result<(), ApiError> {
        let call = ApiCall::Quit;
        let uri = self.uri(call, ApiPath::Quit)?;
        let mut response = self
            .agent
            .post(uri)
            .send_empty()
            .map_err(|error| map_ureq(call, &error))?;
        let status = response.status().as_u16();
        // Read the body so the connection ends clean. A failure here does not
        // change the result of the call.
        let _ = Self::read_body(call, &mut response);
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(status_error(call, status))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUUID: &str = "00000000-0000-4000-8000-000000000000";
    const TOKEN: &str = "synthetic-not-a-token";

    #[test]
    fn the_url_has_only_the_host_the_port_and_a_fixed_path() {
        let cases = [
            (
                ApiPath::Session,
                "https://127.0.0.1:50000/rso-auth/v1/session",
            ),
            (
                ApiPath::UserInfo,
                "https://127.0.0.1:50000/riot-client-auth/v1/userinfo",
            ),
            (
                ApiPath::Authorization,
                "https://127.0.0.1:50000/rso-auth/v1/authorization",
            ),
            (
                ApiPath::Quit,
                "https://127.0.0.1:50000/process-control/v1/process/quit",
            ),
            (
                ApiPath::GameflowPhase,
                "https://127.0.0.1:50000/lol-gameflow/v1/gameflow-phase",
            ),
        ];
        for (path, expected) in cases {
            assert_eq!(build_url(50000, path, None).as_str(), expected);
        }
    }

    #[test]
    fn the_port_is_in_the_url() {
        let url = build_url(1, ApiPath::Session, None);
        assert!(url.starts_with("https://127.0.0.1:1/"));
        let url = build_url(65535, ApiPath::Session, None);
        assert!(url.starts_with("https://127.0.0.1:65535/"));
    }

    #[test]
    fn the_password_is_the_user_info_of_the_url() {
        let url = build_url(50000, ApiPath::Quit, Some("synthetic-pw_1"));
        assert_eq!(
            url.as_str(),
            "https://riot:synthetic-pw_1@127.0.0.1:50000/process-control/v1/process/quit"
        );
        let uri = Uri::try_from(url.as_str()).expect("uri");
        assert_eq!(uri.host(), Some("127.0.0.1"));
        assert_eq!(uri.port_u16(), Some(50000));
        assert_eq!(uri.scheme_str(), Some("https"));
    }

    #[test]
    fn a_url_safe_password_is_accepted() {
        assert!(password_is_url_safe("aZ09-._~"));
        assert!(password_is_url_safe(&"a".repeat(64)));
    }

    #[test]
    fn a_password_with_other_characters_is_refused() {
        for password in [
            "", "a b", "a@b", "a:b", "a/b", "a?b", "a#b", "a%41", "a\u{e4}", "a\n",
        ] {
            assert!(!password_is_url_safe(password), "{password:?}");
        }
    }

    #[test]
    fn the_connector_refuses_an_unsafe_password() {
        let parsed =
            bladesurge_core::riot::lockfile::parse_lockfile("Riot Client:1:2:bad@password:https")
                .expect("lockfile");
        let error = UreqConnector
            .connect(2, &parsed.password)
            .err()
            .expect("error");
        assert_eq!(error.call, ApiCall::Connect);
        assert_eq!(error.kind, ApiErrorKind::Other);
    }

    #[test]
    fn the_connector_accepts_a_good_password_without_a_call() {
        let parsed = bladesurge_core::riot::lockfile::parse_lockfile(
            "Riot Client:1:2:synthetic-password:https",
        )
        .expect("lockfile");
        assert!(UreqConnector.connect(2, &parsed.password).is_ok());
    }

    #[test]
    fn the_agent_has_the_safe_settings() {
        let config = agent_config();
        assert!(config.proxy().is_none());
        assert!(config.https_only());
        assert_eq!(config.max_redirects(), 0);
        assert!(!config.max_redirects_will_error());
        assert!(!config.http_status_as_error());
        assert!(config.tls_config().disable_verification());
        assert_eq!(config.tls_config().provider(), TlsProvider::NativeTls);
        assert_eq!(config.timeouts().global, Some(config::API_TIMEOUT));
    }

    #[test]
    fn the_session_state_reads_each_type() {
        let cases = [
            ("authenticated", SessionKind::Authenticated),
            ("needs_credentials", SessionKind::NeedsCredentials),
            (
                "needs_multifactor_verification",
                SessionKind::NeedsMultifactor,
            ),
            ("something_new", SessionKind::Other),
        ];
        for (text, kind) in cases {
            let body = format!(r#"{{"type":"{text}","persistLogin":true,"x":1}}"#);
            let state = parse_session_state(body.as_bytes()).expect("parse");
            assert_eq!(
                state,
                SessionState {
                    kind,
                    persist_login: true
                }
            );
        }
    }

    #[test]
    fn the_session_state_reads_persist_login() {
        let body = br#"{"type":"authenticated","persistLogin":false}"#;
        assert!(!parse_session_state(body).expect("parse").persist_login);
        let body = br#"{"persistLogin":true,"type":"authenticated"}"#;
        assert!(parse_session_state(body).expect("parse").persist_login);
    }

    #[test]
    fn the_session_state_refuses_a_bad_answer() {
        let bad: [&[u8]; 8] = [
            b"",
            b"not json",
            b"[]",
            b"{}",
            br#"{"persistLogin":true}"#,
            br#"{"type":1,"persistLogin":true}"#,
            br#"{"type":"authenticated","persistLogin":"yes"}"#,
            // A signed-in account needs the value of `persistLogin`.
            br#"{"type":"authenticated"}"#,
        ];
        // A list is not an object, also if its values fit the fields.
        assert!(parse_session_state(br#"["authenticated",true]"#).is_err());
        for body in bad {
            assert_eq!(
                parse_session_state(body).unwrap_err(),
                ApiErrorKind::BadAnswer,
                "{}",
                String::from_utf8_lossy(body)
            );
        }
    }

    #[test]
    fn the_session_state_allows_a_missing_persist_login_when_not_signed_in() {
        let body = br#"{"type":"needs_credentials"}"#;
        let state = parse_session_state(body).expect("parse");
        assert_eq!(state.kind, SessionKind::NeedsCredentials);
        assert!(!state.persist_login);
    }

    fn userinfo() -> String {
        format!(r#"{{"sub":"{PUUID}","acct":{{"game_name":"x"}},"access_token":"{TOKEN}"}}"#)
    }

    #[test]
    fn the_puuid_is_read_from_sub() {
        let puuid = parse_puuid_field(userinfo().as_bytes(), PuuidField::Sub).expect("parse");
        assert_eq!(puuid.expose(), PUUID);
    }

    #[test]
    fn the_puuid_is_read_from_subject() {
        let body = format!(r#"{{"subject":"{PUUID}","token":"{TOKEN}"}}"#);
        let puuid = parse_puuid_field(body.as_bytes(), PuuidField::Subject).expect("parse");
        assert_eq!(puuid.expose(), PUUID);
    }

    #[test]
    fn the_puuid_field_is_the_one_that_was_asked() {
        // `subject` is not `sub`, and the other way round.
        let body = format!(r#"{{"subject":"{PUUID}"}}"#);
        assert!(parse_puuid_field(body.as_bytes(), PuuidField::Sub).is_err());
        assert!(parse_puuid_field(userinfo().as_bytes(), PuuidField::Subject).is_err());
    }

    #[test]
    fn the_puuid_refuses_a_bad_answer_without_a_value_in_the_error() {
        let wrong_form = format!(r#"{{"sub":"{TOKEN} {PUUID}!"}}"#);
        let bad: Vec<(Vec<u8>, PuuidField)> = vec![
            (b"".to_vec(), PuuidField::Sub),
            (b"not json".to_vec(), PuuidField::Sub),
            (b"{}".to_vec(), PuuidField::Sub),
            (br#"{"sub":null}"#.to_vec(), PuuidField::Sub),
            (br#"{"sub":42}"#.to_vec(), PuuidField::Sub),
            (br#"{"sub":["a"]}"#.to_vec(), PuuidField::Sub),
            (br#"{"sub":""}"#.to_vec(), PuuidField::Sub),
            (wrong_form.into_bytes(), PuuidField::Sub),
            (
                format!(r#"{{"subject":"{PUUID}{PUUID}{PUUID}"}}"#).into_bytes(),
                PuuidField::Subject,
            ),
            (format!(r#"["{PUUID}"]"#).into_bytes(), PuuidField::Subject),
        ];
        for (body, field) in bad {
            let error = parse_puuid_field(&body, field).unwrap_err();
            assert_eq!(error, ApiErrorKind::BadAnswer);
        }
    }

    /// A client for a port of this test. The port is not a port of Riot
    /// Client: the test makes the listener itself.
    fn test_api(port: u16) -> Box<dyn RiotClientApi + 'static> {
        let parsed = bladesurge_core::riot::lockfile::parse_lockfile(&format!(
            "Riot Client:1:{port}:synthetic-password:https"
        ))
        .expect("lockfile");
        Box::new(UreqApi {
            agent: Agent::new_with_config(agent_config()),
            port,
            password: Zeroizing::new(parsed.password.expose().to_owned()),
        })
    }

    #[test]
    fn a_refused_connection_gives_unreachable() {
        // Take a free port, then close the listener, so nothing listens.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.local_addr().expect("addr").port()
        };
        let api = test_api(port);
        let error = api.session_state().unwrap_err();
        assert_eq!(error.call, ApiCall::SessionState);
        assert_eq!(error.kind, ApiErrorKind::Unreachable);
        let error = api.quit().unwrap_err();
        assert_eq!(error.kind, ApiErrorKind::Unreachable);
    }

    #[test]
    fn a_peer_that_closes_at_once_gives_closed() {
        // The listener takes each connection and closes it at once. This is
        // not a TLS server. A close during the set-up of the TLS connection
        // gives the same error as a close after the request.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                drop(stream);
            }
        });
        let api = test_api(port);
        let error = api.session_state().unwrap_err();
        assert_eq!(error.kind, ApiErrorKind::Closed);
        // The two cases look the same. The save proves the close itself.
        let error = api.quit().unwrap_err();
        assert_eq!(error.kind, ApiErrorKind::Closed);
        thread.join().expect("thread");
    }

    #[test]
    fn an_io_error_maps_to_a_kind_and_a_code() {
        let error = map_io(
            ApiCall::Quit,
            &io::Error::from(io::ErrorKind::ConnectionRefused),
        );
        assert_eq!(error.kind, ApiErrorKind::Unreachable);
        let error = map_io(ApiCall::Quit, &io::Error::from(io::ErrorKind::TimedOut));
        assert_eq!(error.kind, ApiErrorKind::Timeout);
        let error = map_io(ApiCall::Quit, &io::Error::from_raw_os_error(10061));
        assert_eq!(error.os_code, Some(10061));
    }

    #[test]
    fn a_closed_connection_gives_closed() {
        for kind in [
            io::ErrorKind::ConnectionReset,
            io::ErrorKind::ConnectionAborted,
            io::ErrorKind::UnexpectedEof,
        ] {
            let error = map_io(ApiCall::Quit, &io::Error::from(kind));
            assert_eq!(error.kind, ApiErrorKind::Closed, "{kind:?}");
            let error = map_ureq(ApiCall::Quit, &UreqError::Io(io::Error::from(kind)));
            assert_eq!(error.kind, ApiErrorKind::Closed, "{kind:?}");
        }
        // The control: a refused connection and a timeout keep their kinds.
        let refused = io::Error::from(io::ErrorKind::ConnectionRefused);
        assert_eq!(
            map_io(ApiCall::Quit, &refused).kind,
            ApiErrorKind::Unreachable
        );
    }

    #[test]
    fn the_phase_is_read_from_a_json_string() {
        for phase in [
            "None",
            "Lobby",
            "ChampSelect",
            "InProgress",
            "WaitingForStats",
        ] {
            let body = format!("\"{phase}\"");
            assert_eq!(
                phase_from_answer(200, body.as_bytes()),
                Ok(phase.to_owned())
            );
        }
        assert_eq!(
            phase_from_answer(200, b" \"Lobby\"\n"),
            Ok("Lobby".to_owned())
        );
    }

    #[test]
    fn a_bad_phase_answer_gives_an_error() {
        let long = format!("\"{}\"", "a".repeat(config::PHASE_MAX_LEN + 1));
        let bad: [&[u8]; 11] = [
            b"",
            b"Lobby",
            b"null",
            b"42",
            b"[]",
            b"{}",
            br#"{"phase":"Lobby"}"#,
            b"\"\"",
            br#""Lobby; x""#,
            br#""Lo\nbby""#,
            long.as_bytes(),
        ];
        for body in bad {
            assert_eq!(
                phase_from_answer(200, body),
                Err(PhaseError),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        let longest = format!("\"{}\"", "a".repeat(config::PHASE_MAX_LEN));
        assert!(phase_from_answer(200, longest.as_bytes()).is_ok());
    }

    #[test]
    fn a_status_that_is_not_200_gives_an_error() {
        for status in [201, 204, 301, 401, 403, 404, 500] {
            assert_eq!(phase_from_answer(status, br#""Lobby""#), Err(PhaseError));
        }
    }

    #[test]
    fn the_phase_call_gives_an_error_for_a_refused_connection() {
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.local_addr().expect("addr").port()
        };
        let parsed = bladesurge_core::riot::lockfile::parse_lockfile(&format!(
            "LeagueClient:1:{port}:synthetic-password:https"
        ))
        .expect("lockfile");
        assert_eq!(
            fetch_gameflow_phase(port, &parsed.password),
            Err(PhaseError)
        );
    }

    #[test]
    fn the_phase_call_gives_an_error_for_a_peer_that_does_not_speak_tls() {
        // The listener answers with plain HTTP. The client wants TLS, so the
        // call fails, and nothing of the answer comes out.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let thread = std::thread::spawn(move || {
            use std::io::Write;
            if let Some(Ok(mut stream)) = listener.incoming().next() {
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n\"Lobby\"");
            }
        });
        let parsed = bladesurge_core::riot::lockfile::parse_lockfile(&format!(
            "LeagueClient:1:{port}:synthetic-password:https"
        ))
        .expect("lockfile");
        assert_eq!(
            fetch_gameflow_phase(port, &parsed.password),
            Err(PhaseError)
        );
        thread.join().expect("thread");
    }

    #[test]
    fn the_phase_call_refuses_an_unsafe_password() {
        let parsed =
            bladesurge_core::riot::lockfile::parse_lockfile("LeagueClient:1:2:bad@password:https")
                .expect("lockfile");
        assert_eq!(fetch_gameflow_phase(2, &parsed.password), Err(PhaseError));
    }
}
