//! Tests of the save sequence. All data is synthetic. No test reads a real
//! file, starts a process or calls an API.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::api::{ApiCall, ApiError, ApiErrorKind, Puuid, SessionKind, SessionState};
use super::config::RiotConfig;
use super::fakes::{
    ApiScript, FakeClock, FakeConnector, FakeFiles, FakeKeys, FakeLockfile, FakeProcesses,
    MemStore, RecordingObserver,
};
use super::files::{FileError, FileErrorKind, FilesError, SaveRoot};
use super::lockfile::LockfileError;
use super::process::ProcessInfo;
use super::save::{
    SaveDeps, SaveError, SaveKind, SaveObserver, SaveOutcome, SaveStep, save_active,
};
use crate::vault::{KeySourceError, Session, SessionFile, StoreError, Vault, VaultStore};

const PUUID: &str = "00000000-0000-4000-8000-000000000000";
const OTHER_PUUID: &str = "00000000-0000-4000-8000-000000000001";
const PASSWORD: &str = "synthetic-password";
const LOCKFILE: &str = "Riot Client:1234:50000:synthetic-password:https";
const MAIN_FILE: &str = "rso-authenticator:\n  tdid:\n    value: \"synthetic-device\"\npsl:\n  authorization:\n    riot-client:\n      refresh_token: \"synthetic-not-a-token\"\n";
const NAME: &str = "Main#EUW";

type TestVault = Vault<FakeKeys, MemStore>;

/// A PC with a signed-in Riot Client, and the fakes for it.
struct World {
    config: RiotConfig,
    files: FakeFiles,
    lockfile: FakeLockfile,
    processes: FakeProcesses,
    script: Rc<ApiScript>,
    connector: FakeConnector,
    clock: FakeClock,
    observer: RecordingObserver,
}

impl World {
    fn new() -> Self {
        let processes = FakeProcesses::default();
        processes.0.borrow_mut().extend([
            process(10, "explorer.exe"),
            process(1234, "Riot Client.exe"),
            process(1300, "RiotClientServices.exe"),
        ]);
        let script = ApiScript::new(processes.clone(), PUUID);
        let files = FakeFiles::default();
        files.put(
            SaveRoot::RiotClientData,
            "RiotGamesPrivateSettings.yaml",
            MAIN_FILE.as_bytes(),
        );
        files.put(
            SaveRoot::RiotClientData,
            "Sessions/extra.dat",
            b"synthetic-extra",
        );
        files.put(
            SaveRoot::LolData,
            "RiotGamesPrivateSettings.yaml",
            b"riot-login.persist: true\n",
        );
        let lockfile = FakeLockfile::default();
        *lockfile.0.borrow_mut() = Some(LOCKFILE.to_owned());
        Self {
            config: RiotConfig::default(),
            files,
            lockfile,
            processes,
            connector: FakeConnector(Rc::clone(&script)),
            script,
            clock: FakeClock::default(),
            observer: RecordingObserver::default(),
        }
    }

    fn deps(&self) -> SaveDeps<'_> {
        SaveDeps {
            config: &self.config,
            files: &self.files,
            lockfile: &self.lockfile,
            processes: &self.processes,
            api: &self.connector,
            clock: &self.clock,
            observer: &self.observer,
        }
    }

    fn save(&self, vault: &TestVault, name: &str) -> Result<SaveOutcome, SaveError> {
        save_active(&self.deps(), vault, name)
    }

    fn put_main_file(&self, content: &str) {
        self.files.put(
            SaveRoot::RiotClientData,
            "RiotGamesPrivateSettings.yaml",
            content.as_bytes(),
        );
    }

    fn add_process(&self, pid: u32, name: &str) {
        self.processes.0.borrow_mut().push(process(pid, name));
    }

    fn quits(&self) -> u32 {
        self.script.quits.get()
    }
}

fn process(pid: u32, name: &str) -> ProcessInfo {
    ProcessInfo {
        pid,
        name: name.to_owned(),
    }
}

fn no_vault() -> TestVault {
    Vault::new(FakeKeys::new(), MemStore::default())
}

/// A vault that holds one account.
fn vault_with(puuid: &str, name: &str) -> TestVault {
    let vault = no_vault();
    vault.create().expect("create");
    let mut open = vault.unlock().expect("unlock");
    let session = Session {
        puuid: puuid.to_owned(),
        files: Vec::new(),
        saved_at: 1,
    };
    open.add(name, session).expect("add");
    vault.save(open).expect("save");
    vault.keys().calls.set(0);
    vault
}

/// A vault that holds one account with a main session file.
fn vault_with_main(puuid: &str, name: &str, main: &str) -> TestVault {
    let vault = no_vault();
    vault.create().expect("create");
    let mut open = vault.unlock().expect("unlock");
    let path = super::files::record_path(SaveRoot::RiotClientData, "RiotGamesPrivateSettings.yaml");
    let session = Session {
        puuid: puuid.to_owned(),
        files: vec![SessionFile {
            path,
            bytes: main.as_bytes().to_vec().into(),
        }],
        saved_at: 1,
    };
    open.add(name, session).expect("add");
    vault.save(open).expect("save");
    vault.keys().calls.set(0);
    vault
}

fn vault_bytes(vault: &TestVault) -> Option<Vec<u8>> {
    vault.store().0.borrow().clone()
}

fn key_calls(vault: &TestVault) -> u32 {
    vault.keys().calls.get()
}

#[test]
fn a_first_save_makes_the_vault_and_reads_back() {
    let world = World::new();
    let vault = no_vault();
    let outcome = world.save(&vault, NAME).expect("save");
    assert_eq!(
        outcome,
        SaveOutcome {
            name: NAME.to_owned(),
            kind: SaveKind::Added
        }
    );
    assert_eq!(key_calls(&vault), 2, "create and unlock");
    assert_eq!(world.quits(), 1);

    let open = vault.unlock().expect("unlock again");
    assert_eq!(key_calls(&vault), 3);
    let rows = open.index();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, NAME);
    let session = open.session(&rows[0].id).expect("record");
    assert_eq!(session.puuid, PUUID);
    assert_eq!(session.saved_at, 1_700_000_000);
    let read: Vec<(&str, &[u8])> = session
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.bytes.as_slice()))
        .collect();
    assert_eq!(
        read,
        [
            (
                "lol-data/RiotGamesPrivateSettings.yaml",
                &b"riot-login.persist: true\n"[..]
            ),
            (
                "riot-client-data/RiotGamesPrivateSettings.yaml",
                MAIN_FILE.as_bytes()
            ),
            (
                "riot-client-data/Sessions/extra.dat",
                &b"synthetic-extra"[..]
            ),
        ]
    );
}

#[test]
fn a_later_save_uses_one_key_call() {
    let world = World::new();
    let vault = vault_with(OTHER_PUUID, "Other#EUW");
    let outcome = world.save(&vault, NAME).expect("save");
    assert_eq!(outcome.kind, SaveKind::Added);
    assert_eq!(key_calls(&vault), 1);
    assert_eq!(vault.read_index().expect("index").len(), 2);
}

#[test]
fn the_steps_are_shown_in_order() {
    let world = World::new();
    world.save(&no_vault(), NAME).expect("save");
    assert_eq!(
        *world.observer.0.borrow(),
        [
            SaveStep::UnlockPrompt { prompt: 1, of: 2 },
            SaveStep::UnlockPrompt { prompt: 2, of: 2 },
            SaveStep::ClosingClient,
            SaveStep::WaitingForExit,
            SaveStep::ReadingFiles,
            SaveStep::Writing,
        ]
    );

    let world = World::new();
    world
        .save(&vault_with(OTHER_PUUID, "Other#EUW"), NAME)
        .expect("save");
    assert!(
        world
            .observer
            .0
            .borrow()
            .contains(&SaveStep::UnlockPrompt { prompt: 1, of: 1 })
    );
}

#[test]
fn a_second_save_of_the_same_account_replaces_the_record() {
    let world = World::new();
    let vault = no_vault();
    world.save(&vault, NAME).expect("first save");
    world.files.put(
        SaveRoot::RiotClientData,
        "Sessions/extra.dat",
        b"synthetic-changed",
    );
    world.add_process(1234, "Riot Client.exe");
    let outcome = world.save(&vault, "Another name").expect("second save");
    assert_eq!(
        outcome,
        SaveOutcome {
            name: NAME.to_owned(),
            kind: SaveKind::Replaced
        }
    );
    let open = vault.unlock().expect("unlock");
    let rows = open.index();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, NAME);
    let session = open.session(&rows[0].id).expect("record");
    assert!(
        session
            .files
            .iter()
            .any(|file| file.bytes.as_slice() == b"synthetic-changed")
    );
}

#[test]
fn a_record_whose_puuid_differs_only_by_case_is_found_and_replaced() {
    let world = World::new();
    *world.script.puuid.borrow_mut() = "ABCDEF00-0000-4000-8000-000000000000".to_owned();
    let vault = vault_with("abcdef00-0000-4000-8000-000000000000", NAME);
    let outcome = world.save(&vault, "Another name").expect("save");
    assert_eq!(
        outcome,
        SaveOutcome {
            name: NAME.to_owned(),
            kind: SaveKind::Replaced
        }
    );
    let rows = vault.unlock().expect("unlock").index().to_vec();
    assert_eq!(rows.len(), 1, "no second record");
    assert_eq!(rows[0].name, NAME);
}

#[test]
fn a_new_account_with_a_used_name_gives_name_in_use() {
    let world = World::new();
    let vault = vault_with(OTHER_PUUID, NAME);
    let before = vault_bytes(&vault);
    assert_eq!(world.save(&vault, NAME), Err(SaveError::NameInUse));
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn no_session_after_the_close_keeps_the_old_vault() {
    for content in [
        "rso-authenticator:\n  tdid:\n    value: \"synthetic-device\"\n",
        "",
        "refresh_token: \"\"\n",
    ] {
        let world = World::new();
        world.files.put(
            SaveRoot::RiotClientData,
            "RiotGamesPrivateSettings.yaml",
            content.as_bytes(),
        );
        let vault = vault_with(OTHER_PUUID, "Other#EUW");
        let before = vault_bytes(&vault);
        assert_eq!(world.save(&vault, NAME), Err(SaveError::NoSessionInFile));
        assert_eq!(vault_bytes(&vault), before);
        assert_eq!(key_calls(&vault), 1);
    }
}

#[test]
fn a_missing_session_file_gives_no_session() {
    let world = World::new();
    let world_files = FakeFiles::default();
    let world = World {
        files: world_files,
        ..world
    };
    assert_eq!(
        world.save(&no_vault(), NAME),
        Err(SaveError::NoSessionInFile)
    );
}

/// Make the check that a refusal sent no quit and changed nothing.
fn assert_refused_before_close(world: &World, vault: &TestVault, expected: SaveError) {
    let before = vault_bytes(vault);
    assert_eq!(world.save(vault, NAME), Err(expected));
    assert_eq!(world.quits(), 0, "no quit");
    assert_eq!(key_calls(vault), 0, "no gesture");
    assert_eq!(vault_bytes(vault), before);
    assert!(world.observer.0.borrow().is_empty(), "no step");
}

#[test]
fn a_client_that_is_not_signed_in_gets_no_quit() {
    for kind in [
        SessionKind::NeedsCredentials,
        SessionKind::NeedsMultifactor,
        SessionKind::Other,
    ] {
        let world = World::new();
        world.script.state.set(SessionState {
            kind,
            persist_login: true,
        });
        assert_refused_before_close(
            &world,
            &vault_with(OTHER_PUUID, "Other#EUW"),
            SaveError::NotSignedIn,
        );
    }
}

/// A session file with an `id_token` that names an account.
fn main_file_of(puuid: &str) -> String {
    let claims = URL_SAFE_NO_PAD.encode(format!(r#"{{"aud":"synthetic","sub":"{puuid}"}}"#));
    format!("{MAIN_FILE}      id_token: \"synthetic.{claims}.synthetic\"\n")
}

/// A PC where Riot Client tells that it does not keep the sign-in.
fn world_not_kept(main_file: &str) -> World {
    let world = World::new();
    world.script.state.set(SessionState {
        kind: SessionKind::Authenticated,
        persist_login: false,
    });
    world.put_main_file(main_file);
    world
}

#[test]
fn a_sign_in_that_is_not_kept_gets_no_quit() {
    for content in [
        "",
        "rso-authenticator:\n  tdid:\n    value: \"synthetic-device\"\n",
        "refresh_token: \"\"\n",
    ] {
        let world = world_not_kept(content);
        assert_refused_before_close(&world, &no_vault(), SaveError::StaySignedInOff);
    }
}

#[test]
fn a_session_of_the_active_account_in_the_file_is_saved() {
    // Riot Client tells `persistLogin: false`, but the file holds the session.
    let world = world_not_kept(&main_file_of(PUUID));
    let vault = no_vault();
    let outcome = world.save(&vault, NAME).expect("save");
    assert_eq!(outcome.kind, SaveKind::Added);
    assert_eq!(world.quits(), 1);
    assert_eq!(vault.read_index().expect("index").len(), 1);
}

#[test]
fn an_old_session_of_another_account_gets_no_quit() {
    let world = world_not_kept(&main_file_of(OTHER_PUUID));
    assert_refused_before_close(&world, &no_vault(), SaveError::SessionOfOtherAccount);
}

#[test]
fn a_session_with_no_account_gets_no_quit_when_it_is_not_kept() {
    let world = world_not_kept(MAIN_FILE);
    assert_refused_before_close(&world, &no_vault(), SaveError::SessionOwnerUnknown);
}

#[test]
fn a_session_of_another_account_after_the_close_is_not_saved() {
    // Also when Riot Client tells that it keeps the sign-in.
    let world = World::new();
    world.put_main_file(&main_file_of(OTHER_PUUID));
    let vault = vault_with(OTHER_PUUID, "Other#EUW");
    let before = vault_bytes(&vault);
    assert_eq!(
        world.save(&vault, NAME),
        Err(SaveError::SessionOfOtherAccount)
    );
    assert_eq!(world.quits(), 1);
    assert_eq!(key_calls(&vault), 1);
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn an_open_game_gets_no_quit() {
    for name in ["VALORANT-Win64-Shipping.exe", "league of legends.exe"] {
        let world = World::new();
        world.add_process(77, name);
        assert_refused_before_close(&world, &no_vault(), SaveError::GameOpen);
    }
}

#[test]
fn an_open_lol_client_gets_no_quit() {
    for name in [
        "LeagueClient.exe",
        "LeagueClientUx.exe",
        "LeagueClientUxRender.exe",
    ] {
        let world = World::new();
        world.add_process(78, name);
        assert_refused_before_close(&world, &no_vault(), SaveError::LolClientOpen);
    }
}

#[test]
fn a_client_that_does_not_run_gets_no_quit() {
    // No lockfile.
    let world = World::new();
    *world.lockfile.0.borrow_mut() = None;
    assert_refused_before_close(&world, &no_vault(), SaveError::ClientNotRunning);
    // A stale lockfile: the process is gone.
    let world = World::new();
    world.processes.0.borrow_mut().clear();
    assert_refused_before_close(&world, &no_vault(), SaveError::ClientNotRunning);
    // The pid runs, but the process is not a client.
    let world = World::new();
    *world.processes.0.borrow_mut() = vec![process(1234, "notepad.exe")];
    assert_refused_before_close(&world, &no_vault(), SaveError::ClientNotRunning);
}

#[test]
fn a_damaged_lockfile_gets_no_quit() {
    for (text, error) in [
        (
            "Riot Client:1234:50000:synthetic-password",
            LockfileError::FieldCount,
        ),
        (
            "Riot Client:1234:port:synthetic-password:https",
            LockfileError::BadPort,
        ),
        (
            "Riot Client:1234:50000:synthetic-password:http",
            LockfileError::WrongProtocol,
        ),
        ("", LockfileError::Empty),
    ] {
        let world = World::new();
        *world.lockfile.0.borrow_mut() = Some(text.to_owned());
        assert_refused_before_close(&world, &no_vault(), SaveError::LockfileDamaged(error));
    }
}

#[test]
fn a_damaged_vault_file_stops_the_save_before_the_close() {
    let world = World::new();
    let vault = no_vault();
    *vault.store().0.borrow_mut() = Some(b"not a vault".to_vec());
    let error = world.save(&vault, NAME).unwrap_err();
    assert!(matches!(error, SaveError::Vault(_)), "{error:?}");
    assert_eq!(world.quits(), 0);
    assert_eq!(world.script.connects.get(), 0);
    assert_eq!(key_calls(&vault), 0);
    assert_eq!(vault_bytes(&vault), Some(b"not a vault".to_vec()));
    assert_eq!(world.processes.0.borrow().len(), 3, "the client still runs");
}

#[test]
fn an_invalid_name_stops_the_save_first() {
    let long = "a".repeat(65);
    for name in ["", "   ", "a\u{7}b", "line\nbreak", long.as_str()] {
        let world = World::new();
        let vault = no_vault();
        assert_eq!(
            world.save(&vault, name),
            Err(SaveError::InvalidName),
            "{name:?}"
        );
        assert_eq!(world.quits(), 0);
        assert_eq!(key_calls(&vault), 0);
        assert!(world.observer.0.borrow().is_empty());
    }
    let world = World::new();
    assert!(world.save(&no_vault(), &"a".repeat(64)).is_ok());
}

#[test]
fn a_client_that_stays_gives_the_error_without_real_waiting() {
    let world = World::new();
    world.script.quit_stops_client.set(false);
    let vault = vault_with(OTHER_PUUID, "Other#EUW");
    let before = vault_bytes(&vault);
    let started = std::time::Instant::now();
    assert_eq!(world.save(&vault, NAME), Err(SaveError::ClientStillRuns));
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(world.clock.slept(), world.config.exit_wait);
    assert_eq!(world.quits(), 1, "one quit and no forced stop");
    assert_eq!(key_calls(&vault), 1);
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn a_cancelled_gesture_gives_the_cancel_error() {
    let world = World::new();
    let vault = vault_with(OTHER_PUUID, "Other#EUW");
    let before = vault_bytes(&vault);
    vault.keys().error.set(Some(KeySourceError::Cancelled));
    assert_eq!(world.save(&vault, NAME), Err(SaveError::Cancelled));
    assert_eq!(vault_bytes(&vault), before);

    assert_eq!(world.quits(), 0);
    // A first save that is cancelled makes no vault file.
    let world = World::new();
    let vault = no_vault();
    vault.keys().error.set(Some(KeySourceError::Cancelled));
    assert_eq!(world.save(&vault, NAME), Err(SaveError::Cancelled));
    assert_eq!(vault_bytes(&vault), None);
    assert_eq!(world.quits(), 0);
}

#[test]
fn the_limits_stop_the_write() {
    let mut world = World::new();
    world.config.max_files = 1;
    let vault = vault_with(OTHER_PUUID, "Other#EUW");
    let before = vault_bytes(&vault);
    assert_eq!(
        world.save(&vault, NAME),
        Err(SaveError::Files(FilesError::TooManyFiles))
    );
    assert_eq!(key_calls(&vault), 1);
    assert_eq!(vault_bytes(&vault), before);

    let mut world = World::new();
    // The main file is 126 bytes or more. The two other files are small.
    world.config.max_total_bytes = MAIN_FILE.len() + 5;
    let vault = no_vault();
    assert_eq!(
        world.save(&vault, NAME),
        Err(SaveError::Files(FilesError::TooLarge))
    );
    assert_eq!(key_calls(&vault), 2);
    assert_eq!(vault_bytes(&vault), None);
}

#[test]
fn a_file_that_stays_locked_stops_the_write() {
    let world = World::new();
    world
        .files
        .lock(SaveRoot::RiotClientData, "Sessions/extra.dat", u32::MAX);
    let vault = no_vault();
    let error = world.save(&vault, NAME).unwrap_err();
    assert!(matches!(
        error,
        SaveError::Files(FilesError::Source(FileError {
            kind: FileErrorKind::Locked,
            ..
        }))
    ));
    assert_eq!(key_calls(&vault), 2);
}

#[test]
fn the_lockfile_is_not_in_a_record() {
    let world = World::new();
    world
        .files
        .put(SaveRoot::RiotClientData, "lockfile", LOCKFILE.as_bytes());
    let vault = no_vault();
    world.save(&vault, NAME).expect("save");
    let open = vault.unlock().expect("unlock");
    let rows = open.index();
    let session = open.session(&rows[0].id).expect("record");
    assert_eq!(session.files.len(), 3);
    for file in &session.files {
        assert!(!file.path.contains("lockfile"));
        assert!(!String::from_utf8_lossy(&file.bytes).contains(PASSWORD));
    }
}

#[test]
fn an_api_failure_before_the_close_gets_no_quit() {
    // A PUUID with a wrong form is an API error of the kind BadAnswer.
    let world = World::new();
    *world.script.puuid.borrow_mut() = "bad value".to_owned();
    let error = world.save(&no_vault(), NAME).unwrap_err();
    assert_eq!(
        error,
        SaveError::Api(ApiError {
            call: ApiCall::ActivePuuid,
            kind: ApiErrorKind::BadAnswer,
            status: None,
            os_code: None,
        })
    );
    assert_eq!(world.quits(), 0);
}

#[test]
fn the_secret_types_show_no_value() {
    let puuid = Puuid::parse(PUUID).expect("puuid");
    let lockfile = super::lockfile::parse_lockfile(LOCKFILE).expect("lockfile");
    let texts = [
        format!("{puuid:?}"),
        format!("{lockfile:?}"),
        format!("{:?}", lockfile.password),
    ];
    for text in texts {
        for secret in [PASSWORD, PUUID] {
            assert!(!text.contains(secret), "{text}");
        }
    }
    // The control: the values are in the types.
    assert_eq!(puuid.expose(), PUUID);
    assert_eq!(lockfile.password.expose(), PASSWORD);
}

fn api_error(call: ApiCall, kind: ApiErrorKind) -> ApiError {
    ApiError {
        call,
        kind,
        status: None,
        os_code: None,
    }
}

#[test]
fn a_quit_without_an_answer_continues_when_the_client_is_gone() {
    for kind in [ApiErrorKind::Closed, ApiErrorKind::Timeout] {
        let world = World::new();
        world
            .script
            .quit_error
            .set(Some(api_error(ApiCall::Quit, kind)));
        // A clean close removes the lockfile.
        *world.lockfile.1.borrow_mut() = Some(Rc::clone(&world.script));
        let vault = no_vault();
        let outcome = world.save(&vault, NAME).expect("save");
        assert_eq!(outcome.kind, SaveKind::Added, "{kind:?}");
        let index = vault.read_index().expect("index");
        assert_eq!(index.len(), 1);
        assert_eq!(index[0].name, NAME);
        assert_eq!(world.quits(), 1);
    }
}

#[test]
fn a_quit_without_an_answer_and_a_client_that_stays_is_not_confirmed() {
    for kind in [ApiErrorKind::Closed, ApiErrorKind::Timeout] {
        let world = World::new();
        world
            .script
            .quit_error
            .set(Some(api_error(ApiCall::Quit, kind)));
        world.script.quit_stops_client.set(false);
        *world.lockfile.1.borrow_mut() = Some(Rc::clone(&world.script));
        let vault = vault_with(OTHER_PUUID, "Other#EUW");
        let before = vault_bytes(&vault);
        assert_eq!(world.save(&vault, NAME), Err(SaveError::QuitNotConfirmed));
        assert_eq!(world.clock.slept(), world.config.exit_wait, "the wait ran");
        assert_eq!(world.quits(), 1, "one quit and no forced stop");
        assert_eq!(key_calls(&vault), 1);
        assert_eq!(vault_bytes(&vault), before);
    }
}

#[test]
fn a_quit_without_an_answer_and_a_lockfile_that_stays_is_not_confirmed() {
    for kind in [ApiErrorKind::Closed, ApiErrorKind::Timeout] {
        let world = World::new();
        world
            .script
            .quit_error
            .set(Some(api_error(ApiCall::Quit, kind)));
        // The processes stop, but the lockfile stays: a crash looks like this.
        let vault = vault_with(OTHER_PUUID, "Other#EUW");
        let before = vault_bytes(&vault);
        assert_eq!(world.save(&vault, NAME), Err(SaveError::QuitNotConfirmed));
        assert_eq!(key_calls(&vault), 1);
        assert_eq!(vault_bytes(&vault), before);
        assert_eq!(world.files.reads(), 0, "no file read");
    }
}

#[test]
fn a_quit_with_another_error_stops_at_once_without_a_wait() {
    let kinds = [
        (ApiErrorKind::Unreachable, None),
        (ApiErrorKind::Status, Some(500)),
        (ApiErrorKind::BadAnswer, None),
        (ApiErrorKind::Other, None),
    ];
    for (kind, status) in kinds {
        let world = World::new();
        let error = ApiError {
            status,
            ..api_error(ApiCall::Quit, kind)
        };
        world.script.quit_error.set(Some(error));
        let vault = vault_with(OTHER_PUUID, "Other#EUW");
        let before = vault_bytes(&vault);
        assert_eq!(world.save(&vault, NAME), Err(SaveError::Api(error)));
        assert_eq!(world.clock.sleeps(), 0, "no wait: {kind:?}");
        // Check the processes twice on each side of the gesture.
        assert_eq!(world.processes.calls(), 4, "no wait: {kind:?}");
        assert_eq!(key_calls(&vault), 1);
        assert_eq!(vault_bytes(&vault), before);
    }
}

#[test]
fn a_transport_failure_of_the_session_call_gets_no_quit() {
    let world = World::new();
    let error = api_error(ApiCall::SessionState, ApiErrorKind::Unreachable);
    world.script.session_error.set(Some(error));
    assert_refused_before_close(
        &world,
        &vault_with(OTHER_PUUID, "Other#EUW"),
        SaveError::Api(error),
    );
}

#[test]
fn a_game_that_starts_before_the_quit_gets_no_quit() {
    let world = World::new();
    // Call 1 is the first check. Call 2 is the second check before the quit.
    world
        .processes
        .start_at_call(2, process(77, "VALORANT-Win64-Shipping.exe"));
    assert_refused_before_close(
        &world,
        &vault_with(OTHER_PUUID, "Other#EUW"),
        SaveError::GameOpen,
    );
}

#[test]
fn a_lol_client_that_starts_before_the_quit_gets_no_quit() {
    let world = World::new();
    world
        .processes
        .start_at_call(2, process(78, "LeagueClientUx.exe"));
    assert_refused_before_close(&world, &no_vault(), SaveError::LolClientOpen);
}

/// A vault file that the test and the vault share.
struct SharedStore(Rc<RefCell<Option<Vec<u8>>>>);

impl VaultStore for SharedStore {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), StoreError> {
        *self.0.borrow_mut() = Some(bytes.to_vec());
        Ok(())
    }
}

/// An observer that writes a vault file when the save reads the files.
struct VaultAppears {
    store: Rc<RefCell<Option<Vec<u8>>>>,
    bytes: Vec<u8>,
}

impl SaveObserver for VaultAppears {
    fn step(&self, step: SaveStep) {
        if step == SaveStep::ReadingFiles {
            *self.store.borrow_mut() = Some(self.bytes.clone());
        }
    }
}

#[test]
fn a_vault_that_appears_during_the_save_is_not_replaced() {
    let other = vault_with(OTHER_PUUID, "Other#EUW");
    let appeared = vault_bytes(&other).expect("bytes");
    let shared = Rc::new(RefCell::new(None));
    let vault = Vault::new(FakeKeys::new(), SharedStore(Rc::clone(&shared)));
    let observer = VaultAppears {
        store: Rc::clone(&shared),
        bytes: appeared.clone(),
    };
    let world = World::new();
    let deps = SaveDeps {
        observer: &observer,
        ..world.deps()
    };
    assert_eq!(
        save_active(&deps, &vault, NAME),
        Err(SaveError::VaultChanged)
    );
    assert_eq!(shared.borrow().as_deref(), Some(appeared.as_slice()));
    assert_eq!(vault.keys().calls.get(), 2);
}

#[test]
fn the_text_of_an_api_error_has_the_kind_and_the_codes() {
    let with_status = SaveError::Api(ApiError {
        status: Some(404),
        ..api_error(ApiCall::SessionState, ApiErrorKind::Status)
    });
    assert_eq!(
        with_status.to_string(),
        "The app cannot read the sign-in state of Riot Client. Reason: bad HTTP status (status 404)."
    );
    let with_code = SaveError::Api(ApiError {
        os_code: Some(10061),
        ..api_error(ApiCall::Connect, ApiErrorKind::Unreachable)
    });
    assert_eq!(
        with_code.to_string(),
        "The app cannot connect to Riot Client. Reason: no connection (system code 10061)."
    );
    let with_none = SaveError::Api(api_error(ApiCall::Quit, ApiErrorKind::Closed));
    assert_eq!(
        with_none.to_string(),
        "The app cannot ask Riot Client to close. Reason: the connection closed."
    );
    let with_both = SaveError::Api(ApiError {
        status: Some(500),
        os_code: Some(5),
        ..api_error(ApiCall::ActivePuuid, ApiErrorKind::Other)
    });
    assert!(
        with_both
            .to_string()
            .ends_with("Reason: other failure (status 500, system code 5).")
    );
}

#[test]
fn the_messages_are_short_sentences() {
    let all = [
        SaveError::InvalidName,
        SaveError::Cancelled,
        SaveError::GameOpen,
        SaveError::LolClientOpen,
        SaveError::ClientNotRunning,
        SaveError::NotSignedIn,
        SaveError::StaySignedInOff,
        SaveError::ClientStillRuns,
        SaveError::NoSessionInFile,
        SaveError::NameInUse,
        SaveError::QuitNotConfirmed,
        SaveError::VaultChanged,
        SaveError::Api(ApiError {
            status: Some(404),
            os_code: Some(10061),
            ..api_error(ApiCall::SessionState, ApiErrorKind::Status)
        }),
    ];
    for error in all {
        let text = error.to_string();
        for sentence in text.split_inclusive('.') {
            assert!(sentence.split_whitespace().count() <= 20, "{text}");
        }
    }
    assert_eq!(
        SaveError::GameOpen.to_string(),
        "A game is open. Close the game. Then save the account again."
    );
}

struct DuringGesture<F: Fn(u8)>(F);
impl<F: Fn(u8)> SaveObserver for DuringGesture<F> {
    fn step(&self, step: SaveStep) {
        if let SaveStep::UnlockPrompt { prompt, .. } = step {
            (self.0)(prompt);
        }
    }
}

#[test]
fn the_second_gesture_can_cancel_without_an_empty_file_or_a_close() {
    let world = World::new();
    let vault = no_vault();
    let observer = DuringGesture(|prompt| {
        if prompt == 2 {
            vault.keys().error.set(Some(KeySourceError::Cancelled));
        }
    });
    let deps = SaveDeps {
        observer: &observer,
        ..world.deps()
    };
    assert_eq!(save_active(&deps, &vault, NAME), Err(SaveError::Cancelled));
    assert_eq!(world.quits(), 0);
    assert_eq!(key_calls(&vault), 2);
    assert!(vault_bytes(&vault).is_none());
}

#[test]
fn an_account_change_during_the_gesture_cancels_the_close() {
    let world = World::new();
    let vault = vault_with(PUUID, NAME);
    let before = vault_bytes(&vault);
    let observer = DuringGesture(|_| *world.script.puuid.borrow_mut() = OTHER_PUUID.to_owned());
    let deps = SaveDeps {
        observer: &observer,
        ..world.deps()
    };
    assert_eq!(
        save_active(&deps, &vault, NAME),
        Err(SaveError::SessionOfOtherAccount)
    );
    assert_eq!(world.quits(), 0);
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn play_that_starts_during_the_gesture_cancels_the_close() {
    for (process, why) in [
        ("LeagueClientUx.exe", SaveError::LolClientOpen),
        ("VALORANT-Win64-Shipping.exe", SaveError::GameOpen),
    ] {
        let world = World::new();
        let vault = vault_with(PUUID, NAME);
        let before = vault_bytes(&vault);
        let observer = DuringGesture(|_| world.add_process(99, process));
        let deps = SaveDeps {
            observer: &observer,
            ..world.deps()
        };
        assert_eq!(save_active(&deps, &vault, NAME), Err(why));
        assert_eq!(world.quits(), 0);
        assert_eq!(vault_bytes(&vault), before);
    }
}

/// An observer that cancels at the `n`th call of `cancelled`.
struct CancelAt {
    calls: std::cell::Cell<u32>,
    at: u32,
}
impl SaveObserver for CancelAt {
    fn step(&self, _step: SaveStep) {}
    fn cancelled(&self) -> bool {
        self.calls.set(self.calls.get() + 1);
        self.calls.get() >= self.at
    }
}

#[test]
fn a_cancel_before_the_gesture_asks_for_no_unlock() {
    let world = World::new();
    let vault = vault_with(PUUID, NAME);
    let before = vault_bytes(&vault);
    let observer = CancelAt {
        calls: Default::default(),
        at: 1,
    };
    let deps = SaveDeps {
        observer: &observer,
        ..world.deps()
    };
    assert_eq!(save_active(&deps, &vault, NAME), Err(SaveError::Cancelled));
    assert_eq!(key_calls(&vault), 0);
    assert_eq!(world.quits(), 0);
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn a_cancel_after_the_gesture_closes_nothing() {
    let world = World::new();
    let vault = vault_with(PUUID, NAME);
    let before = vault_bytes(&vault);
    let observer = CancelAt {
        calls: Default::default(),
        at: 2,
    };
    let deps = SaveDeps {
        observer: &observer,
        ..world.deps()
    };
    assert_eq!(save_active(&deps, &vault, NAME), Err(SaveError::Cancelled));
    assert_eq!(key_calls(&vault), 1);
    assert_eq!(world.quits(), 0);
    assert_eq!(vault_bytes(&vault), before);
}

mod restart {
    use super::*;
    use crate::riot::launch::{ClientStarter, Game, SignInDeps, SignInResult, StartError};
    use crate::riot::save::{Recovery, Reopen, reopen_client, save_and_reopen};
    use std::cell::Cell;

    struct Starter<'a> {
        world: &'a World,
        starts: Cell<u32>,
        game: Cell<Option<Game>>,
        fail: bool,
    }
    impl<'a> Starter<'a> {
        fn new(world: &'a World) -> Self {
            Self {
                world,
                starts: Cell::new(0),
                game: Cell::new(None),
                fail: false,
            }
        }
    }
    impl ClientStarter for Starter<'_> {
        fn check(&self) -> Result<(), StartError> {
            Ok(())
        }
        fn start_home(&self) -> Result<(), StartError> {
            self.starts.set(self.starts.get() + 1);
            if self.fail {
                return Err(StartError { os_code: None });
            }
            self.world.add_process(1234, "Riot Client.exe");
            Ok(())
        }
        fn start(&self, game: Game, args: &[String]) -> Result<(), StartError> {
            assert_eq!(args, self.world.config.launch_args(game));
            self.game.set(Some(game));
            self.start_home()
        }
    }

    #[test]
    fn add_reopens_home_and_recovery_opens_only_the_selected_game() {
        for game in [None, Some(Game::Lol), Some(Game::Valorant)] {
            let world = World::new();
            world.put_main_file(&main_file_of(PUUID));
            let vault = vault_with(PUUID, NAME);
            let starter = Starter::new(&world);
            let expected = Puuid::parse(PUUID).unwrap();
            let recovery = game.map(|game| Recovery {
                game,
                expected: &expected,
                id: vault.read_index().unwrap()[0].id,
            });
            let report = save_and_reopen(&world.deps(), &vault, NAME, &starter, recovery);
            assert_eq!(report.save.unwrap().kind, SaveKind::Replaced);
            assert_eq!(report.reopen, Reopen::Started(SignInResult::SignedIn));
            assert_eq!(starter.game.get(), game);
            assert_eq!(starter.starts.get(), 1);
        }
    }

    #[test]
    fn recovery_needs_the_expected_account_and_the_original_record() {
        for wrong_account in [false, true] {
            let world = World::new();
            let vault = vault_with(PUUID, NAME);
            let before = vault_bytes(&vault);
            let starter = Starter::new(&world);
            let expected = Puuid::parse(if wrong_account { OTHER_PUUID } else { PUUID }).unwrap();
            let recovery = Recovery {
                game: Game::Lol,
                expected: &expected,
                id: crate::vault::AccountId::from_bytes([0; 16]),
            };
            let report = save_and_reopen(&world.deps(), &vault, NAME, &starter, Some(recovery));
            assert_eq!(
                report.save,
                Err(if wrong_account {
                    SaveError::SessionOfOtherAccount
                } else {
                    SaveError::VaultChanged
                })
            );
            assert_eq!(report.reopen, Reopen::NotAttempted);
            assert_eq!(world.quits(), 0);
            assert_eq!(vault_bytes(&vault), before);
        }
    }

    #[test]
    fn an_unconfirmed_exit_never_starts_another_client() {
        let world = World::new();
        world.script.quit_stops_client.set(false);
        let starter = Starter::new(&world);
        let report = save_and_reopen(&world.deps(), &no_vault(), NAME, &starter, None);
        assert_eq!(report.save, Err(SaveError::ClientStillRuns));
        assert_eq!(report.reopen, Reopen::NotAttempted);
        assert_eq!(starter.starts.get(), 0);
    }

    struct Denied(Vec<u8>);
    impl VaultStore for Denied {
        fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
            Ok(Some(self.0.clone()))
        }
        fn write(&self, _: &[u8]) -> Result<(), StoreError> {
            Err(StoreError { os_code: None })
        }
    }

    #[test]
    fn failed_write_and_failed_restart_have_independent_results() {
        for fail in [false, true] {
            let world = World::new();
            let mut starter = Starter::new(&world);
            starter.fail = fail;
            let old = vault_bytes(&vault_with(PUUID, NAME)).unwrap();
            let vault = Vault::new(FakeKeys::new(), Denied(old.clone()));
            let report = save_and_reopen(&world.deps(), &vault, NAME, &starter, None);
            assert!(matches!(report.save, Err(SaveError::Vault(_))));
            assert_eq!(
                report.reopen,
                if fail {
                    Reopen::Failed
                } else {
                    Reopen::Started(SignInResult::SignedIn)
                }
            );
            assert_eq!(starter.starts.get(), 1);
            assert_eq!(vault.store().0, old);
        }
    }

    fn recovery_report(
        world: &World,
        vault: &TestVault,
        starter: &Starter<'_>,
    ) -> crate::riot::save::SaveReport {
        let expected = Puuid::parse(PUUID).unwrap();
        let recovery = Recovery {
            game: Game::Lol,
            expected: &expected,
            id: vault.read_index().unwrap()[0].id,
        };
        save_and_reopen(&world.deps(), vault, NAME, starter, Some(recovery))
    }

    fn stored_main(vault: &TestVault) -> Vec<u8> {
        let open = vault.unlock().unwrap();
        let id = vault.read_index().unwrap()[0].id;
        let main = open
            .session(&id)
            .unwrap()
            .files
            .iter()
            .find(|file| {
                file.path
                    == super::super::files::record_path(
                        SaveRoot::RiotClientData,
                        "RiotGamesPrivateSettings.yaml",
                    )
            })
            .map(|file| file.bytes.to_vec());
        main.unwrap()
    }

    #[test]
    fn a_recovery_never_saves_the_dead_file_when_the_sign_in_is_not_kept() {
        let dead = main_file_of(PUUID);
        let world = world_not_kept(&dead);
        let vault = vault_with_main(PUUID, NAME, &dead);
        let before = vault_bytes(&vault);
        let starter = Starter::new(&world);
        let report = recovery_report(&world, &vault, &starter);
        assert_eq!(report.save, Err(SaveError::StaySignedInOff));
        assert_eq!(report.reopen, Reopen::NotAttempted);
        assert_eq!(world.quits(), 0);
        assert_eq!(starter.starts.get(), 0);
        assert_eq!(vault_bytes(&vault), before);
    }

    #[test]
    fn a_recovery_saves_a_new_file_when_the_sign_in_is_not_kept() {
        let dead = main_file_of(PUUID);
        let world = world_not_kept(&format!("{dead}new: \"synthetic-new\"\n"));
        let vault = vault_with_main(PUUID, NAME, &dead);
        let starter = Starter::new(&world);
        let report = recovery_report(&world, &vault, &starter);
        assert_eq!(report.save.unwrap().kind, SaveKind::Replaced);
        assert_eq!(world.quits(), 1);
        assert!(
            String::from_utf8(stored_main(&vault))
                .unwrap()
                .contains("synthetic-new")
        );
    }

    #[test]
    fn a_recovery_that_finds_the_dead_file_after_the_close_is_not_renewed() {
        let dead = main_file_of(PUUID);
        let world = World::new();
        world.put_main_file(&dead);
        let vault = vault_with_main(PUUID, NAME, &dead);
        let before = vault_bytes(&vault);
        let starter = Starter::new(&world);
        let report = recovery_report(&world, &vault, &starter);
        assert_eq!(report.save, Err(SaveError::SessionNotRenewed));
        assert_eq!(world.quits(), 1);
        assert_eq!(report.reopen, Reopen::Started(SignInResult::SignedIn));
        assert_eq!(starter.starts.get(), 1);
        assert_eq!(vault_bytes(&vault), before);
    }

    #[test]
    fn a_new_account_saves_the_same_file_in_all_three_situations() {
        let file = main_file_of(PUUID);
        // The sign-in is not kept and the file holds the session.
        let world = world_not_kept(&file);
        let starter = Starter::new(&world);
        let report = save_and_reopen(&world.deps(), &no_vault(), NAME, &starter, None);
        assert_eq!(report.save.unwrap().kind, SaveKind::Added);
        // The sign-in is kept and the file is the same after the close.
        let world = World::new();
        world.put_main_file(&file);
        let starter = Starter::new(&world);
        let report = save_and_reopen(&world.deps(), &no_vault(), NAME, &starter, None);
        assert_eq!(report.save.unwrap().kind, SaveKind::Added);
        // A normal save of a known account replaces the record, also when the
        // file did not change.
        let vault = vault_with_main(PUUID, NAME, &file);
        let report = save_and_reopen(&world.deps(), &vault, NAME, &starter, None);
        assert_eq!(report.save.unwrap().kind, SaveKind::Replaced);
    }

    #[test]
    fn a_recovery_without_a_vault_closes_nothing() {
        let world = World::new();
        let vault = no_vault();
        let starter = Starter::new(&world);
        let expected = Puuid::parse(PUUID).unwrap();
        let recovery = Recovery {
            game: Game::Lol,
            expected: &expected,
            id: crate::vault::AccountId::from_bytes([0; 16]),
        };
        let report = save_and_reopen(&world.deps(), &vault, NAME, &starter, Some(recovery));
        assert_eq!(report.save, Err(SaveError::VaultChanged));
        assert_eq!(report.reopen, Reopen::NotAttempted);
        assert_eq!(world.quits(), 0);
        assert_eq!(key_calls(&vault), 0);
        assert!(vault_bytes(&vault).is_none());
    }

    #[test]
    fn a_recovery_with_an_unknown_owner_saves_nothing_even_when_the_sign_in_is_kept() {
        // The file holds a session, but it does not name its account. A
        // recovery needs the proof, so the old record stays.
        let world = World::new();
        world.put_main_file(MAIN_FILE);
        let vault = vault_with_main(PUUID, NAME, &main_file_of(PUUID));
        let before = vault_bytes(&vault);
        let starter = Starter::new(&world);
        let report = recovery_report(&world, &vault, &starter);
        assert_eq!(report.save, Err(SaveError::SessionOwnerUnknown));
        assert_eq!(world.quits(), 1);
        assert_eq!(report.reopen, Reopen::Started(SignInResult::SignedIn));
        assert_eq!(vault_bytes(&vault), before);
    }

    #[test]
    fn open_client_waits_when_only_riot_client_runs() {
        let expected = Puuid::parse(PUUID).unwrap();
        for (extra, want) in [
            (None, Reopen::Started(SignInResult::SignedIn)),
            (Some("VALORANT-Win64-Shipping.exe"), Reopen::Failed),
            (Some("League of Legends.exe"), Reopen::Failed),
            (Some("LeagueClientUx.exe"), Reopen::Failed),
        ] {
            let world = World::new();
            if let Some(name) = extra {
                world.add_process(77, name);
            }
            let starter = Starter::new(&world);
            let deps = SignInDeps {
                config: &world.config,
                lockfile: &world.lockfile,
                processes: &world.processes,
                api: &world.connector,
                clock: &world.clock,
            };
            for game in [None, Some(Game::Lol)] {
                assert_eq!(reopen_client(&deps, &starter, game, &expected), want);
                assert_eq!(starter.starts.get(), 0);
            }
            assert_eq!(world.quits(), 0);
        }
    }

    #[test]
    fn a_restart_failure_does_not_undo_a_save() {
        let world = World::new();
        let mut starter = Starter::new(&world);
        starter.fail = true;
        let vault = no_vault();
        let report = save_and_reopen(&world.deps(), &vault, NAME, &starter, None);
        assert_eq!(report.save.unwrap().kind, SaveKind::Added);
        assert_eq!(report.reopen, Reopen::Failed);
        assert_eq!(vault.read_index().unwrap().len(), 1);
    }
}

#[test]
fn the_manual_wait_accepts_a_second_factor_and_shows_the_full_notice() {
    use super::launch::{ManualStep, SignInDeps, wait_for_manual_sign_in};
    let world = World::new();
    let deps = SignInDeps {
        config: &world.config,
        processes: &world.processes,
        clock: &world.clock,
        lockfile: &world.lockfile,
        api: &world.connector,
    };
    let expected = Puuid::parse(PUUID).unwrap();
    world.script.state.set(SessionState {
        kind: SessionKind::NeedsMultifactor,
        persist_login: false,
    });
    let mut noticed = false;
    let result = wait_for_manual_sign_in(&deps, &expected, |step| {
        match step {
            ManualStep::SecondFactor(_) => world.script.state.set(SessionState {
                kind: SessionKind::Authenticated,
                persist_login: true,
            }),
            ManualStep::Notice(_) => noticed = true,
            _ => panic!("unexpected step"),
        }
        true
    });
    assert_eq!(result, Ok(()));
    assert!(noticed);
    assert_eq!(
        world.clock.slept(),
        world.config.manual_sign_in_poll + world.config.restart_notice
    );
    assert_eq!(world.quits(), 0);
}

#[test]
fn the_manual_wait_never_closes_on_timeout_wrong_account_or_cancel() {
    use super::launch::{ManualError, SignInDeps, wait_for_manual_sign_in};
    let world = World::new();
    let deps = SignInDeps {
        config: &world.config,
        processes: &world.processes,
        clock: &world.clock,
        lockfile: &world.lockfile,
        api: &world.connector,
    };
    let wait = |account, accept| {
        wait_for_manual_sign_in(&deps, &Puuid::parse(account).unwrap(), |_| accept)
    };
    assert_eq!(wait(PUUID, false), Err(ManualError::Cancelled));
    assert_eq!(wait(OTHER_PUUID, true), Err(ManualError::WrongAccount));
    world.script.state.set(SessionState {
        kind: SessionKind::NeedsCredentials,
        persist_login: false,
    });
    assert_eq!(wait(PUUID, true), Err(ManualError::Timeout));
    assert_eq!(world.clock.slept(), world.config.manual_sign_in_wait);
    assert_eq!(world.quits(), 0);
}

#[test]
fn the_manual_wait_can_cancel_while_the_sign_in_is_open() {
    use super::launch::{ManualError, ManualStep, SignInDeps, wait_for_manual_sign_in};
    let world = World::new();
    let deps = SignInDeps {
        config: &world.config,
        processes: &world.processes,
        clock: &world.clock,
        lockfile: &world.lockfile,
        api: &world.connector,
    };
    world.script.state.set(SessionState {
        kind: SessionKind::NeedsCredentials,
        persist_login: false,
    });
    let mut shown = Vec::new();
    let result = wait_for_manual_sign_in(&deps, &Puuid::parse(PUUID).unwrap(), |step| {
        shown.push(step);
        shown.len() < 3
    });
    assert_eq!(result, Err(ManualError::Cancelled));
    assert!(
        shown
            .iter()
            .all(|step| matches!(step, ManualStep::SignIn(_)))
    );
    assert_eq!(world.clock.sleeps(), 2);
    assert_eq!(world.quits(), 0);
}

#[test]
fn the_manual_wait_goes_on_when_riot_client_closes_and_never_closes_it() {
    use super::launch::{ManualError, SignInDeps, wait_for_manual_sign_in};
    let world = World::new();
    let deps = SignInDeps {
        config: &world.config,
        processes: &world.processes,
        clock: &world.clock,
        lockfile: &world.lockfile,
        api: &world.connector,
    };
    let expected = Puuid::parse(PUUID).unwrap();
    world.script.state.set(SessionState {
        kind: SessionKind::NeedsCredentials,
        persist_login: false,
    });
    // Riot Client closes on the first look. It comes back later.
    let mut looks = 0;
    let result = wait_for_manual_sign_in(&deps, &expected, |_| {
        looks += 1;
        match looks {
            1 => {
                world.processes.0.borrow_mut().clear();
                *world.lockfile.0.borrow_mut() = None;
            }
            3 => {
                world.add_process(1234, "Riot Client.exe");
                *world.lockfile.0.borrow_mut() = Some(LOCKFILE.to_owned());
                world.script.state.set(SessionState {
                    kind: SessionKind::Authenticated,
                    persist_login: true,
                });
            }
            _ => {}
        }
        true
    });
    assert_eq!(result, Ok(()));
    // Riot Client that stays closed ends with a time-out.
    let world = World::new();
    world.processes.0.borrow_mut().clear();
    *world.lockfile.0.borrow_mut() = None;
    let deps = SignInDeps {
        config: &world.config,
        processes: &world.processes,
        clock: &world.clock,
        lockfile: &world.lockfile,
        api: &world.connector,
    };
    assert_eq!(
        wait_for_manual_sign_in(&deps, &expected, |_| true),
        Err(ManualError::Timeout)
    );
    assert_eq!(world.script.connects.get(), 0);
    assert_eq!(world.quits(), 0);
}
