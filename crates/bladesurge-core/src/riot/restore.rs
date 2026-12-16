//! The restore of a saved session into the live files.
//!
//! [`examine_record`] makes sure that a record is safe to write. It changes
//! nothing. [`restore_files`] removes the live files that a save covers and
//! writes the files of the record. If a step fails, it puts the kept files
//! back and tells if this worked.
//!
//! The kept files are the live files that the caller read just before. They
//! are in memory that erases itself. No copy goes to the disk.

use std::collections::BTreeSet;
use std::fmt;

use super::api::Puuid;
use super::config::RiotConfig;
use super::files::{
    self, FileError, FileErrorKind, SaveRoot, SessionFileWriter, SessionOwner, is_lockfile,
    parse_record_path,
};
use super::process::Clock;
use crate::vault::{Session, SessionFile};

/// The reasons why a record is not safe to write. No variant holds a path, a
/// PUUID or a content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// A path is not a correct record path, or the LoL root holds a file that
    /// a save does not cover.
    BadPath,
    /// Two paths name the same file. The comparison ignores the case.
    Duplicate,
    /// The record holds a lockfile.
    Lockfile,
    /// The record has more files than the limit.
    TooManyFiles,
    /// The files are larger than the limit.
    TooLarge,
    /// The session file of Riot Client is not in the record.
    NoSessionFile,
    /// The session file of Riot Client holds no session.
    NoSession,
    /// The session file holds a session of a different account.
    OtherAccount,
    /// The PUUID of the record has a wrong form.
    BadPuuid,
}

impl RecordError {
    /// A short message for Onar.
    pub fn message(self) -> &'static str {
        match self {
            Self::NoSession | Self::NoSessionFile => "The saved session has no sign-in.",
            Self::OtherAccount => "The saved session is of a different account.",
            Self::TooManyFiles | Self::TooLarge => "The saved session is too large.",
            Self::BadPath | Self::Duplicate | Self::Lockfile | Self::BadPuuid => {
                "The saved session is damaged."
            }
        }
    }
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for RecordError {}

/// Make sure that the record of a session is safe to write.
///
/// The function changes nothing. See [`examine_files`] for the rules.
pub fn examine_record(session: &Session, config: &RiotConfig) -> Result<(), RecordError> {
    let puuid = Puuid::parse(&session.puuid).map_err(|_| RecordError::BadPuuid)?;
    examine_files(&session.files, &puuid, config)
}

/// Make sure that the files of a record are safe to write.
///
/// - Each path is a record path (`parse_record_path`), and no part of it ends
///   with a dot or a space, because Windows ignores them.
/// - No two paths are the same file. The comparison ignores the case.
/// - No file is a lockfile.
/// - The LoL root holds only the session file, as a save does.
/// - The limits of the config for the number and the size hold.
/// - The session file of Riot Client is in the record, it holds a session and
///   its owner is not a different account.
pub fn examine_files(
    files: &[SessionFile],
    puuid: &Puuid,
    config: &RiotConfig,
) -> Result<(), RecordError> {
    if files.len() > config.max_files {
        return Err(RecordError::TooManyFiles);
    }
    let mut seen = BTreeSet::new();
    let mut total = 0_usize;
    let mut main: Option<&SessionFile> = None;
    for file in files {
        let (root, relative) = parse_record_path(&file.path).ok_or(RecordError::BadPath)?;
        if relative
            .split('/')
            .any(|part| part.ends_with('.') || part.ends_with(' '))
        {
            return Err(RecordError::BadPath);
        }
        if is_lockfile(&relative) {
            return Err(RecordError::Lockfile);
        }
        let is_session_file = relative.eq_ignore_ascii_case(&config.session_file_name);
        if root == SaveRoot::LolData && !is_session_file {
            return Err(RecordError::BadPath);
        }
        if !seen.insert((root, relative.to_lowercase())) {
            return Err(RecordError::Duplicate);
        }
        total = total.saturating_add(file.bytes.len());
        if total > config.max_total_bytes {
            return Err(RecordError::TooLarge);
        }
        if root == SaveRoot::RiotClientData && is_session_file {
            main = Some(file);
        }
    }
    let main = main.ok_or(RecordError::NoSessionFile)?;
    if !files::holds_session(&main.bytes) {
        return Err(RecordError::NoSession);
    }
    if files::session_owner(&main.bytes, puuid) == SessionOwner::Different {
        return Err(RecordError::OtherAccount);
    }
    Ok(())
}

/// The state of the live files after a failed restore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rollback {
    /// The restore changed no file.
    NotNeeded,
    /// The restore changed files. The kept files are back.
    Done,
    /// The restore changed files. The kept files are not all back.
    Failed,
}

/// A restore failed. The rollback result tells the state of the live files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestoreError {
    /// The file failure that stopped the restore.
    pub cause: FileError,
    /// The state of the live files.
    pub rollback: Rollback,
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.rollback {
            Rollback::NotNeeded => "The app cannot change the session files. No file changed.",
            Rollback::Done => {
                "The app cannot write the session files. The app put the old files back."
            }
            Rollback::Failed => {
                "The app cannot write the session files. The app cannot put the old files back. Sign in to Riot Client by hand."
            }
        };
        f.write_str(text)
    }
}

impl std::error::Error for RestoreError {}

/// Try an operation again while the file is locked.
fn with_retry(
    clock: &dyn Clock,
    config: &RiotConfig,
    mut operation: impl FnMut() -> Result<(), FileError>,
) -> Result<(), FileError> {
    let mut retries = 0;
    loop {
        match operation() {
            Err(error) if error.kind == FileErrorKind::Locked && retries < config.write_retries => {
                retries += 1;
                clock.sleep(config.retry_pause);
            }
            other => return other,
        }
    }
}

fn split(file: &SessionFile) -> Result<(SaveRoot, String), FileError> {
    // The caller examined the paths. This is a second guard.
    parse_record_path(&file.path).ok_or(FileError {
        kind: FileErrorKind::Other,
        os_code: None,
    })
}

/// Remove the live files that a save covers and write the files of the record.
///
/// `kept` holds the live files, read by [`files::read_save_files`] after the
/// close. These are the files that the function removes, and the files that it
/// writes back after a failure. `files` holds the files of the record. The
/// caller must examine them with [`examine_files`] before.
///
/// A locked file is tried again (`write_retries` in the config). After a
/// failure the function removes each new file that it wrote and writes the
/// kept files back.
pub fn restore_files(
    writer: &dyn SessionFileWriter,
    clock: &dyn Clock,
    config: &RiotConfig,
    kept: &[SessionFile],
    files: &[SessionFile],
) -> Result<(), RestoreError> {
    let mut removed = 0;
    let mut attempted_writes = 0;
    match run(
        writer,
        clock,
        config,
        kept,
        files,
        &mut removed,
        &mut attempted_writes,
    ) {
        Ok(()) => Ok(()),
        Err(cause) => {
            let rollback = if removed == 0 && attempted_writes == 0 {
                Rollback::NotNeeded
            } else if roll_back(
                writer,
                clock,
                config,
                kept,
                &files[..attempted_writes],
                removed,
            ) {
                Rollback::Done
            } else {
                Rollback::Failed
            };
            Err(RestoreError { cause, rollback })
        }
    }
}

fn run(
    writer: &dyn SessionFileWriter,
    clock: &dyn Clock,
    config: &RiotConfig,
    kept: &[SessionFile],
    files: &[SessionFile],
    removed: &mut usize,
    attempted_writes: &mut usize,
) -> Result<(), FileError> {
    for file in kept {
        let (root, relative) = split(file)?;
        with_retry(clock, config, || writer.remove(root, &relative)).or_else(|error| {
            if error.kind == FileErrorKind::Missing {
                Ok(())
            } else {
                Err(error)
            }
        })?;
        *removed += 1;
    }
    for file in files {
        let (root, relative) = split(file)?;
        *attempted_writes += 1;
        with_retry(clock, config, || writer.write(root, &relative, &file.bytes))?;
    }
    Ok(())
}

/// Put the kept files back. The function goes on after a failure, so it
/// restores as much as it can. It gives true if all steps worked.
fn roll_back(
    writer: &dyn SessionFileWriter,
    clock: &dyn Clock,
    config: &RiotConfig,
    kept: &[SessionFile],
    written: &[SessionFile],
    removed: usize,
) -> bool {
    let mut good = true;
    let kept_paths: BTreeSet<&str> = kept.iter().map(|file| file.path.as_str()).collect();
    // A file that the restore wrote, and that was not there before.
    for file in written {
        if kept_paths.contains(file.path.as_str()) {
            continue;
        }
        let Ok((root, relative)) = split(file) else {
            good = false;
            continue;
        };
        let result = with_retry(clock, config, || writer.remove(root, &relative));
        good &= result.is_ok() || result.is_err_and(|error| error.kind == FileErrorKind::Missing);
    }
    // A file that was removed, or that the restore wrote over.
    for file in kept {
        let removed_file = kept[..removed].iter().any(|other| other.path == file.path);
        let overwritten = written.iter().any(|other| other.path == file.path);
        if !removed_file && !overwritten {
            continue;
        }
        let Ok((root, relative)) = split(file) else {
            good = false;
            continue;
        };
        good &= with_retry(clock, config, || writer.write(root, &relative, &file.bytes)).is_ok();
    }
    good
}
