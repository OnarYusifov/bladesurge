//! The file store of the vault.
//!
//! It is the real code behind the `VaultStore` trait of the core.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bladesurge_core::vault::{StoreError, VaultStore};

use crate::config;

/// The vault file in the app folder: `%LOCALAPPDATA%\Bladesurge\vault.bsv`.
///
/// Give the value of `%LOCALAPPDATA%`. The caller reads it from the system.
#[allow(dead_code)] // The tray code uses it from issue #10.
pub fn default_vault_path(local_app_data: &Path) -> PathBuf {
    local_app_data
        .join(config::APP_DATA_DIR_NAME)
        .join(config::VAULT_FILE_NAME)
}

/// A vault file on the disk.
#[derive(Clone, Debug)]
pub struct FileVaultStore {
    path: PathBuf,
}

impl FileVaultStore {
    /// Make a store for a file path. It reads and writes nothing.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The path of the vault file.
    #[allow(dead_code)] // The tray code uses it from issue #10.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The path of the temporary file. It is in the same folder as the vault
    /// file, so that the rename stays on one volume.
    fn temp_path(&self) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".tmp");
        self.path.with_file_name(name)
    }

    fn write_temp(&self, temp: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = File::create(temp)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()
    }
}

fn store_error(error: &io::Error) -> StoreError {
    StoreError {
        os_code: error.raw_os_error(),
    }
}

impl VaultStore for FileVaultStore {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(store_error(&error)),
        }
    }

    /// Write a temporary file, flush it and sync it to the disk, then rename
    /// it over the vault file. A failure leaves the old vault file as it was.
    fn write(&self, bytes: &[u8]) -> Result<(), StoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| store_error(&error))?;
        }
        let temp = self.temp_path();
        let result = self
            .write_temp(&temp, bytes)
            .and_then(|()| fs::rename(&temp, &self.path));
        if let Err(error) = result {
            // Do not leave the temporary file. The vault file is not changed.
            let _ = fs::remove_file(&temp);
            return Err(store_error(&error));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// A unique folder in the temp folder of the system. The drop removes it.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let number = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("bladesurge-test-{}-{number}", std::process::id()));
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn store_in(dir: &TempDir) -> FileVaultStore {
        FileVaultStore::new(dir.0.join("vault.bsv"))
    }

    #[test]
    fn write_then_read_gives_the_same_bytes() {
        let dir = TempDir::new();
        let store = store_in(&dir);
        store.write(b"synthetic bytes").unwrap();
        assert_eq!(
            store.read().unwrap().as_deref(),
            Some(&b"synthetic bytes"[..])
        );
    }

    #[test]
    fn read_without_a_file_gives_none() {
        let dir = TempDir::new();
        assert_eq!(store_in(&dir).read().unwrap(), None);
    }

    #[test]
    fn second_write_replaces_the_first() {
        let dir = TempDir::new();
        let store = store_in(&dir);
        store.write(b"first and longer").unwrap();
        store.write(b"second").unwrap();
        assert_eq!(store.read().unwrap().as_deref(), Some(&b"second"[..]));
    }

    #[test]
    fn no_temporary_file_stays_after_a_write() {
        let dir = TempDir::new();
        let store = store_in(&dir);
        store.write(b"one").unwrap();
        store.write(b"two").unwrap();
        let names: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("vault.bsv")]);
    }

    #[test]
    fn write_makes_the_parent_folder() {
        let dir = TempDir::new();
        let store = FileVaultStore::new(dir.0.join("a").join("b").join("vault.bsv"));
        store.write(b"data").unwrap();
        assert_eq!(store.read().unwrap().as_deref(), Some(&b"data"[..]));
    }

    #[test]
    fn failed_write_leaves_the_old_file() {
        let dir = TempDir::new();
        let store = store_in(&dir);
        store.write(b"old").unwrap();
        // A folder with the name of the temporary file makes the write fail.
        fs::create_dir(store.temp_path()).unwrap();
        assert!(store.write(b"new").is_err());
        assert_eq!(store.read().unwrap().as_deref(), Some(&b"old"[..]));
    }

    #[test]
    fn default_path_is_in_the_app_folder() {
        let path = default_vault_path(Path::new("data"));
        assert_eq!(path, Path::new("data").join("Bladesurge").join("vault.bsv"));
    }
}
