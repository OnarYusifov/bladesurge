//! The real file access for the save of a Riot session.
//!
//! [`RiotFiles`] reads the session files. [`RiotLockfile`] reads the
//! lockfile. Both refuse a symbolic link and each other reparse point. An
//! error holds only the kind and the code of the system. It holds no path.

use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use bladesurge_core::riot::files::{
    FileError, FileErrorKind, SaveRoot, SessionFileSource, is_valid_relative,
};
use bladesurge_core::riot::lockfile::LockfileSource;
use zeroize::Zeroizing;

use crate::config;

/// The attribute of a symbolic link, a junction and each other reparse point.
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
/// The codes of the system for a file that another process uses.
pub(crate) const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;

pub(crate) fn plain(kind: FileErrorKind) -> FileError {
    FileError {
        kind,
        os_code: None,
    }
}

/// Make a file error from an I/O error. It keeps only the kind and the code.
pub(crate) fn from_io(error: &io::Error) -> FileError {
    let os_code = error.raw_os_error();
    let kind = match os_code {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => FileErrorKind::Locked,
        _ if error.kind() == io::ErrorKind::NotFound => FileErrorKind::Missing,
        _ => FileErrorKind::Other,
    };
    FileError { kind, os_code }
}

pub(crate) fn is_reparse(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// The metadata of a path, without a look through a link. A link or another
/// reparse point gives the kind `Other`.
pub(crate) fn plain_metadata(path: &Path) -> Result<Metadata, FileError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| from_io(&error))?;
    if is_reparse(&metadata) {
        return Err(plain(FileErrorKind::Other));
    }
    Ok(metadata)
}

/// The session files below the two `Data` folders.
#[derive(Clone, Debug)]
pub struct RiotFiles {
    client_data: PathBuf,
    lol_data: PathBuf,
}

impl RiotFiles {
    /// Make a source for two root folders. It reads nothing.
    pub fn new(client_data: PathBuf, lol_data: PathBuf) -> Self {
        Self {
            client_data,
            lol_data,
        }
    }

    /// Make a source from the value of `%LOCALAPPDATA%` and the data of the
    /// `config` module.
    pub fn from_local_app_data(local_app_data: &Path) -> Self {
        Self::new(
            local_app_data.join(config::RIOT_CLIENT_DATA_DIR),
            local_app_data.join(config::LOL_DATA_DIR),
        )
    }

    fn root_path(&self, root: SaveRoot) -> &Path {
        match root {
            SaveRoot::RiotClientData => &self.client_data,
            SaveRoot::LolData => &self.lol_data,
        }
    }
}

impl SessionFileSource for RiotFiles {
    fn list(&self, root: SaveRoot) -> Result<Vec<String>, FileError> {
        let base = self.root_path(root);
        match fs::symlink_metadata(base) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(from_io(&error)),
            Ok(metadata) if is_reparse(&metadata) || !metadata.is_dir() => {
                return Err(plain(FileErrorKind::Other));
            }
            Ok(_) => {}
        }

        let mut found = Vec::new();
        // Each item is a folder and its relative path (empty for the root).
        let mut folders = vec![(base.to_path_buf(), String::new(), 0_usize)];
        while let Some((folder, prefix, depth)) = folders.pop() {
            if depth > config::LIST_MAX_DEPTH {
                return Err(plain(FileErrorKind::TooLarge));
            }
            for entry in fs::read_dir(&folder).map_err(|error| from_io(&error))? {
                let entry = entry.map_err(|error| from_io(&error))?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| plain(FileErrorKind::Other))?;
                // A leftover of the writer is not a session file. A save must
                // never take it.
                if crate::riot_writer::is_temp_name(&name) {
                    continue;
                }
                let path = entry.path();
                let metadata = plain_metadata(&path)?;
                let relative = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                if metadata.is_dir() {
                    folders.push((path, relative, depth + 1));
                } else if metadata.is_file() {
                    found.push(relative);
                } else {
                    return Err(plain(FileErrorKind::Other));
                }
                if found.len() + folders.len() > config::LIST_MAX_ENTRIES {
                    return Err(plain(FileErrorKind::TooLarge));
                }
            }
        }
        found.sort();
        Ok(found)
    }

    fn read(
        &self,
        root: SaveRoot,
        relative: &str,
        max_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, FileError> {
        if !is_valid_relative(relative) {
            return Err(plain(FileErrorKind::Other));
        }
        // Look at each part of the path. A folder that became a link after the
        // list is refused.
        let mut path = self.root_path(root).to_path_buf();
        let mut metadata = plain_metadata(&path)?;
        for part in relative.split('/') {
            path.push(part);
            metadata = plain_metadata(&path)?;
        }
        if !metadata.is_file() {
            return Err(plain(FileErrorKind::Other));
        }
        let length = usize::try_from(metadata.len()).unwrap_or(usize::MAX);
        if length > max_len {
            return Err(plain(FileErrorKind::TooLarge));
        }

        let file = File::open(&path).map_err(|error| from_io(&error))?;
        // One more byte than the limit shows a file that grew after the check.
        // The buffer has its final size at once, so no old copy stays after a
        // growth of the buffer.
        let mut bytes = Zeroizing::new(Vec::with_capacity(length + 1));
        file.take(max_len as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| from_io(&error))?;
        if bytes.len() > max_len {
            return Err(plain(FileErrorKind::TooLarge));
        }
        Ok(bytes)
    }
}

/// The lockfile of Riot Client.
#[derive(Clone, Debug)]
pub struct RiotLockfile {
    path: PathBuf,
}

impl RiotLockfile {
    /// Make a source for a lockfile path. It reads nothing.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Make a source from the value of `%LOCALAPPDATA%` and the data of the
    /// `config` module.
    pub fn from_local_app_data(local_app_data: &Path) -> Self {
        Self::new(local_app_data.join(config::LOCKFILE_PATH))
    }
}

impl LockfileSource for RiotLockfile {
    fn read(&self) -> Result<Option<Zeroizing<String>>, FileError> {
        let metadata = match plain_metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind == FileErrorKind::Missing => return Ok(None),
            Err(error) => return Err(error),
        };
        if !metadata.is_file() {
            return Err(plain(FileErrorKind::Other));
        }
        let max = config::LOCKFILE_MAX_LEN;
        if usize::try_from(metadata.len()).unwrap_or(usize::MAX) > max {
            return Err(plain(FileErrorKind::TooLarge));
        }
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(from_io(&error)),
        };
        // The text goes directly into a string that erases itself. The buffer
        // has its final size, so no old copy stays after a growth.
        let mut text = Zeroizing::new(String::with_capacity(max + 1));
        file.take(max as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|error| from_io(&error))?;
        if text.len() > max {
            return Err(plain(FileErrorKind::TooLarge));
        }
        Ok(Some(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "bladesurge-files-test-{}-{number}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp folder");
            Self(dir)
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().expect("parent")).expect("folders");
            fs::write(path, bytes).expect("write");
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn source(dir: &TempDir) -> RiotFiles {
        RiotFiles::new(dir.0.join("client"), dir.0.join("lol"))
    }

    #[test]
    fn the_list_is_recursive_with_forward_slashes() {
        let dir = TempDir::new();
        dir.write("client/b.txt", b"1");
        dir.write("client/sub/a.txt", b"2");
        dir.write("client/sub/deep/c.txt", b"3");
        let list = source(&dir).list(SaveRoot::RiotClientData).expect("list");
        assert_eq!(list, vec!["b.txt", "sub/a.txt", "sub/deep/c.txt"]);
    }

    #[test]
    fn a_missing_root_gives_an_empty_list() {
        let dir = TempDir::new();
        let list = source(&dir).list(SaveRoot::LolData).expect("list");
        assert!(list.is_empty());
    }

    #[test]
    fn the_read_gives_the_bytes() {
        let dir = TempDir::new();
        dir.write("client/sub/a.txt", b"synthetic");
        let bytes = source(&dir)
            .read(SaveRoot::RiotClientData, "sub/a.txt", 100)
            .expect("read");
        assert_eq!(bytes.as_slice(), b"synthetic");
    }

    #[test]
    fn the_read_refuses_a_file_over_the_limit() {
        let dir = TempDir::new();
        dir.write("client/a.txt", b"0123456789");
        let files = source(&dir);
        assert_eq!(
            files
                .read(SaveRoot::RiotClientData, "a.txt", 9)
                .unwrap_err(),
            plain(FileErrorKind::TooLarge)
        );
        assert!(files.read(SaveRoot::RiotClientData, "a.txt", 10).is_ok());
    }

    #[test]
    fn a_missing_file_gives_missing() {
        let dir = TempDir::new();
        dir.write("client/a.txt", b"1");
        let error = source(&dir)
            .read(SaveRoot::RiotClientData, "none.txt", 10)
            .unwrap_err();
        assert_eq!(error.kind, FileErrorKind::Missing);
        let error = source(&dir)
            .read(SaveRoot::LolData, "none.txt", 10)
            .unwrap_err();
        assert_eq!(error.kind, FileErrorKind::Missing);
    }

    #[test]
    fn a_wrong_relative_path_is_refused() {
        let dir = TempDir::new();
        for relative in ["../x", "a\\b", "C:/x", "", "/x", "a//b"] {
            let error = source(&dir)
                .read(SaveRoot::RiotClientData, relative, 10)
                .unwrap_err();
            assert_eq!(error.kind, FileErrorKind::Other, "{relative:?}");
        }
    }

    #[test]
    fn the_sharing_codes_give_locked() {
        for code in [32, 33] {
            let error = from_io(&io::Error::from_raw_os_error(code));
            assert_eq!(error.kind, FileErrorKind::Locked);
            assert_eq!(error.os_code, Some(code));
        }
        let error = from_io(&io::Error::from_raw_os_error(2));
        assert_eq!(error.kind, FileErrorKind::Missing);
        let error = from_io(&io::Error::from_raw_os_error(5));
        assert_eq!(error.kind, FileErrorKind::Other);
    }

    #[test]
    fn a_locked_file_gives_locked() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TempDir::new();
        dir.write("client/a.txt", b"1");
        // Share mode 0: no other open is allowed while this handle lives.
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.0.join("client/a.txt"))
            .expect("open");
        let error = source(&dir)
            .read(SaveRoot::RiotClientData, "a.txt", 10)
            .unwrap_err();
        assert_eq!(error.kind, FileErrorKind::Locked);
    }

    /// Make a junction with `mklink /J`. It needs no admin rights.
    fn make_junction(link: &Path, target: &Path) -> bool {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    #[test]
    fn a_junction_in_the_tree_is_refused() {
        let dir = TempDir::new();
        dir.write("outside/secret.txt", b"1");
        dir.write("client/a.txt", b"1");
        assert!(
            make_junction(&dir.0.join("client").join("link"), &dir.0.join("outside")),
            "the test needs mklink /J"
        );
        let files = source(&dir);
        assert_eq!(
            files.list(SaveRoot::RiotClientData).unwrap_err().kind,
            FileErrorKind::Other
        );
        assert_eq!(
            files
                .read(SaveRoot::RiotClientData, "link/secret.txt", 10)
                .unwrap_err()
                .kind,
            FileErrorKind::Other
        );
    }

    #[test]
    fn a_junction_as_root_is_refused() {
        let dir = TempDir::new();
        dir.write("outside/secret.txt", b"1");
        assert!(make_junction(&dir.0.join("client"), &dir.0.join("outside")));
        let files = source(&dir);
        assert_eq!(
            files.list(SaveRoot::RiotClientData).unwrap_err().kind,
            FileErrorKind::Other
        );
        assert_eq!(
            files
                .read(SaveRoot::RiotClientData, "secret.txt", 10)
                .unwrap_err()
                .kind,
            FileErrorKind::Other
        );
    }

    #[test]
    fn a_missing_lockfile_gives_none() {
        let dir = TempDir::new();
        let lockfile = RiotLockfile::new(dir.0.join("lockfile"));
        assert!(lockfile.read().expect("read").is_none());
    }

    #[test]
    fn a_lockfile_gives_its_text() {
        let dir = TempDir::new();
        dir.write("lockfile", b"Riot Client:1:2:synthetic-password:https");
        let lockfile = RiotLockfile::new(dir.0.join("lockfile"));
        let text = lockfile.read().expect("read").expect("some");
        assert_eq!(text.as_str(), "Riot Client:1:2:synthetic-password:https");
    }

    #[test]
    fn a_large_lockfile_gives_an_error() {
        let dir = TempDir::new();
        dir.write("lockfile", &vec![b'a'; config::LOCKFILE_MAX_LEN + 1]);
        let lockfile = RiotLockfile::new(dir.0.join("lockfile"));
        assert_eq!(lockfile.read().unwrap_err().kind, FileErrorKind::TooLarge);
        dir.write("lockfile", &vec![b'a'; config::LOCKFILE_MAX_LEN]);
        assert!(lockfile.read().is_ok());
    }

    #[test]
    fn a_lockfile_with_bad_text_gives_an_error() {
        let dir = TempDir::new();
        dir.write("lockfile", &[0xff, 0xfe, 0xfd]);
        let lockfile = RiotLockfile::new(dir.0.join("lockfile"));
        assert_eq!(lockfile.read().unwrap_err().kind, FileErrorKind::Other);
    }

    #[test]
    fn the_real_roots_come_from_the_config() {
        let files = RiotFiles::from_local_app_data(Path::new("C:\\synthetic"));
        assert!(files.client_data.ends_with(config::RIOT_CLIENT_DATA_DIR));
        assert!(files.lol_data.ends_with(config::LOL_DATA_DIR));
        let lockfile = RiotLockfile::from_local_app_data(Path::new("C:\\synthetic"));
        assert!(lockfile.path.ends_with(config::LOCKFILE_PATH));
    }
}
