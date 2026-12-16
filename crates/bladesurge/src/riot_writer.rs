//! The real write access to the session files.
//!
//! [`RiotFileWriter`] writes and removes the files of a restore. It has the
//! same checks for reparse points as the reader of [`crate::riot_files`]:
//!
//! - It refuses a link or a junction at the root, at each folder of the path
//!   and at the target. This holds for a write, for a remove and for a folder
//!   that the writer makes.
//! - It refuses a path that leaves the root, a colon (an alternate data
//!   stream), a device name (`CON`, `NUL`, `COM1` and so on) and the
//!   characters that Windows does not allow in a name.
//!
//! A write goes to a temporary file in the same folder. The writer flushes it
//! to the disk and then replaces the target in one step. It removes the
//! temporary file on each error. The name of a temporary file starts with
//! `bladesurge-write-`, so a person can see it. The reader of the session
//! files skips this name ([`is_temp_name`]), so a save never takes it. Before
//! each write the writer removes the old files of this pattern in the folder.
//!
//! An error holds only the kind and the code of the system. It holds no path
//! and no content.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use std::os::windows::ffi::OsStrExt;

use bladesurge_core::riot::files::{
    FileError, FileErrorKind, SaveRoot, SessionFileWriter, is_valid_relative,
};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::PCWSTR;

use crate::config;
use crate::riot_files::{from_io, is_reparse, plain, plain_metadata};

/// The device names of Windows. A file with such a name (with or without an
/// extension) does not name a file.
const DEVICE_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM1", "COM2", "COM3", "COM4", "COM5",
    "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8",
    "LPT9",
];

/// Read the process number from the name of a temporary file of this writer.
/// The exact pattern is `bladesurge-write-<pid>-<number>.tmp`. The case does
/// not matter. Each other name gives `None`.
fn temp_pid(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let middle = lower
        .strip_prefix(config::TEMP_FILE_PREFIX)?
        .strip_suffix(config::TEMP_FILE_SUFFIX)?;
    let (pid, number) = middle.split_once('-')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    (digits(pid) && digits(number)).then(|| pid.parse().ok())?
}

/// Tell if a file name is a temporary file of this writer.
pub fn is_temp_name(name: &str) -> bool {
    temp_pid(name).is_some()
}

/// The code of the system for an identifier that no process has.
const ERROR_INVALID_PARAMETER: i32 = 87;
/// The exit code of a process that runs.
const STILL_ACTIVE: u32 = 259;

/// Tell if a process with this number runs. If the code cannot tell, it says
/// yes, so a file of an unknown owner stays.
fn pid_runs(pid: u32) -> bool {
    // SAFETY: The call has only value arguments. It gives a new handle or an
    // error.
    let opened = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
    let handle = match opened {
        Ok(handle) => handle,
        Err(error) => {
            let code = error.code().0;
            let code = if (code as u32) >> 16 == 0x8007 {
                code & 0xFFFF
            } else {
                code
            };
            return code != ERROR_INVALID_PARAMETER;
        }
    };
    let mut code = 0_u32;
    // SAFETY: The handle is a valid process handle with the right to query.
    // `code` is a valid value that lives longer than the call.
    let result = unsafe { GetExitCodeProcess(handle, &mut code) };
    // SAFETY: The handle comes from OpenProcess and nothing else closes it.
    let _ = unsafe { CloseHandle(handle) };
    result.is_err() || code == STILL_ACTIVE
}

/// Tell if a leftover can be removed: its process is the own process (the
/// writes of one process run one after the other) or it does not run.
fn leftover_is_free(pid: u32) -> bool {
    pid == std::process::id() || !pid_runs(pid)
}

/// Tell if one part of a path is a name that Windows can use for a normal
/// file.
fn is_safe_part(part: &str) -> bool {
    if part.is_empty() || part.chars().count() > config::PATH_PART_MAX_LEN {
        return false;
    }
    // Windows ignores a dot and a space at the end of a name.
    if part.ends_with('.') || part.ends_with(' ') {
        return false;
    }
    if part.chars().any(|c| {
        c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | ':' | '\\' | '/')
    }) {
        return false;
    }
    // The device name counts with each extension, and with spaces before the
    // first dot.
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
    !DEVICE_NAMES
        .iter()
        .any(|device| device.eq_ignore_ascii_case(stem))
}

/// Make the parts of a relative path. Give `None` if the path is not safe.
fn safe_parts(relative: &str) -> Option<Vec<&str>> {
    if !is_valid_relative(relative) {
        return None;
    }
    let parts: Vec<&str> = relative.split('/').collect();
    parts.iter().all(|part| is_safe_part(part)).then_some(parts)
}

/// The write access to the two `Data` folders.
#[derive(Clone, Debug)]
pub struct RiotFileWriter {
    client_data: PathBuf,
    lol_data: PathBuf,
}

impl RiotFileWriter {
    /// Make a writer for two root folders. It writes nothing.
    pub fn new(client_data: PathBuf, lol_data: PathBuf) -> Self {
        Self {
            client_data,
            lol_data,
        }
    }

    /// Make a writer from the value of `%LOCALAPPDATA%` and the data of the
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

    /// Remove the leftovers of the writer in both roots and in their
    /// sub-folders. It is a best effort: a failure stops nothing, and the
    /// function makes no folder. It enters no link and no junction, and it
    /// removes only a plain file with the exact name pattern. A file of a
    /// process that still runs stays. Give the number of removed files.
    pub fn clean_leftovers(&self) -> usize {
        let mut removed = 0;
        let mut seen = 0;
        for root in [SaveRoot::RiotClientData, SaveRoot::LolData] {
            let path = self.root_path(root);
            if !matches!(plain_metadata(path), Ok(metadata) if metadata.is_dir()) {
                continue;
            }
            clean_tree(path, 0, &mut seen, &mut removed);
        }
        removed
    }

    /// Check the root. If `make` is true, make a root that does not exist.
    /// Give `false` for a root that does not exist and is not made.
    fn check_root(&self, root: SaveRoot, make: bool) -> Result<bool, FileError> {
        let path = self.root_path(root);
        match plain_metadata(path) {
            Ok(metadata) if metadata.is_dir() => Ok(true),
            Ok(_) => Err(plain(FileErrorKind::Other)),
            Err(error) if error.kind == FileErrorKind::Missing => {
                if !make {
                    return Ok(false);
                }
                fs::create_dir_all(path).map_err(|error| from_io(&error))?;
                // Look again. The folder can be a link now.
                match plain_metadata(path) {
                    Ok(metadata) if metadata.is_dir() => Ok(true),
                    Ok(_) => Err(plain(FileErrorKind::Other)),
                    Err(error) => Err(error),
                }
            }
            Err(error) => Err(error),
        }
    }

    /// Go to the folder of the target. Make the missing folders if `make` is
    /// true. Give `None` for a folder that does not exist and is not made.
    fn folder_of(
        &self,
        root: SaveRoot,
        parts: &[&str],
        make: bool,
    ) -> Result<Option<PathBuf>, FileError> {
        if !self.check_root(root, make)? {
            return Ok(None);
        }
        let mut path = self.root_path(root).to_path_buf();
        for part in &parts[..parts.len() - 1] {
            path.push(part);
            match plain_metadata(&path) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Err(plain(FileErrorKind::Other)),
                Err(error) if error.kind == FileErrorKind::Missing => {
                    if !make {
                        return Ok(None);
                    }
                    fs::create_dir(&path).map_err(|error| from_io(&error))?;
                    // Look again. The new folder must be a plain folder.
                    if !plain_metadata(&path)?.is_dir() {
                        return Err(plain(FileErrorKind::Other));
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Ok(Some(path))
    }
}

/// Remove the old temporary files of the writer in a folder, except the
/// files of a process that still runs.
fn remove_leftovers(folder: &Path) -> Result<(), FileError> {
    for entry in fs::read_dir(folder).map_err(|error| from_io(&error))? {
        let entry = entry.map_err(|error| from_io(&error))?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // The file of a process that still runs stays.
        match temp_pid(&name) {
            Some(pid) if leftover_is_free(pid) => {}
            _ => continue,
        }
        let path = entry.path();
        // Remove only a plain file. A link of this name stays.
        match plain_metadata(&path) {
            Ok(metadata) if metadata.is_file() => {
                fs::remove_file(&path).map_err(|error| from_io(&error))?;
            }
            _ => return Err(plain(FileErrorKind::Other)),
        }
    }
    Ok(())
}

/// Look into one folder and its sub-folders. The limits of the reader hold.
fn clean_tree(folder: &Path, depth: usize, seen: &mut usize, removed: &mut usize) {
    if depth > config::LIST_MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        *seen += 1;
        if *seen > config::LIST_MAX_ENTRIES {
            return;
        }
        let path = entry.path();
        // A link or a junction is not entered and not removed.
        let Ok(metadata) = plain_metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            clean_tree(&path, depth + 1, seen, removed);
        } else if metadata.is_file()
            && let Some(name) = entry.file_name().to_str()
            && let Some(pid) = temp_pid(name)
            && leftover_is_free(pid)
            && fs::remove_file(&path).is_ok()
        {
            *removed += 1;
        }
    }
}

/// Make a name for a temporary file in a folder that is new in this run.
fn temp_path(folder: &Path) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    folder.join(format!(
        "{}{}-{number}{}",
        config::TEMP_FILE_PREFIX,
        std::process::id(),
        config::TEMP_FILE_SUFFIX
    ))
}

/// Write the bytes into a new file and flush them to the disk.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file: File = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A path as a UTF-16 string with the end zero.
fn wide(path: &Path) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = path.as_os_str().encode_wide().collect();
    if units.contains(&0) {
        return None;
    }
    units.push(0);
    Some(units)
}

/// Replace the target with the temporary file in one step.
///
/// The code calls `MoveFileExW` and not `std::fs::rename`. The standard
/// function gives "access denied" for a target that another process has
/// open. `MoveFileExW` gives the sharing violation, which the core tries
/// again.
fn replace_file(temp: &Path, target: &Path) -> Result<(), io::Error> {
    let from = wide(temp).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let to = wide(target).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: `from` and `to` are strings with an end zero. They live longer
    // than the call. The flags are valid values of the function.
    unsafe {
        MoveFileExW(
            PCWSTR(from.as_ptr()),
            PCWSTR(to.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(|error| {
        let code = error.code().0;
        let code = if (code as u32) >> 16 == 0x8007 {
            code & 0xFFFF
        } else {
            code
        };
        io::Error::from_raw_os_error(code)
    })
}

/// The code of the system for "access denied".
const ERROR_ACCESS_DENIED: i32 = 5;
/// The right to delete a file. A replace and a remove need it.
const DELETE_ACCESS: u32 = 0x0001_0000;
/// The share mode that allows a read, a write and a delete by others.
const SHARE_ALL: u32 = 0x7;

/// Make a file error from the error of a replace or a remove of `target`.
///
/// Windows gives "access denied" when another process has the file open
/// without the share right to delete. This looks the same as a real lack of
/// rights. The code opens the file with the right to delete: a sharing
/// violation there shows that another process uses the file.
fn replace_error(error: &io::Error, target: &Path) -> FileError {
    use std::os::windows::fs::OpenOptionsExt;
    let first = from_io(error);
    if error.raw_os_error() != Some(ERROR_ACCESS_DENIED) {
        return first;
    }
    match OpenOptions::new()
        .access_mode(DELETE_ACCESS)
        .share_mode(SHARE_ALL)
        .open(target)
    {
        Err(probe) => {
            let second = from_io(&probe);
            if second.kind == FileErrorKind::Locked {
                second
            } else {
                first
            }
        }
        Ok(_) => first,
    }
}

impl SessionFileWriter for RiotFileWriter {
    fn write(&self, root: SaveRoot, relative: &str, bytes: &[u8]) -> Result<(), FileError> {
        let parts = safe_parts(relative).ok_or_else(|| plain(FileErrorKind::Other))?;
        let folder = self
            .folder_of(root, &parts, true)?
            .ok_or_else(|| plain(FileErrorKind::Other))?;
        let target = folder.join(parts[parts.len() - 1]);
        // The target must be a plain file or must not exist.
        match fs::symlink_metadata(&target) {
            Ok(metadata) if is_reparse(&metadata) || !metadata.is_file() => {
                return Err(plain(FileErrorKind::Other));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(from_io(&error)),
        }
        remove_leftovers(&folder)?;

        let temp = temp_path(&folder);
        let result = write_new(&temp, bytes)
            .and_then(|()| replace_file(&temp, &target))
            .map_err(|error| replace_error(&error, &target));
        if result.is_err() {
            // Best effort. A leftover has a name that the next write removes.
            let _ = fs::remove_file(&temp);
        }
        result
    }

    fn remove(&self, root: SaveRoot, relative: &str) -> Result<(), FileError> {
        let parts = safe_parts(relative).ok_or_else(|| plain(FileErrorKind::Other))?;
        // A folder that does not exist means that the file does not exist.
        let Some(folder) = self.folder_of(root, &parts, false)? else {
            return Ok(());
        };
        let target = folder.join(parts[parts.len() - 1]);
        match fs::symlink_metadata(&target) {
            Ok(metadata) if is_reparse(&metadata) || !metadata.is_file() => {
                Err(plain(FileErrorKind::Other))
            }
            Ok(_) => match fs::remove_file(&target) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other.map_err(|error| replace_error(&error, &target)),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(from_io(&error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bladesurge_core::riot::files::{SessionFileSource, SessionFileWriter};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "bladesurge-writer-test-{}-{number}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp folder");
            Self(dir)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }

        fn put(&self, relative: &str, bytes: &[u8]) {
            let path = self.path(relative);
            fs::create_dir_all(path.parent().expect("parent")).expect("folders");
            fs::write(path, bytes).expect("write");
        }

        fn get(&self, relative: &str) -> Vec<u8> {
            fs::read(self.path(relative)).expect("read")
        }

        fn names(&self, relative: &str) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(self.path(relative))
                .expect("read_dir")
                .map(|entry| {
                    entry
                        .expect("entry")
                        .file_name()
                        .into_string()
                        .expect("name")
                })
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            // A junction is removed first, so the delete does not follow it.
            for name in ["client/link", "client/sub/link", "lol"] {
                let _ = fs::remove_dir(self.0.join(name));
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn writer(dir: &TempDir) -> RiotFileWriter {
        RiotFileWriter::new(dir.path("client"), dir.path("lol"))
    }

    fn make_junction(link: &Path, target: &Path) {
        // `mklink` refuses a forward slash.
        let link = link.to_string_lossy().replace('/', "\\");
        let target = target.to_string_lossy().replace('/', "\\");
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        assert!(ok, "the test needs mklink /J");
    }

    const CLIENT: SaveRoot = SaveRoot::RiotClientData;

    #[test]
    fn a_new_file_is_written_and_no_temporary_file_stays() {
        let dir = TempDir::new();
        writer(&dir)
            .write(CLIENT, "a.txt", b"synthetic")
            .expect("write");
        assert_eq!(dir.get("client/a.txt"), b"synthetic");
        assert_eq!(dir.names("client"), ["a.txt"]);
    }

    #[test]
    fn the_root_is_made_when_it_is_missing() {
        let dir = TempDir::new();
        writer(&dir)
            .write(SaveRoot::LolData, "a.txt", b"1")
            .expect("write");
        assert_eq!(dir.get("lol/a.txt"), b"1");
    }

    #[test]
    fn a_file_is_replaced() {
        let dir = TempDir::new();
        dir.put("client/a.txt", b"old-and-long");
        writer(&dir).write(CLIENT, "a.txt", b"new").expect("write");
        assert_eq!(dir.get("client/a.txt"), b"new");
        assert_eq!(dir.names("client"), ["a.txt"]);
    }

    #[test]
    fn an_empty_file_is_written() {
        let dir = TempDir::new();
        writer(&dir).write(CLIENT, "a.txt", b"").expect("write");
        assert!(dir.get("client/a.txt").is_empty());
    }

    #[test]
    fn the_folders_are_made() {
        let dir = TempDir::new();
        writer(&dir)
            .write(CLIENT, "one/two/three.txt", b"deep")
            .expect("write");
        assert_eq!(dir.get("client/one/two/three.txt"), b"deep");
        assert_eq!(dir.names("client/one/two"), ["three.txt"]);
    }

    #[test]
    fn a_remove_deletes_the_file_and_keeps_the_folder() {
        let dir = TempDir::new();
        dir.put("client/sub/a.txt", b"1");
        dir.put("client/b.txt", b"2");
        let files = writer(&dir);
        files.remove(CLIENT, "sub/a.txt").expect("remove");
        assert!(!dir.path("client/sub/a.txt").exists());
        assert!(dir.path("client/sub").is_dir());
        assert!(dir.path("client/b.txt").exists());
    }

    #[test]
    fn a_missing_file_is_not_an_error_at_a_remove() {
        let dir = TempDir::new();
        let files = writer(&dir);
        // The root is missing.
        files.remove(CLIENT, "a.txt").expect("no root");
        files.remove(CLIENT, "x/y/a.txt").expect("no folder");
        dir.put("client/other.txt", b"1");
        files.remove(CLIENT, "a.txt").expect("no file");
        assert!(dir.path("client/other.txt").exists());
        // A remove makes no folder and no root.
        assert!(!dir.path("client/x").exists());
        assert!(!dir.path("lol").exists());
        files
            .remove(SaveRoot::LolData, "a.txt")
            .expect("no lol root");
        assert!(!dir.path("lol").exists());
    }

    #[test]
    fn a_folder_at_the_target_is_refused() {
        let dir = TempDir::new();
        dir.put("client/a/inner.txt", b"1");
        let files = writer(&dir);
        assert_eq!(
            files.write(CLIENT, "a", b"x").unwrap_err().kind,
            FileErrorKind::Other
        );
        assert_eq!(
            files.remove(CLIENT, "a").unwrap_err().kind,
            FileErrorKind::Other
        );
        assert!(dir.path("client/a/inner.txt").exists());
        // A file in the place of a folder of the path.
        dir.put("client/f", b"1");
        assert_eq!(
            files.write(CLIENT, "f/x.txt", b"x").unwrap_err().kind,
            FileErrorKind::Other
        );
    }

    #[test]
    fn a_junction_at_a_parent_is_refused_and_its_target_is_unchanged() {
        let dir = TempDir::new();
        dir.put("outside/secret.txt", b"original");
        dir.put("client/keep.txt", b"1");
        make_junction(&dir.path("client/link"), &dir.path("outside"));
        let files = writer(&dir);

        for relative in ["link/secret.txt", "link/new.txt", "link/deep/new.txt"] {
            assert_eq!(
                files.write(CLIENT, relative, b"changed").unwrap_err().kind,
                FileErrorKind::Other,
                "{relative}"
            );
            assert_eq!(
                files.remove(CLIENT, relative).unwrap_err().kind,
                FileErrorKind::Other,
                "{relative}"
            );
        }
        assert_eq!(dir.names("outside"), ["secret.txt"]);
        assert_eq!(dir.get("outside/secret.txt"), b"original");
    }

    #[test]
    fn a_junction_at_a_deeper_parent_is_refused() {
        let dir = TempDir::new();
        dir.put("outside/secret.txt", b"original");
        dir.put("client/sub/keep.txt", b"1");
        make_junction(&dir.path("client/sub/link"), &dir.path("outside"));
        let files = writer(&dir);
        assert_eq!(
            files
                .write(CLIENT, "sub/link/secret.txt", b"changed")
                .unwrap_err()
                .kind,
            FileErrorKind::Other
        );
        assert_eq!(dir.get("outside/secret.txt"), b"original");
        assert_eq!(dir.names("outside"), ["secret.txt"]);
    }

    #[test]
    fn a_junction_at_the_target_is_refused_and_its_target_is_unchanged() {
        let dir = TempDir::new();
        dir.put("outside/secret.txt", b"original");
        dir.put("client/keep.txt", b"1");
        make_junction(&dir.path("client/link"), &dir.path("outside"));
        let files = writer(&dir);
        assert_eq!(
            files.write(CLIENT, "link", b"changed").unwrap_err().kind,
            FileErrorKind::Other
        );
        assert_eq!(
            files.remove(CLIENT, "link").unwrap_err().kind,
            FileErrorKind::Other
        );
        assert_eq!(dir.get("outside/secret.txt"), b"original");
        assert_eq!(dir.names("outside"), ["secret.txt"]);
        assert!(dir.path("client/link").exists());
    }

    #[test]
    fn a_junction_as_root_is_refused() {
        let dir = TempDir::new();
        dir.put("outside/secret.txt", b"original");
        make_junction(&dir.path("lol"), &dir.path("outside"));
        let files = writer(&dir);
        assert_eq!(
            files
                .write(SaveRoot::LolData, "secret.txt", b"changed")
                .unwrap_err()
                .kind,
            FileErrorKind::Other
        );
        assert_eq!(
            files
                .remove(SaveRoot::LolData, "secret.txt")
                .unwrap_err()
                .kind,
            FileErrorKind::Other
        );
        assert_eq!(dir.get("outside/secret.txt"), b"original");
        assert_eq!(dir.names("outside"), ["secret.txt"]);
    }

    #[test]
    fn a_locked_target_gives_locked_and_no_temporary_file_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TempDir::new();
        dir.put("client/a.txt", b"original");
        // Share mode 0: no other open and no replace is allowed.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.path("client/a.txt"))
            .expect("open");
        let files = writer(&dir);
        let error = files.write(CLIENT, "a.txt", b"changed").unwrap_err();
        assert_eq!(error.kind, FileErrorKind::Locked, "{error:?}");
        let error = files.remove(CLIENT, "a.txt").unwrap_err();
        assert_eq!(error.kind, FileErrorKind::Locked, "{error:?}");
        assert_eq!(dir.names("client"), ["a.txt"]);
        drop(held);
        assert_eq!(dir.get("client/a.txt"), b"original");
        // The same call works when the lock ends.
        files.write(CLIENT, "a.txt", b"changed").expect("write");
        assert_eq!(dir.get("client/a.txt"), b"changed");
    }

    #[test]
    fn a_target_that_another_process_reads_gives_locked() {
        // The usual case: Riot Client keeps the file open with a read share.
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TempDir::new();
        dir.put("client/a.txt", b"original");
        let held = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(dir.path("client/a.txt"))
            .expect("open");
        let files = writer(&dir);
        let error = files.write(CLIENT, "a.txt", b"changed").unwrap_err();
        assert_eq!(error.kind, FileErrorKind::Locked, "{error:?}");
        assert_eq!(dir.names("client"), ["a.txt"]);
        drop(held);
        assert_eq!(dir.get("client/a.txt"), b"original");
    }

    #[test]
    fn a_failed_write_leaves_no_temporary_file() {
        let dir = TempDir::new();
        // The target is a folder: refused before the temporary file.
        dir.put("client/a/inner.txt", b"1");
        let _ = writer(&dir).write(CLIENT, "a", b"x");
        assert_eq!(dir.names("client"), ["a"]);
        // The rename fails when a folder of the same name appears after the
        // check. Simulate it with a file that cannot be replaced: a read-only
        // file.
        dir.put("client/ro.txt", b"original");
        let mut permissions = fs::metadata(dir.path("client/ro.txt"))
            .expect("metadata")
            .permissions();
        permissions.set_readonly(true);
        fs::set_permissions(dir.path("client/ro.txt"), permissions).expect("permissions");
        let result = writer(&dir).write(CLIENT, "ro.txt", b"changed");
        let mut permissions = fs::metadata(dir.path("client/ro.txt"))
            .expect("metadata")
            .permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(dir.path("client/ro.txt"), permissions).expect("permissions");
        // Windows can replace a read-only file or refuse it. In both cases no
        // temporary file stays.
        let names = dir.names("client");
        assert!(names.iter().all(|name| !is_temp_name(name)), "{names:?}");
        if result.is_err() {
            assert_eq!(dir.get("client/ro.txt"), b"original");
        }
    }

    #[test]
    fn a_path_that_leaves_the_root_is_refused() {
        let dir = TempDir::new();
        dir.put("outside.txt", b"original");
        let files = writer(&dir);
        for relative in [
            "../outside.txt",
            "a/../../outside.txt",
            "..",
            "/outside.txt",
            "\\outside.txt",
            "..\\outside.txt",
            "C:/outside.txt",
            "C:outside.txt",
            "",
            "a//b",
            "./a",
        ] {
            assert_eq!(
                files.write(CLIENT, relative, b"x").unwrap_err().kind,
                FileErrorKind::Other,
                "{relative:?}"
            );
            assert_eq!(
                files.remove(CLIENT, relative).unwrap_err().kind,
                FileErrorKind::Other,
                "{relative:?}"
            );
        }
        assert_eq!(dir.get("outside.txt"), b"original");
        assert!(!dir.path("client").exists());
    }

    #[test]
    fn a_colon_is_refused_so_no_alternate_stream_is_made() {
        let dir = TempDir::new();
        dir.put("client/a.txt", b"original");
        let files = writer(&dir);
        for relative in ["a.txt:stream", "a.txt::$DATA", "sub:x/a.txt"] {
            assert_eq!(
                files.write(CLIENT, relative, b"x").unwrap_err().kind,
                FileErrorKind::Other,
                "{relative:?}"
            );
            assert_eq!(
                files.remove(CLIENT, relative).unwrap_err().kind,
                FileErrorKind::Other,
                "{relative:?}"
            );
        }
        assert_eq!(dir.get("client/a.txt"), b"original");
        assert_eq!(dir.names("client"), ["a.txt"]);
    }

    #[test]
    fn a_device_name_is_refused() {
        let dir = TempDir::new();
        let files = writer(&dir);
        for relative in [
            "CON",
            "con",
            "NUL",
            "nul.txt",
            "Aux.tar.gz",
            "PRN",
            "COM1",
            "com9.log",
            "LPT1",
            "lpt3.x",
            "CONIN$",
            "CONOUT$",
            "NUL .txt",
            "sub/NUL",
            "NUL/a.txt",
        ] {
            assert_eq!(
                files.write(CLIENT, relative, b"x").unwrap_err().kind,
                FileErrorKind::Other,
                "{relative:?}"
            );
            assert_eq!(
                files.remove(CLIENT, relative).unwrap_err().kind,
                FileErrorKind::Other,
                "{relative:?}"
            );
        }
        assert!(!dir.path("client").exists());
    }

    #[test]
    fn a_name_that_windows_does_not_allow_is_refused() {
        let dir = TempDir::new();
        let files = writer(&dir);
        let long = "a".repeat(config::PATH_PART_MAX_LEN + 1);
        for relative in [
            "a.",
            "a ",
            "a<b",
            "a>b",
            "a\"b",
            "a|b",
            "a?b",
            "a*b",
            "a\tb",
            "sub./a",
            long.as_str(),
        ] {
            assert_eq!(
                files.write(CLIENT, relative, b"x").unwrap_err().kind,
                FileErrorKind::Other,
                "{relative:?}"
            );
        }
        // Names that look like device names, but are not.
        for relative in ["console.txt", "COM10", "nulled", "com", "lpt"] {
            files.write(CLIENT, relative, b"x").expect(relative);
        }
    }

    #[test]
    fn the_leftovers_of_the_pattern_are_removed_before_a_write() {
        let dir = TempDir::new();
        dir.put("client/bladesurge-write-1-0.tmp", b"old secret copy");
        dir.put("client/BladeSurge-Write-2-7.TMP", b"old secret copy");
        dir.put("client/bladesurge-write-notours.dat", b"keep");
        dir.put("client/other.tmp", b"keep");
        dir.put("client/sub/bladesurge-write-3-1.tmp", b"other folder");
        writer(&dir).write(CLIENT, "a.txt", b"new").expect("write");
        assert_eq!(
            dir.names("client"),
            ["a.txt", "bladesurge-write-notours.dat", "other.tmp", "sub"]
        );
        // Only the folder of the write is cleaned.
        assert!(dir.path("client/sub/bladesurge-write-3-1.tmp").exists());
    }

    #[test]
    fn a_leftover_that_is_a_folder_stops_the_write() {
        let dir = TempDir::new();
        dir.put("client/bladesurge-write-1-0.tmp/inner.txt", b"1");
        let error = writer(&dir).write(CLIENT, "a.txt", b"x").unwrap_err();
        assert_eq!(error.kind, FileErrorKind::Other);
        assert!(!dir.path("client/a.txt").exists());
    }

    #[test]
    fn the_temp_name_test_is_exact() {
        assert!(is_temp_name("bladesurge-write-12-3.tmp"));
        assert!(is_temp_name("BLADESURGE-WRITE-12-3.TMP"));
        assert!(!is_temp_name("bladesurge-write-.tmp"));
        assert!(!is_temp_name("bladesurge-write-12-3.dat"));
        assert!(!is_temp_name("x-bladesurge-write-12-3.tmp"));
        assert!(!is_temp_name("RiotGamesPrivateSettings.yaml"));
    }

    #[test]
    fn only_the_exact_pattern_is_a_leftover() {
        for name in [
            "bladesurge-write-1-0.tmp",
            "Bladesurge-Write-4242-17.TMP",
            "bladesurge-write-99999999-1.tmp",
        ] {
            assert!(is_temp_name(name), "{name}");
        }
        for name in [
            "bladesurge-write-.tmp",
            "bladesurge-write-1.tmp",
            "bladesurge-write-a-1.tmp",
            "bladesurge-write-1-b.tmp",
            "bladesurge-write-1-2-3.tmp",
            "bladesurge-write-1-2.tmp.bak",
            "bladesurge-write-notours.tmp",
            "bladesurge-write-99999999999-1.tmp",
            "RiotGamesPrivateSettings.yaml",
        ] {
            assert!(!is_temp_name(name), "{name}");
        }
    }

    fn own(number: u32) -> String {
        format!("bladesurge-write-{}-{number}.tmp", std::process::id())
    }

    #[test]
    fn the_cleanup_removes_the_leftovers_in_both_roots_and_in_sub_folders() {
        let dir = TempDir::new();
        dir.put(&format!("client/{}", own(1)), b"old secret copy");
        dir.put(&format!("client/a/b/{}", own(2)), b"old secret copy");
        dir.put(&format!("lol/{}", own(3)), b"old secret copy");
        dir.put("client/keep.txt", b"keep");
        dir.put("client/bladesurge-write-notours.tmp", b"keep");
        dir.put("lol/other.tmp", b"keep");
        assert_eq!(writer(&dir).clean_leftovers(), 3);
        assert_eq!(
            dir.names("client"),
            ["a", "bladesurge-write-notours.tmp", "keep.txt"]
        );
        assert_eq!(dir.names("client/a/b"), Vec::<String>::new());
        assert_eq!(dir.names("lol"), ["other.tmp"]);
    }

    #[test]
    fn the_cleanup_makes_no_folder_and_does_not_fail_for_a_missing_root() {
        let dir = TempDir::new();
        assert_eq!(writer(&dir).clean_leftovers(), 0);
        assert!(!dir.path("client").exists());
        assert!(!dir.path("lol").exists());
    }

    #[test]
    fn the_cleanup_does_not_enter_a_junction_and_does_not_remove_a_junction() {
        let dir = TempDir::new();
        dir.put(&format!("outside/{}", own(1)), b"not ours to remove");
        dir.put("client/keep.txt", b"1");
        make_junction(&dir.path("client/link"), &dir.path("outside"));
        // A junction as a root is not entered either.
        make_junction(&dir.path("lol"), &dir.path("outside"));
        assert_eq!(writer(&dir).clean_leftovers(), 0);
        assert!(dir.path(&format!("outside/{}", own(1))).exists());
        assert!(dir.path("client/link").exists());
    }

    #[test]
    fn the_cleanup_keeps_the_file_of_a_process_that_still_runs() {
        let dir = TempDir::new();
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let mut child = std::process::Command::new(
            std::path::Path::new(&root)
                .join("System32")
                .join("ping.exe"),
        )
        .args(["-n", "60", "127.0.0.1"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn");
        let live = format!("bladesurge-write-{}-1.tmp", child.id());
        dir.put(&format!("client/{live}"), b"1");
        // A process number that no process has.
        dir.put("client/bladesurge-write-4294967295-1.tmp", b"1");
        dir.put(&format!("client/{}", own(5)), b"1");
        let removed = writer(&dir).clean_leftovers();
        assert_eq!(removed, 2);
        assert_eq!(dir.names("client"), std::slice::from_ref(&live));
        // The write of the same folder keeps it too.
        writer(&dir).write(CLIENT, "a.txt", b"x").expect("write");
        assert!(dir.path(&format!("client/{live}")).exists());
        // After the end of the process the file can go.
        child.kill().expect("kill");
        child.wait().expect("wait");
        assert_eq!(writer(&dir).clean_leftovers(), 1);
        assert_eq!(dir.names("client"), ["a.txt"]);
    }

    #[test]
    fn the_reader_skips_a_leftover() {
        let dir = TempDir::new();
        dir.put("client/a.txt", b"1");
        dir.put("client/sub/b.txt", b"2");
        dir.put("client/bladesurge-write-1-0.tmp", b"leftover");
        dir.put("client/sub/bladesurge-write-1-1.tmp", b"leftover");
        let source = crate::riot_files::RiotFiles::new(dir.path("client"), dir.path("lol"));
        assert_eq!(source.list(CLIENT).expect("list"), ["a.txt", "sub/b.txt"]);
    }

    #[test]
    fn an_error_holds_no_path_and_no_content() {
        let dir = TempDir::new();
        dir.put("client/sub/a.txt", b"1");
        let files = writer(&dir);
        let error = files
            .write(CLIENT, "sub/CON", b"synthetic-secret-bytes")
            .unwrap_err();
        let text = format!("{error:?}");
        assert!(!text.contains("synthetic"));
        assert!(!text.contains("bladesurge-writer-test"));
        assert!(!text.contains("sub"));
    }

    #[test]
    fn the_real_roots_come_from_the_config() {
        let files = RiotFileWriter::from_local_app_data(Path::new("C:\\synthetic"));
        assert!(files.client_data.ends_with(config::RIOT_CLIENT_DATA_DIR));
        assert!(files.lol_data.ends_with(config::LOL_DATA_DIR));
    }
}
