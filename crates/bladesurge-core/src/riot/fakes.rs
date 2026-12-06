//! Fakes of the traits of this module, for tests. All data is synthetic.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use zeroize::Zeroizing;

use super::api::{
    ApiCall, ApiConnector, ApiError, Puuid, RiotClientApi, SessionKind, SessionState,
};
use super::files::{FileError, FileErrorKind, SaveRoot, SessionFileSource};
use super::lockfile::{LockfilePassword, LockfileSource};
use super::process::{Clock, ProcessError, ProcessInfo, ProcessSource};
use super::save::{SaveObserver, SaveStep};
use crate::vault::{CHALLENGE_LEN, KeySource, KeySourceError, StoreError, VaultKey, VaultStore};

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

/// A process list that the test and the fake API share.
///
/// The second field is a list of changes. Call number `n` (from 1) of
/// `list` first adds the processes of the change for `n`, if there is one.
#[derive(Clone, Default)]
pub(crate) struct FakeProcesses(
    pub(crate) Rc<RefCell<Vec<ProcessInfo>>>,
    pub(crate) Rc<RefCell<Vec<(u32, ProcessInfo)>>>,
    Rc<Cell<u32>>,
);

impl FakeProcesses {
    /// Add a process just before call number `call` of `list`.
    pub(crate) fn start_at_call(&self, call: u32, process: ProcessInfo) {
        self.1.borrow_mut().push((call, process));
    }

    /// The number of calls of `list`.
    pub(crate) fn calls(&self) -> u32 {
        self.2.get()
    }
}

impl ProcessSource for FakeProcesses {
    fn list(&self) -> Result<Vec<ProcessInfo>, ProcessError> {
        let call = self.2.get() + 1;
        self.2.set(call);
        let starting: Vec<ProcessInfo> = self
            .1
            .borrow()
            .iter()
            .filter(|(at, _)| *at == call)
            .map(|(_, process)| process.clone())
            .collect();
        self.0.borrow_mut().extend(starting);
        Ok(self.0.borrow().clone())
    }
}

/// A lockfile in memory.
///
/// If the second field holds a script, the lockfile is gone after the first
/// quit of that script. This is what a clean close of Riot Client does.
#[derive(Default)]
pub(crate) struct FakeLockfile(
    pub(crate) RefCell<Option<String>>,
    pub(crate) RefCell<Option<Rc<ApiScript>>>,
);

impl LockfileSource for FakeLockfile {
    fn read(&self) -> Result<Option<Zeroizing<String>>, FileError> {
        if let Some(script) = self.1.borrow().as_ref()
            && script.quits.get() > 0
        {
            return Ok(None);
        }
        Ok(self.0.borrow().clone().map(Zeroizing::new))
    }
}

/// The script of a fake Riot Client.
pub(crate) struct ApiScript {
    pub(crate) state: Cell<SessionState>,
    pub(crate) puuid: RefCell<String>,
    pub(crate) connects: Cell<u32>,
    pub(crate) quits: Cell<u32>,
    /// A quit stops the client processes, if this is true.
    pub(crate) quit_stops_client: Cell<bool>,
    pub(crate) processes: FakeProcesses,
    /// The error of the session call, if there is one.
    pub(crate) session_error: Cell<Option<ApiError>>,
    /// The error of the quit call, if there is one. The quit still stops the
    /// client processes if `quit_stops_client` is true.
    pub(crate) quit_error: Cell<Option<ApiError>>,
}

impl ApiScript {
    pub(crate) fn new(processes: FakeProcesses, puuid: &str) -> Rc<Self> {
        Rc::new(Self {
            state: Cell::new(SessionState {
                kind: SessionKind::Authenticated,
                persist_login: true,
            }),
            puuid: RefCell::new(puuid.to_owned()),
            connects: Cell::new(0),
            quits: Cell::new(0),
            quit_stops_client: Cell::new(true),
            processes,
            session_error: Cell::new(None),
            quit_error: Cell::new(None),
        })
    }
}

pub(crate) struct FakeConnector(pub(crate) Rc<ApiScript>);

struct FakeApi(Rc<ApiScript>);

impl ApiConnector for FakeConnector {
    fn connect<'a>(
        &'a self,
        _port: u16,
        _password: &LockfilePassword,
    ) -> Result<Box<dyn RiotClientApi + 'a>, ApiError> {
        self.0.connects.set(self.0.connects.get() + 1);
        Ok(Box::new(FakeApi(Rc::clone(&self.0))))
    }
}

impl RiotClientApi for FakeApi {
    fn session_state(&self) -> Result<SessionState, ApiError> {
        if let Some(error) = self.0.session_error.get() {
            return Err(error);
        }
        Ok(self.0.state.get())
    }

    fn active_puuid(&self) -> Result<Puuid, ApiError> {
        Puuid::parse(&self.0.puuid.borrow()).map_err(|_| ApiError {
            call: ApiCall::ActivePuuid,
            kind: super::api::ApiErrorKind::BadAnswer,
            status: None,
            os_code: None,
        })
    }

    fn quit(&self) -> Result<(), ApiError> {
        self.0.quits.set(self.0.quits.get() + 1);
        if self.0.quit_stops_client.get() {
            self.0.processes.0.borrow_mut().clear();
        }
        match self.0.quit_error.get() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

/// An observer that records the steps.
#[derive(Default)]
pub(crate) struct RecordingObserver(pub(crate) RefCell<Vec<SaveStep>>);

impl SaveObserver for RecordingObserver {
    fn step(&self, step: SaveStep) {
        self.0.borrow_mut().push(step);
    }
}

/// A key source that counts the calls. One call is one gesture.
pub(crate) struct FakeKeys {
    key: [u8; 32],
    pub(crate) calls: Cell<u32>,
    pub(crate) error: Cell<Option<KeySourceError>>,
}

impl FakeKeys {
    pub(crate) fn new() -> Self {
        Self {
            key: [0x11; 32],
            calls: Cell::new(0),
            error: Cell::new(None),
        }
    }
}

impl KeySource for FakeKeys {
    fn derive_key(&self, _challenge: &[u8; CHALLENGE_LEN]) -> Result<VaultKey, KeySourceError> {
        self.calls.set(self.calls.get() + 1);
        match self.error.get() {
            Some(error) => Err(error),
            None => Ok(VaultKey::new(&self.key)),
        }
    }
}

/// A vault file in memory.
#[derive(Default)]
pub(crate) struct MemStore(pub(crate) RefCell<Option<Vec<u8>>>);

impl VaultStore for MemStore {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), StoreError> {
        *self.0.borrow_mut() = Some(bytes.to_vec());
        Ok(())
    }
}
