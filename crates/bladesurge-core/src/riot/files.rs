//! The session files of Riot Client.
//!
//! This module knows which files a save holds, how a record path looks, how
//! to read the files with the limits, and how to see that a session file holds
//! a session. The file access goes through [`SessionFileSource`].

use zeroize::Zeroizing;

use super::config::RiotConfig;
use super::process::Clock;
use crate::vault::SessionFile;

/// The name of the lockfile. A save never holds a file with this name.
const LOCKFILE_NAME: &str = "lockfile";

/// A folder that a save reads from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SaveRoot {
    /// The `Data` folder of Riot Client. A save holds all files below it.
    RiotClientData,
    /// The `Data` folder of the LoL client. A save holds only the session
    /// file of it.
    LolData,
}

impl SaveRoot {
    /// The fixed name of the root in a record path.
    pub const fn name(self) -> &'static str {
        match self {
            Self::RiotClientData => "riot-client-data",
            Self::LolData => "lol-data",
        }
    }

    /// Find a root by its name in a record path.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "riot-client-data" => Some(Self::RiotClientData),
            "lol-data" => Some(Self::LolData),
            _ => None,
        }
    }
}

/// Make the record path of a file: `<root name>/<relative path>`.
///
/// The relative path uses forward slashes. The record path holds no full path
/// and no Windows user name.
pub fn record_path(root: SaveRoot, relative: &str) -> String {
    format!("{}/{}", root.name(), relative)
}

/// Split a record path into its root and its relative path.
///
/// The function refuses an unknown root, an empty part, the parts `.` and
/// `..`, a backslash, a colon (a drive letter) and a leading slash.
pub fn parse_record_path(path: &str) -> Option<(SaveRoot, String)> {
    let (root, relative) = path.split_once('/')?;
    let root = SaveRoot::from_name(root)?;
    is_valid_relative(relative).then(|| (root, relative.to_owned()))
}

/// Examine a relative path. It must use forward slashes only.
pub fn is_valid_relative(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.contains(['\\', ':'])
        && !relative.chars().any(char::is_control)
        && relative
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The kind of a file failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileErrorKind {
    /// The file or the folder does not exist.
    Missing,
    /// Another process uses the file.
    Locked,
    /// The file is larger than the given limit.
    TooLarge,
    /// Another failure.
    Other,
}

/// A file failure. It holds no path and no content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileError {
    /// The kind of the failure.
    pub kind: FileErrorKind,
    /// The code of the operating system, if there is one.
    pub os_code: Option<i32>,
}

/// The access to the session files.
pub trait SessionFileSource {
    /// Give the relative paths of all files below a root. Look into the
    /// sub-folders. Use forward slashes. A root that does not exist gives an
    /// empty list.
    fn list(&self, root: SaveRoot) -> Result<Vec<String>, FileError>;

    /// Read one file. If the file is larger than `max_len` bytes, give the
    /// kind `TooLarge` and read nothing. Give the kind `Locked` if another
    /// process uses the file.
    fn read(
        &self,
        root: SaveRoot,
        relative: &str,
        max_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, FileError>;
}

/// The reasons why the files of a save cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilesError {
    /// The source failed.
    Source(FileError),
    /// The save has more files than the limit.
    TooManyFiles,
    /// The files are larger than the limit.
    TooLarge,
    /// The source gave a relative path that is not valid.
    BadPath,
}

/// Read one file. Try again while it is locked.
fn read_with_retry(
    source: &dyn SessionFileSource,
    clock: &dyn Clock,
    config: &RiotConfig,
    root: SaveRoot,
    relative: &str,
    max_len: usize,
) -> Result<Zeroizing<Vec<u8>>, FileError> {
    let mut retries = 0;
    loop {
        match source.read(root, relative, max_len) {
            Err(error) if error.kind == FileErrorKind::Locked && retries < config.read_retries => {
                retries += 1;
                clock.sleep(config.retry_pause);
            }
            other => return other,
        }
    }
}

/// Read the session file of Riot Client. A file that does not exist gives
/// `None`.
pub fn read_main_file(
    source: &dyn SessionFileSource,
    clock: &dyn Clock,
    config: &RiotConfig,
) -> Result<Option<Zeroizing<Vec<u8>>>, FilesError> {
    match read_with_retry(
        source,
        clock,
        config,
        SaveRoot::RiotClientData,
        &config.session_file_name,
        config.max_total_bytes,
    ) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind == FileErrorKind::Missing => Ok(None),
        Err(error) => Err(file_error(error)),
    }
}

fn file_error(error: FileError) -> FilesError {
    match error.kind {
        FileErrorKind::TooLarge => FilesError::TooLarge,
        _ => FilesError::Source(error),
    }
}

/// Read all files of a save, sorted by their record paths.
///
/// A save holds all files below the `Data` folder of Riot Client and the
/// session file of the LoL client. The LoL file is optional. A file with the
/// name `lockfile` is never in a save. The function checks the number of
/// files before it reads, and the sum of the sizes while it reads.
pub fn read_save_files(
    source: &dyn SessionFileSource,
    clock: &dyn Clock,
    config: &RiotConfig,
) -> Result<Vec<SessionFile>, FilesError> {
    let mut listed = source.list(SaveRoot::RiotClientData).map_err(file_error)?;
    listed.retain(|relative| !is_lockfile(relative));
    if listed.iter().any(|relative| !is_valid_relative(relative)) {
        return Err(FilesError::BadPath);
    }
    listed.sort();
    listed.dedup();
    if listed.len() > config.max_files {
        return Err(FilesError::TooManyFiles);
    }

    let mut files = Vec::with_capacity(listed.len() + 1);
    let mut total = 0_usize;
    for relative in &listed {
        let bytes = read_limited(
            source,
            clock,
            config,
            SaveRoot::RiotClientData,
            relative,
            &mut total,
        )?;
        files.push(SessionFile {
            path: record_path(SaveRoot::RiotClientData, relative),
            bytes,
        });
    }

    match read_limited(
        source,
        clock,
        config,
        SaveRoot::LolData,
        &config.session_file_name,
        &mut total,
    ) {
        Ok(bytes) => {
            if files.len() >= config.max_files {
                return Err(FilesError::TooManyFiles);
            }
            files.push(SessionFile {
                path: record_path(SaveRoot::LolData, &config.session_file_name),
                bytes,
            });
        }
        Err(FilesError::Source(error)) if error.kind == FileErrorKind::Missing => {}
        Err(error) => return Err(error),
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Read one file and add its size to the total. Refuse a file that makes the
/// total larger than the limit.
fn read_limited(
    source: &dyn SessionFileSource,
    clock: &dyn Clock,
    config: &RiotConfig,
    root: SaveRoot,
    relative: &str,
    total: &mut usize,
) -> Result<Zeroizing<Vec<u8>>, FilesError> {
    let remaining = config.max_total_bytes.saturating_sub(*total);
    let bytes =
        read_with_retry(source, clock, config, root, relative, remaining).map_err(file_error)?;
    if bytes.len() > remaining {
        return Err(FilesError::TooLarge);
    }
    *total += bytes.len();
    Ok(bytes)
}

fn is_lockfile(relative: &str) -> bool {
    relative
        .rsplit(['/', '\\'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case(LOCKFILE_NAME))
}

/// Tell if a session file holds a session.
///
/// The function gives only yes or no. It never gives a value, and it copies
/// no byte. It finds one of two forms:
/// - a line `refresh_token:` with a value that is not empty (the form of
///   `psl.authorization.riot-client.refresh_token`), or
/// - a cookie entry with the name `ssid` (the older form).
///
/// The device cookie alone (`rso-authenticator` with `tdid`) gives no.
pub fn holds_session(bytes: &[u8]) -> bool {
    bytes.split(|byte| *byte == b'\n').any(line_holds_session)
}

fn line_holds_session(line: &[u8]) -> bool {
    let line = trim_start(line);
    if let Some(value) = line.strip_prefix(b"refresh_token:") {
        return is_real_value(value);
    }
    let entry = line.strip_prefix(b"-").map_or(line, trim_start);
    entry
        .strip_prefix(b"name:")
        .is_some_and(|value| matches!(unquote(trim(value)), b"ssid"))
}

/// A value that is not empty and not a null value.
fn is_real_value(value: &[u8]) -> bool {
    let value = trim(value);
    !(value.is_empty()
        || value.starts_with(b"#")
        || matches!(value, b"\"\"" | b"''" | b"~")
        || value.eq_ignore_ascii_case(b"null"))
}

fn unquote(value: &[u8]) -> &[u8] {
    match value {
        [b'"', inner @ .., b'"'] | [b'\'', inner @ .., b'\''] => inner,
        _ => value,
    }
}

fn is_blank(byte: &u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r')
}

fn trim_start(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !is_blank(b))
        .unwrap_or(bytes.len());
    &bytes[start..]
}

fn trim(bytes: &[u8]) -> &[u8] {
    let bytes = trim_start(bytes);
    let end = bytes
        .iter()
        .rposition(|b| !is_blank(b))
        .map_or(0, |last| last + 1);
    &bytes[..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::riot::fakes::{FakeClock, FakeFiles};

    // Synthetic YAML. The token is not a real token.
    const WITH_REFRESH: &str = "rso-authenticator:\n  tdid:\n    value: \"synthetic-device\"\npsl:\n  authorization:\n    riot-client:\n      refresh_token: \"synthetic-not-a-token\"\n";
    const WITH_SSID: &str = "riot-login:\n  cookies:\n    - name: tdid\n      value: a\n    - name: \"ssid\"\n      value: b\n";
    const DEVICE_ONLY: &str = "rso-authenticator:\n  tdid:\n    value: \"synthetic-device\"\npsl:\n  authorization:\n    riot-client: \"x\"\n";

    #[test]
    fn a_refresh_token_is_a_session() {
        assert!(holds_session(WITH_REFRESH.as_bytes()));
        assert!(holds_session(b"    refresh_token: abc\r\n"));
    }

    #[test]
    fn an_ssid_cookie_is_a_session() {
        assert!(holds_session(WITH_SSID.as_bytes()));
        assert!(holds_session(b"cookies:\n  - name: ssid\n"));
        assert!(holds_session(b"  name: 'ssid'\n"));
    }

    #[test]
    fn the_device_cookie_alone_is_no_session() {
        assert!(!holds_session(DEVICE_ONLY.as_bytes()));
        assert!(!holds_session(b"- name: tdid\n  value: ssid\n"));
    }

    #[test]
    fn an_empty_value_is_no_session() {
        for text in [
            "refresh_token:\n",
            "refresh_token: \"\"\n",
            "refresh_token: ''\n",
            "refresh_token: null\n",
            "refresh_token: ~\r\n",
            "refresh_token:   \n",
        ] {
            assert!(!holds_session(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn an_empty_file_is_no_session() {
        assert!(!holds_session(b""));
        assert!(!holds_session(b"\n\n"));
    }

    #[test]
    fn a_good_record_path_is_split() {
        assert_eq!(
            parse_record_path("riot-client-data/Sessions/a.yaml"),
            Some((SaveRoot::RiotClientData, "Sessions/a.yaml".to_owned()))
        );
        assert_eq!(
            parse_record_path("lol-data/RiotGamesPrivateSettings.yaml"),
            Some((
                SaveRoot::LolData,
                "RiotGamesPrivateSettings.yaml".to_owned()
            ))
        );
    }

    #[test]
    fn the_record_path_and_its_parser_agree() {
        let path = record_path(SaveRoot::LolData, "a/b.yaml");
        assert_eq!(path, "lol-data/a/b.yaml");
        assert_eq!(
            parse_record_path(&path),
            Some((SaveRoot::LolData, "a/b.yaml".to_owned()))
        );
    }

    #[test]
    fn a_bad_record_path_is_refused() {
        for path in [
            "",
            "riot-client-data",
            "riot-client-data/",
            "unknown-root/a.yaml",
            "/riot-client-data/a.yaml",
            "riot-client-data//a.yaml",
            "riot-client-data/a//b",
            "riot-client-data/./a",
            "riot-client-data/../a",
            "riot-client-data/a/..",
            "riot-client-data/a\\b",
            "riot-client-data/C:/a",
            "riot-client-data/C:a",
            "riot-client-data/a\nb",
            "Riot-Client-Data/a",
            "riot-client-data\\a",
        ] {
            assert_eq!(parse_record_path(path), None, "{path:?}");
        }
    }

    fn two_roots() -> FakeFiles {
        let files = FakeFiles::default();
        files.put(
            SaveRoot::RiotClientData,
            "RiotGamesPrivateSettings.yaml",
            WITH_REFRESH.as_bytes(),
        );
        files.put(SaveRoot::RiotClientData, "Sessions/b.dat", b"synthetic-b");
        files.put(
            SaveRoot::LolData,
            "RiotGamesPrivateSettings.yaml",
            b"riot-login.persist: true\n",
        );
        files
    }

    #[test]
    fn all_files_are_read_with_record_paths_in_order() {
        let files = two_roots();
        let clock = FakeClock::default();
        let read = read_save_files(&files, &clock, &RiotConfig::default()).expect("read");
        let paths: Vec<&str> = read.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "lol-data/RiotGamesPrivateSettings.yaml",
                "riot-client-data/RiotGamesPrivateSettings.yaml",
                "riot-client-data/Sessions/b.dat",
            ]
        );
        assert_eq!(read[2].bytes.as_slice(), b"synthetic-b");
    }

    #[test]
    fn a_missing_lol_file_is_no_error() {
        let files = FakeFiles::default();
        files.put(SaveRoot::RiotClientData, "a.yaml", b"synthetic");
        let read =
            read_save_files(&files, &FakeClock::default(), &RiotConfig::default()).expect("read");
        assert_eq!(read.len(), 1);
    }

    #[test]
    fn the_lockfile_is_never_in_a_save() {
        let files = two_roots();
        files.put(SaveRoot::RiotClientData, "lockfile", b"synthetic-lock");
        files.put(SaveRoot::RiotClientData, "Sub/LockFile", b"synthetic-lock");
        let read =
            read_save_files(&files, &FakeClock::default(), &RiotConfig::default()).expect("read");
        assert_eq!(read.len(), 3);
        assert!(
            read.iter()
                .all(|file| !file.path.to_lowercase().contains("lockfile"))
        );
    }

    #[test]
    fn a_bad_path_from_the_source_is_refused() {
        for bad in ["../x", "a\\b", "C:/x", "a//b", ""] {
            let files = FakeFiles::default();
            files.put(SaveRoot::RiotClientData, bad, b"x");
            let result = read_save_files(&files, &FakeClock::default(), &RiotConfig::default());
            assert_eq!(result.unwrap_err(), FilesError::BadPath, "{bad:?}");
        }
    }

    #[test]
    fn too_many_files_are_refused_before_a_read() {
        let files = FakeFiles::default();
        for index in 0..4 {
            files.put(SaveRoot::RiotClientData, &format!("f{index}"), b"x");
        }
        let config = RiotConfig {
            max_files: 3,
            ..RiotConfig::default()
        };
        let result = read_save_files(&files, &FakeClock::default(), &config);
        assert_eq!(result.unwrap_err(), FilesError::TooManyFiles);
        assert_eq!(files.reads(), 0);
    }

    #[test]
    fn the_lol_file_counts_as_a_file() {
        let files = FakeFiles::default();
        for index in 0..3 {
            files.put(SaveRoot::RiotClientData, &format!("f{index}"), b"x");
        }
        files.put(SaveRoot::LolData, "RiotGamesPrivateSettings.yaml", b"x");
        let config = RiotConfig {
            max_files: 3,
            ..RiotConfig::default()
        };
        let result = read_save_files(&files, &FakeClock::default(), &config);
        assert_eq!(result.unwrap_err(), FilesError::TooManyFiles);
    }

    #[test]
    fn too_many_bytes_are_refused() {
        let files = FakeFiles::default();
        files.put(SaveRoot::RiotClientData, "a", &[1; 6]);
        files.put(SaveRoot::RiotClientData, "b", &[1; 6]);
        let config = RiotConfig {
            max_total_bytes: 10,
            ..RiotConfig::default()
        };
        let result = read_save_files(&files, &FakeClock::default(), &config);
        assert_eq!(result.unwrap_err(), FilesError::TooLarge);
    }

    #[test]
    fn a_locked_file_is_tried_again_through_the_clock() {
        let files = two_roots();
        files.lock(SaveRoot::RiotClientData, "Sessions/b.dat", 2);
        let clock = FakeClock::default();
        let config = RiotConfig::default();
        let read = read_save_files(&files, &clock, &config).expect("read");
        assert_eq!(read.len(), 3);
        assert_eq!(clock.sleeps(), 2);
        assert_eq!(clock.slept(), config.retry_pause * 2);
    }

    #[test]
    fn a_file_that_stays_locked_gives_the_locked_error() {
        let files = two_roots();
        files.lock(SaveRoot::RiotClientData, "Sessions/b.dat", u32::MAX);
        let clock = FakeClock::default();
        let config = RiotConfig::default();
        let error = read_save_files(&files, &clock, &config).unwrap_err();
        assert!(matches!(
            error,
            FilesError::Source(FileError {
                kind: FileErrorKind::Locked,
                ..
            })
        ));
        assert_eq!(clock.sleeps(), config.read_retries);
    }

    #[test]
    fn the_main_file_is_none_when_it_is_missing() {
        let files = FakeFiles::default();
        let result = read_main_file(&files, &FakeClock::default(), &RiotConfig::default());
        assert!(result.expect("no error").is_none());
    }
}
