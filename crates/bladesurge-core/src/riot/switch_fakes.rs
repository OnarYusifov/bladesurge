//! One simulated PC for the tests of the switch. All data is synthetic.
//!
//! [`Sim`] implements all traits that the switch needs, and it writes each
//! call that changes something into one event log. A test can then prove the
//! order of the events across the traits.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use zeroize::Zeroizing;

use super::api::{
    ApiCall, ApiConnector, ApiError, ApiErrorKind, Puuid, RiotClientApi, SessionKind, SessionState,
};
use super::close::{ProcessStopper, StopError, StopResult};
use super::config::RiotConfig;
use super::files::{FileError, FileErrorKind, SaveRoot, SessionFileSource, SessionFileWriter};
use super::launch::{ClientStarter, Game, StartError};
use super::lockfile::{LockfilePassword, LockfileSource};
use super::process::{Clock, ProcessError, ProcessInfo, ProcessSource};
use super::prompts::{LolClientApi, PhaseError, Question, SwitchPrompts, WaitControl};
use super::switch::{SwitchDeps, SwitchObserver, SwitchStep};
use crate::vault::{
    AccountId, CHALLENGE_LEN, KeySource, KeySourceError, StoreError, VaultKey, VaultStore,
};

pub(crate) const LOCKFILE: &str = "Riot Client:1234:50000:synthetic-password:https";
pub(crate) const NEW_LOCKFILE: &str = "Riot Client:2000:50001:synthetic-password:https";

type Hook = RefCell<Option<Box<dyn Fn(&Sim)>>>;
type Files = BTreeMap<(SaveRoot, String), Vec<u8>>;

pub(crate) fn process(pid: u32, name: &str) -> ProcessInfo {
    ProcessInfo {
        pid,
        name: name.to_owned(),
    }
}

pub(crate) fn api_error(call: ApiCall, kind: ApiErrorKind) -> ApiError {
    ApiError {
        call,
        kind,
        status: None,
        os_code: None,
    }
}

/// The simulated PC.
pub(crate) struct Sim {
    pub(crate) config: RiotConfig,
    pub(crate) log: RefCell<Vec<String>>,

    // The files.
    files: RefCell<Files>,
    write_calls: Cell<usize>,
    remove_calls: Cell<usize>,
    /// The write call with this number fails once.
    pub(crate) fail_write_at: Cell<Option<usize>>,
    /// Each write call from this number on fails.
    pub(crate) fail_writes_from: Cell<Option<usize>>,
    /// The remove call with this number fails once.
    pub(crate) fail_remove_at: Cell<Option<usize>>,
    /// The next writes of a file give the kind `Locked`.
    pub(crate) locked_writes: Cell<u32>,

    // The processes and the lockfile.
    pub(crate) processes: RefCell<Vec<ProcessInfo>>,
    pub(crate) lockfile: RefCell<Option<String>>,
    /// The lockfile of the new client is not there for the first looks.
    pub(crate) lockfile_delay: Cell<u32>,
    lockfile_reads_after_start: Cell<u32>,
    /// The old lockfile that stays for the first looks after the start.
    pub(crate) stale_lockfile: RefCell<Option<String>>,

    // Riot Client.
    pub(crate) state: Cell<SessionState>,
    /// The states for the first looks before the start. The last one repeats.
    /// If the list is empty, `state` is the answer.
    pub(crate) state_script: RefCell<VecDeque<SessionState>>,
    pub(crate) puuid: RefCell<String>,
    pub(crate) quits: Cell<u32>,
    pub(crate) quit_stops_client: Cell<bool>,
    pub(crate) quit_error: Cell<Option<ApiError>>,
    pub(crate) on_quit: Hook,
    /// The states after the start, one for each look. The last one repeats.
    pub(crate) signin: RefCell<VecDeque<(SessionKind, String)>>,
    current: RefCell<Option<(SessionKind, String)>>,
    started: Cell<bool>,
    pub(crate) started_with: RefCell<Vec<(Game, Vec<String>)>>,
    pub(crate) start_error: Cell<Option<StartError>>,
    /// The check of the start fails.
    pub(crate) check_error: Cell<Option<StartError>>,

    // The LoL client.
    pub(crate) phase: RefCell<Result<String, PhaseError>>,
    pub(crate) phase_calls: Cell<u32>,

    // The stop.
    pub(crate) stops: RefCell<Vec<(u32, String)>>,
    pub(crate) stop_works: Cell<bool>,

    // The questions.
    pub(crate) asked: RefCell<Vec<Question>>,
    pub(crate) match_answer: Cell<bool>,
    pub(crate) not_kept_answer: Cell<bool>,
    pub(crate) dead_answer: Cell<bool>,
    pub(crate) wait_lefts: RefCell<Vec<Duration>>,
    pub(crate) cancel_wait_at: Cell<Option<u32>>,
    /// A cancel that comes after the last look at the game.
    pub(crate) late_cancel: Cell<bool>,
    /// The game processes go away at this call of the wait.
    pub(crate) game_leaves_at: Cell<Option<u32>>,

    // The vault.
    pub(crate) key_calls: Cell<u32>,
    pub(crate) key_error: Cell<Option<KeySourceError>>,
    pub(crate) after_unlock: Hook,
    pub(crate) fail_vault_write: Cell<bool>,
    /// The process list fails after the quit call.
    pub(crate) list_fails_after_quit: Cell<bool>,

    // The time and the steps.
    pub(crate) slept: Cell<Duration>,
    pub(crate) steps: RefCell<Vec<SwitchStep>>,
    /// The calls of `expired`: the record and the PUUID.
    pub(crate) expired: RefCell<Vec<(AccountId, String)>>,
}

impl Sim {
    pub(crate) fn new(puuid: &str, selected_puuid: &str) -> Self {
        Self {
            config: RiotConfig::default(),
            log: RefCell::new(Vec::new()),
            files: RefCell::new(BTreeMap::new()),
            write_calls: Cell::new(0),
            remove_calls: Cell::new(0),
            fail_write_at: Cell::new(None),
            fail_writes_from: Cell::new(None),
            fail_remove_at: Cell::new(None),
            locked_writes: Cell::new(0),
            processes: RefCell::new(vec![
                process(10, "explorer.exe"),
                process(1234, "Riot Client.exe"),
                process(1300, "RiotClientServices.exe"),
            ]),
            lockfile: RefCell::new(Some(LOCKFILE.to_owned())),
            lockfile_delay: Cell::new(0),
            lockfile_reads_after_start: Cell::new(0),
            stale_lockfile: RefCell::new(None),
            state: Cell::new(SessionState {
                kind: SessionKind::Authenticated,
                persist_login: true,
            }),
            state_script: RefCell::new(VecDeque::new()),
            puuid: RefCell::new(puuid.to_owned()),
            quits: Cell::new(0),
            quit_stops_client: Cell::new(true),
            quit_error: Cell::new(None),
            on_quit: RefCell::new(None),
            signin: RefCell::new(VecDeque::from([(
                SessionKind::Authenticated,
                selected_puuid.to_owned(),
            )])),
            current: RefCell::new(None),
            started: Cell::new(false),
            started_with: RefCell::new(Vec::new()),
            start_error: Cell::new(None),
            check_error: Cell::new(None),
            phase: RefCell::new(Ok("None".to_owned())),
            phase_calls: Cell::new(0),
            stops: RefCell::new(Vec::new()),
            stop_works: Cell::new(true),
            asked: RefCell::new(Vec::new()),
            match_answer: Cell::new(true),
            not_kept_answer: Cell::new(true),
            dead_answer: Cell::new(true),
            wait_lefts: RefCell::new(Vec::new()),
            cancel_wait_at: Cell::new(None),
            late_cancel: Cell::new(false),
            expired: RefCell::new(Vec::new()),
            game_leaves_at: Cell::new(None),
            key_calls: Cell::new(0),
            key_error: Cell::new(None),
            after_unlock: RefCell::new(None),
            fail_vault_write: Cell::new(false),
            list_fails_after_quit: Cell::new(false),
            slept: Cell::new(Duration::ZERO),
            steps: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn deps(&self) -> SwitchDeps<'_> {
        SwitchDeps {
            config: &self.config,
            files: self,
            writer: self,
            lockfile: self,
            processes: self,
            stopper: self,
            api: self,
            lol: self,
            starter: self,
            clock: self,
            prompts: self,
            observer: self,
        }
    }

    pub(crate) fn event(&self, text: impl Into<String>) {
        self.log.borrow_mut().push(text.into());
    }

    pub(crate) fn events(&self) -> Vec<String> {
        self.log.borrow().clone()
    }

    pub(crate) fn has_event(&self, prefix: &str) -> bool {
        self.log.borrow().iter().any(|e| e.starts_with(prefix))
    }

    pub(crate) fn position(&self, prefix: &str) -> Option<usize> {
        self.log.borrow().iter().position(|e| e.starts_with(prefix))
    }

    /// Put a file in place. This is no event.
    pub(crate) fn put(&self, root: SaveRoot, relative: &str, bytes: &[u8]) {
        self.files
            .borrow_mut()
            .insert((root, relative.to_owned()), bytes.to_vec());
    }

    pub(crate) fn snapshot(&self) -> Files {
        self.files.borrow().clone()
    }

    pub(crate) fn file(&self, root: SaveRoot, relative: &str) -> Option<Vec<u8>> {
        self.files
            .borrow()
            .get(&(root, relative.to_owned()))
            .cloned()
    }

    pub(crate) fn add_process(&self, pid: u32, name: &str) {
        self.processes.borrow_mut().push(process(pid, name));
    }

    pub(crate) fn remove_processes(&self, names: &[&str]) {
        self.processes
            .borrow_mut()
            .retain(|p| !names.iter().any(|n| n.eq_ignore_ascii_case(&p.name)));
    }

    /// Riot Client and the LoL client do not run.
    pub(crate) fn stop_client(&self) {
        let names: Vec<String> = super::config::DEFAULT_CLIENT_PROCESSES
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        self.processes
            .borrow_mut()
            .retain(|p| !super::process::name_in_list(&p.name, &names));
        *self.lockfile.borrow_mut() = None;
    }

    /// The session file is gone.
    pub(crate) fn remove_main(&self) {
        self.files.borrow_mut().remove(&(
            SaveRoot::RiotClientData,
            "RiotGamesPrivateSettings.yaml".to_owned(),
        ));
    }

    pub(crate) fn sleeps_total(&self) -> Duration {
        self.slept.get()
    }

    /// True if the log has an event that changes a live file.
    pub(crate) fn changed_a_file(&self) -> bool {
        self.has_event("write:") || self.has_event("remove:")
    }
}

fn path(root: SaveRoot, relative: &str) -> String {
    format!("{}/{}", root.name(), relative)
}

impl SessionFileSource for Sim {
    fn list(&self, root: SaveRoot) -> Result<Vec<String>, FileError> {
        Ok(self
            .files
            .borrow()
            .keys()
            .filter(|(listed, _)| *listed == root)
            .map(|(_, relative)| relative.clone())
            .collect())
    }

    fn read(
        &self,
        root: SaveRoot,
        relative: &str,
        max_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, FileError> {
        match self.files.borrow().get(&(root, relative.to_owned())) {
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

impl SessionFileWriter for Sim {
    fn write(&self, root: SaveRoot, relative: &str, bytes: &[u8]) -> Result<(), FileError> {
        let call = self.write_calls.get() + 1;
        self.write_calls.set(call);
        let fails = self.fail_write_at.get() == Some(call)
            || self.fail_writes_from.get().is_some_and(|from| call >= from);
        if fails {
            return Err(FileError {
                kind: FileErrorKind::Other,
                os_code: Some(5),
            });
        }
        if self.locked_writes.get() > 0 {
            self.locked_writes.set(self.locked_writes.get() - 1);
            return Err(FileError {
                kind: FileErrorKind::Locked,
                os_code: Some(32),
            });
        }
        self.event(format!("write:{}", path(root, relative)));
        self.put(root, relative, bytes);
        Ok(())
    }

    fn remove(&self, root: SaveRoot, relative: &str) -> Result<(), FileError> {
        let call = self.remove_calls.get() + 1;
        self.remove_calls.set(call);
        if self.fail_remove_at.get() == Some(call) {
            return Err(FileError {
                kind: FileErrorKind::Other,
                os_code: Some(5),
            });
        }
        self.event(format!("remove:{}", path(root, relative)));
        self.files.borrow_mut().remove(&(root, relative.to_owned()));
        Ok(())
    }
}

impl LockfileSource for Sim {
    fn read(&self) -> Result<Option<Zeroizing<String>>, FileError> {
        if self.started.get() {
            let reads = self.lockfile_reads_after_start.get();
            self.lockfile_reads_after_start.set(reads + 1);
            if reads < self.lockfile_delay.get() {
                return Ok(self.stale_lockfile.borrow().clone().map(Zeroizing::new));
            }
        }
        Ok(self.lockfile.borrow().clone().map(Zeroizing::new))
    }
}

impl ProcessSource for Sim {
    fn list(&self) -> Result<Vec<ProcessInfo>, ProcessError> {
        if self.list_fails_after_quit.get() && self.quits.get() > 0 {
            return Err(ProcessError { os_code: Some(5) });
        }
        Ok(self.processes.borrow().clone())
    }
}

impl Clock for Sim {
    fn now_unix(&self) -> u64 {
        1_700_000_000
    }

    fn sleep(&self, duration: Duration) {
        self.slept.set(self.slept.get() + duration);
    }
}

pub(crate) struct SimApi<'a>(&'a Sim);

impl ApiConnector for Sim {
    fn connect<'a>(
        &'a self,
        _port: u16,
        _password: &LockfilePassword,
    ) -> Result<Box<dyn RiotClientApi + 'a>, ApiError> {
        Ok(Box::new(SimApi(self)))
    }
}

impl RiotClientApi for SimApi<'_> {
    fn session_state(&self) -> Result<SessionState, ApiError> {
        let sim = self.0;
        if sim.started.get() {
            let mut queue = sim.signin.borrow_mut();
            let next = if queue.len() > 1 {
                queue.pop_front()
            } else {
                queue.front().cloned()
            };
            let (kind, puuid) = next.unwrap_or((SessionKind::Other, String::new()));
            *sim.current.borrow_mut() = Some((kind, puuid));
            return Ok(SessionState {
                kind,
                persist_login: true,
            });
        }
        let mut script = sim.state_script.borrow_mut();
        if script.len() > 1 {
            return Ok(script.pop_front().unwrap_or_else(|| sim.state.get()));
        }
        Ok(script.front().copied().unwrap_or_else(|| sim.state.get()))
    }

    fn active_puuid(&self) -> Result<Puuid, ApiError> {
        let sim = self.0;
        let text = if sim.started.get() {
            sim.current
                .borrow()
                .as_ref()
                .map(|(_, puuid)| puuid.clone())
                .unwrap_or_default()
        } else {
            sim.puuid.borrow().clone()
        };
        Puuid::parse(&text).map_err(|_| api_error(ApiCall::ActivePuuid, ApiErrorKind::BadAnswer))
    }

    fn quit(&self) -> Result<(), ApiError> {
        let sim = self.0;
        sim.quits.set(sim.quits.get() + 1);
        sim.event("quit");
        if sim.quit_stops_client.get() {
            sim.stop_client();
        }
        if let Some(hook) = sim.on_quit.borrow().as_ref() {
            hook(sim);
        }
        match sim.quit_error.get() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

impl LolClientApi for Sim {
    fn gameflow_phase(&self) -> Result<String, PhaseError> {
        self.phase_calls.set(self.phase_calls.get() + 1);
        self.phase.borrow().clone()
    }
}

impl ProcessStopper for Sim {
    fn stop(&self, pid: u32, expected_name: &str) -> Result<StopResult, StopError> {
        self.stops
            .borrow_mut()
            .push((pid, expected_name.to_owned()));
        self.event(format!("stop:{pid}"));
        // The contract: read the name again directly before the stop.
        let current = self
            .processes
            .borrow()
            .iter()
            .find(|p| p.pid == pid)
            .map(|p| p.name.clone());
        match current {
            None => Ok(StopResult::Gone),
            Some(name) if !name.eq_ignore_ascii_case(expected_name) => Ok(StopResult::NameChanged),
            Some(_) => {
                if self.stop_works.get() {
                    self.processes.borrow_mut().retain(|p| p.pid != pid);
                }
                Ok(StopResult::Stopped)
            }
        }
    }
}

impl ClientStarter for Sim {
    fn check(&self) -> Result<(), StartError> {
        self.event("check-start");
        match self.check_error.get() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn start_home(&self) -> Result<(), StartError> {
        self.event("home");
        self.add_process(2000, "Riot Client.exe");
        Ok(())
    }

    fn start(&self, game: Game, args: &[String]) -> Result<(), StartError> {
        self.event("start");
        if let Some(error) = self.start_error.get() {
            return Err(error);
        }
        self.started_with.borrow_mut().push((game, args.to_vec()));
        self.started.set(true);
        self.add_process(2000, "Riot Client.exe");
        *self.lockfile.borrow_mut() = Some(NEW_LOCKFILE.to_owned());
        Ok(())
    }
}

impl SwitchPrompts for Sim {
    fn wait_for_game(&self, left: Duration) -> WaitControl {
        self.wait_lefts.borrow_mut().push(left);
        let call = u32::try_from(self.wait_lefts.borrow().len()).unwrap_or(u32::MAX);
        if self.cancel_wait_at.get() == Some(call) {
            return WaitControl::Cancel;
        }
        if self.game_leaves_at.get() == Some(call) {
            self.remove_processes(&["League of Legends.exe", "VALORANT-Win64-Shipping.exe"]);
        }
        WaitControl::Continue
    }

    fn ask(&self, question: Question) -> bool {
        self.asked.borrow_mut().push(question);
        match question {
            Question::MatchOpen => self.match_answer.get(),
            Question::SessionNotKept => self.not_kept_answer.get(),
            Question::SessionDead => self.dead_answer.get(),
        }
    }

    fn is_cancelled(&self) -> bool {
        self.late_cancel.get()
    }
}

impl SwitchObserver for Sim {
    fn step(&self, step: SwitchStep) {
        self.steps.borrow_mut().push(step);
    }

    fn expired(&self, id: AccountId, expected: Puuid) {
        self.event("expired");
        self.expired
            .borrow_mut()
            .push((id, expected.expose().to_owned()));
    }
}

/// The key source of the vault. One call is one gesture.
pub(crate) struct SimKeys(pub(crate) Rc<Sim>);

impl KeySource for SimKeys {
    fn derive_key(&self, _challenge: &[u8; CHALLENGE_LEN]) -> Result<VaultKey, KeySourceError> {
        let sim = &self.0;
        sim.key_calls.set(sim.key_calls.get() + 1);
        sim.event("unlock");
        if let Some(error) = sim.key_error.get() {
            return Err(error);
        }
        if let Some(hook) = sim.after_unlock.borrow().as_ref() {
            hook(sim);
        }
        Ok(VaultKey::new(&[0x11; 32]))
    }
}

/// The vault file in memory.
pub(crate) struct SimStore {
    pub(crate) sim: Rc<Sim>,
    pub(crate) bytes: RefCell<Option<Vec<u8>>>,
}

impl VaultStore for SimStore {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.bytes.borrow().clone())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), StoreError> {
        if self.sim.fail_vault_write.get() {
            return Err(StoreError { os_code: Some(5) });
        }
        self.sim.event("vault-write");
        *self.bytes.borrow_mut() = Some(bytes.to_vec());
        Ok(())
    }
}
