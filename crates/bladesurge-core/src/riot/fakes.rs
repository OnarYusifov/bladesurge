//! Fakes of the traits of this module, for tests. All data is synthetic.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::time::Duration;

use zeroize::Zeroizing;

use super::files::{FileError, FileErrorKind, SaveRoot, SessionFileSource};
use super::process::Clock;

/// A clock that does not wait. It counts the pauses.
#[derive(Default)]
pub(crate) struct FakeClock {
    slept: Cell<Duration>,
    sleeps: Cell<u32>,
}

impl FakeClock {
    pub(crate) fn slept(&self) -> Duration {
        self.slept.get()
    }

    pub(crate) fn sleeps(&self) -> u32 {
        self.sleeps.get()
    }
}

impl Clock for FakeClock {
    fn now_unix(&self) -> u64 {
        1_700_000_000
    }

    fn sleep(&self, duration: Duration) {
        self.sleeps.set(self.sleeps.get() + 1);
        self.slept.set(self.slept.get() + duration);
    }
}

/// Files in memory.
#[derive(Default)]
pub(crate) struct FakeFiles {
    files: RefCell<BTreeMap<(SaveRoot, String), Vec<u8>>>,
    locked: RefCell<BTreeMap<(SaveRoot, String), u32>>,
    reads: Cell<u32>,
}

impl FakeFiles {
    pub(crate) fn put(&self, root: SaveRoot, relative: &str, bytes: &[u8]) {
        self.files
            .borrow_mut()
            .insert((root, relative.to_owned()), bytes.to_vec());
    }

    /// The next `times` reads of the file give the kind `Locked`.
    pub(crate) fn lock(&self, root: SaveRoot, relative: &str, times: u32) {
        self.locked
            .borrow_mut()
            .insert((root, relative.to_owned()), times);
    }

    /// The number of calls of `read`.
    pub(crate) fn reads(&self) -> u32 {
        self.reads.get()
    }
}

impl SessionFileSource for FakeFiles {
    fn list(&self, root: SaveRoot) -> Result<Vec<String>, FileError> {
        Ok(self
            .files
            .borrow()
            .keys()
            .filter(|(listed_root, _)| *listed_root == root)
            .map(|(_, relative)| relative.clone())
            .collect())
    }

    fn read(
        &self,
        root: SaveRoot,
        relative: &str,
        max_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, FileError> {
        self.reads.set(self.reads.get() + 1);
        let key = (root, relative.to_owned());
        if let Some(times) = self.locked.borrow_mut().get_mut(&key)
            && *times > 0
        {
            if *times != u32::MAX {
                *times -= 1;
            }
            return Err(FileError {
                kind: FileErrorKind::Locked,
                os_code: Some(32),
            });
        }
        match self.files.borrow().get(&key) {
            None => Err(FileError {
                kind: FileErrorKind::Missing,
                os_code: Some(2),
            }),
            Some(bytes) if bytes.len() > max_len => Err(FileError {
                kind: FileErrorKind::TooLarge,
                os_code: None,
            }),
            Some(bytes) => Ok(Zeroizing::new(bytes.clone())),
        }
    }
}
