//! The lockfile of Riot Client.
//!
//! The lockfile has one line with five fields: `name:pid:port:password:protocol`.
//! The password is a secret. It lives in [`LockfilePassword`], which erases
//! its memory on drop and never shows its value in a text.

use std::fmt;

use zeroize::Zeroizing;

use super::config::RiotConfig;
use super::files::FileError;
use super::process::{ProcessInfo, name_in_list};

/// The password of the local API. It is a secret.
///
/// The type has no `Clone`. Its `Debug` shows a placeholder. Only
/// [`LockfilePassword::expose`] gives the value.
pub struct LockfilePassword(Zeroizing<String>);

impl LockfilePassword {
    /// Give the value to the code that makes the HTTP request. The caller must
    /// not copy it into a log, an error or a long-lived value.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for LockfilePassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LockfilePassword(<hidden>)")
    }
}

/// The content of a lockfile.
#[derive(Debug)]
pub struct Lockfile {
    /// The name in the first field, for example `Riot Client`.
    pub name: String,
    /// The identifier of the process that made the lockfile.
    pub pid: u32,
    /// The port of the local API on `127.0.0.1`.
    pub port: u16,
    /// The password of the local API.
    pub password: LockfilePassword,
}

/// The reason why a lockfile is damaged. The error holds no part of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockfileError {
    /// The text is empty.
    Empty,
    /// The text has more than one line.
    MoreLines,
    /// The line has not five fields.
    FieldCount,
    /// The process identifier is not a number.
    BadPid,
    /// The port is not a number from 1 to 65535.
    BadPort,
    /// The password field is empty.
    EmptyPassword,
    /// The protocol is not `https`.
    WrongProtocol,
}

impl LockfileError {
    /// A short message for Onar.
    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => "The lockfile of Riot Client is empty.",
            Self::MoreLines => "The lockfile of Riot Client has more than one line.",
            Self::FieldCount => "The lockfile of Riot Client has a wrong number of fields.",
            Self::BadPid => "The lockfile of Riot Client has a wrong process number.",
            Self::BadPort => "The lockfile of Riot Client has a wrong port.",
            Self::EmptyPassword => "The lockfile of Riot Client has no password.",
            Self::WrongProtocol => "The lockfile of Riot Client has a wrong protocol.",
        }
    }
}

impl fmt::Display for LockfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for LockfileError {}

/// The access to the lockfile.
pub trait LockfileSource {
    /// Read the text of the lockfile. Give `None` if the file does not exist.
    /// The text holds a secret, so it is in a `Zeroizing` string.
    fn read(&self) -> Result<Option<Zeroizing<String>>, FileError>;
}

/// Read a lockfile from its text.
///
/// One trailing line end is allowed. The function copies only the password
/// into a new buffer, and that buffer erases itself on drop.
pub fn parse_lockfile(text: &str) -> Result<Lockfile, LockfileError> {
    let line = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    if line.is_empty() {
        return Err(LockfileError::Empty);
    }
    if line.contains(['\n', '\r']) {
        return Err(LockfileError::MoreLines);
    }
    let fields: Vec<&str> = line.split(':').collect();
    let [name, pid, port, password, protocol] = fields[..] else {
        return Err(LockfileError::FieldCount);
    };
    let pid = pid.parse::<u32>().map_err(|_| LockfileError::BadPid)?;
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or(LockfileError::BadPort)?;
    if password.is_empty() {
        return Err(LockfileError::EmptyPassword);
    }
    if protocol != "https" {
        return Err(LockfileError::WrongProtocol);
    }
    Ok(Lockfile {
        name: name.to_owned(),
        pid,
        port,
        password: LockfilePassword(Zeroizing::new(password.to_owned())),
    })
}

/// Tell if the lockfile belongs to a client that runs.
///
/// A lockfile can stay after a crash. The process with the identifier must
/// run, and its name must be a client process name.
pub fn lockfile_is_live(
    lockfile: &Lockfile,
    processes: &[ProcessInfo],
    config: &RiotConfig,
) -> bool {
    processes.iter().any(|process| {
        process.pid == lockfile.pid && name_in_list(&process.name, &config.client_processes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "Riot Client:1234:50000:synthetic-password:https";

    fn process(pid: u32, name: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.to_owned(),
        }
    }

    #[test]
    fn a_good_lockfile_is_read() {
        let lockfile = parse_lockfile(GOOD).expect("parse");
        assert_eq!(lockfile.name, "Riot Client");
        assert_eq!(lockfile.pid, 1234);
        assert_eq!(lockfile.port, 50000);
        assert_eq!(lockfile.password.expose(), "synthetic-password");
    }

    #[test]
    fn a_line_end_is_allowed() {
        assert!(parse_lockfile(&format!("{GOOD}\n")).is_ok());
        assert!(parse_lockfile(&format!("{GOOD}\r\n")).is_ok());
    }

    #[test]
    fn a_damaged_lockfile_gives_its_error() {
        let cases = [
            ("", LockfileError::Empty),
            ("\n", LockfileError::Empty),
            (&format!("{GOOD}\nmore"), LockfileError::MoreLines),
            (
                "Riot Client:1234:50000:synthetic-password",
                LockfileError::FieldCount,
            ),
            (&format!("{GOOD}:extra"), LockfileError::FieldCount),
            (
                "Riot Client:x:50000:synthetic-password:https",
                LockfileError::BadPid,
            ),
            (
                "Riot Client:-1:50000:synthetic-password:https",
                LockfileError::BadPid,
            ),
            (
                "Riot Client:1234:port:synthetic-password:https",
                LockfileError::BadPort,
            ),
            (
                "Riot Client:1234:0:synthetic-password:https",
                LockfileError::BadPort,
            ),
            (
                "Riot Client:1234:70000:synthetic-password:https",
                LockfileError::BadPort,
            ),
            (
                "Riot Client:1234:50000::https",
                LockfileError::EmptyPassword,
            ),
            (
                "Riot Client:1234:50000:synthetic-password:http",
                LockfileError::WrongProtocol,
            ),
            (
                "Riot Client:1234:50000:synthetic-password:",
                LockfileError::WrongProtocol,
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(parse_lockfile(text).unwrap_err(), expected, "{text:?}");
        }
    }

    #[test]
    fn no_error_text_holds_the_password() {
        let mut texts = Vec::new();
        for text in [
            "Riot Client:x:50000:synthetic-password:https",
            "Riot Client:1234:port:synthetic-password:https",
            "Riot Client:1234:50000:synthetic-password:http",
            "Riot Client:1234:50000:synthetic-password",
        ] {
            let error = parse_lockfile(text).unwrap_err();
            texts.push(format!("{error:?} {error} {}", error.message()));
        }
        let lockfile = parse_lockfile(GOOD).expect("parse");
        texts.push(format!("{lockfile:?} {:?}", lockfile.password));
        for text in texts {
            assert!(!text.contains("synthetic-password"), "{text}");
        }
    }

    #[test]
    fn a_lockfile_of_a_running_client_is_live() {
        let lockfile = parse_lockfile(GOOD).expect("parse");
        let config = RiotConfig::default();
        let list = vec![process(1, "explorer.exe"), process(1234, "riot client.exe")];
        assert!(lockfile_is_live(&lockfile, &list, &config));
    }

    #[test]
    fn a_stale_lockfile_is_not_live() {
        let lockfile = parse_lockfile(GOOD).expect("parse");
        let config = RiotConfig::default();
        // The process does not run.
        assert!(!lockfile_is_live(
            &lockfile,
            &[process(1, "explorer.exe")],
            &config
        ));
        assert!(!lockfile_is_live(&lockfile, &[], &config));
        // The pid is in use by a process that is not a client.
        assert!(!lockfile_is_live(
            &lockfile,
            &[process(1234, "notepad.exe")],
            &config
        ));
        // A client runs with another pid.
        assert!(!lockfile_is_live(
            &lockfile,
            &[process(99, "Riot Client.exe")],
            &config
        ));
    }
}
