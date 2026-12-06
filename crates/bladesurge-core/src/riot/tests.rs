//! Tests of the save sequence. All data is synthetic. No test reads a real
//! file, starts a process or calls an API.

use std::rc::Rc;
use std::time::Duration;

use super::api::{ApiCall, ApiError, ApiErrorKind, Puuid, SessionKind, SessionState};
use super::config::RiotConfig;
use super::fakes::{
    ApiScript, FakeClock, FakeConnector, FakeFiles, FakeKeys, FakeLockfile, FakeProcesses,
    MemStore, RecordingObserver,
};
use super::files::{FileError, FileErrorKind, FilesError, SaveRoot};
use super::lockfile::LockfileError;
use super::process::ProcessInfo;
use super::save::{SaveDeps, SaveError, SaveKind, SaveOutcome, SaveStep, save_active};
use crate::vault::{KeySourceError, Session, Vault, VaultError};

const PUUID: &str = "00000000-0000-4000-8000-000000000000";
const OTHER_PUUID: &str = "00000000-0000-4000-8000-000000000001";
const PASSWORD: &str = "synthetic-password";
const TOKEN: &str = "synthetic-not-a-token";
const LOCKFILE: &str = "Riot Client:1234:50000:synthetic-password:https";
const MAIN_FILE: &str = "rso-authenticator:\n  tdid:\n    value: \"synthetic-device\"\npsl:\n  authorization:\n    riot-client:\n      refresh_token: \"synthetic-not-a-token\"\n";
const NAME: &str = "Main#EUW";
const SECRET_TEXTS: [&str; 4] = [PASSWORD, PUUID, OTHER_PUUID, TOKEN];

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
            SaveStep::ClosingClient,
            SaveStep::WaitingForExit,
            SaveStep::ReadingFiles,
            SaveStep::UnlockPrompt { prompt: 1, of: 2 },
            SaveStep::UnlockPrompt { prompt: 2, of: 2 },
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
fn a_new_account_with_a_used_name_gives_name_in_use() {
    let world = World::new();
    let vault = vault_with(OTHER_PUUID, NAME);
    let before = vault_bytes(&vault);
    assert_eq!(world.save(&vault, NAME), Err(SaveError::NameInUse));
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn no_session_in_the_file_gives_the_error_and_no_gesture() {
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
        assert_eq!(key_calls(&vault), 0);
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

#[test]
fn stay_signed_in_off_gets_no_quit() {
    let world = World::new();
    world.script.state.set(SessionState {
        kind: SessionKind::Authenticated,
        persist_login: false,
    });
    assert_refused_before_close(&world, &no_vault(), SaveError::StaySignedInOff);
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
    assert_eq!(key_calls(&vault), 0);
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

    // A first save that is cancelled makes no vault file.
    let world = World::new();
    let vault = no_vault();
    vault.keys().error.set(Some(KeySourceError::Cancelled));
    assert_eq!(world.save(&vault, NAME), Err(SaveError::Cancelled));
    assert_eq!(vault_bytes(&vault), None);
}

#[test]
fn the_limits_give_an_error_before_the_unlock() {
    let mut world = World::new();
    world.config.max_files = 1;
    let vault = vault_with(OTHER_PUUID, "Other#EUW");
    let before = vault_bytes(&vault);
    assert_eq!(
        world.save(&vault, NAME),
        Err(SaveError::Files(FilesError::TooManyFiles))
    );
    assert_eq!(key_calls(&vault), 0);
    assert_eq!(vault_bytes(&vault), before);

    let mut world = World::new();
    // The main file is 126 bytes or more. The two other files are small.
    world.config.max_total_bytes = MAIN_FILE.len() + 5;
    let vault = no_vault();
    assert_eq!(
        world.save(&vault, NAME),
        Err(SaveError::Files(FilesError::TooLarge))
    );
    assert_eq!(key_calls(&vault), 0);
    assert_eq!(vault_bytes(&vault), None);
}

#[test]
fn a_file_that_stays_locked_gives_a_files_error_before_the_unlock() {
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
    assert_eq!(key_calls(&vault), 0);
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
fn no_secret_is_in_a_debug_text_or_an_error_text() {
    let mut texts: Vec<String> = Vec::new();
    let mut note = |text: String| texts.push(text);

    // The errors of real runs.
    let world = World::new();
    *world.lockfile.0.borrow_mut() =
        Some("Riot Client:1234:port:synthetic-password:https".to_owned());
    let error = world.save(&no_vault(), NAME).unwrap_err();
    note(format!("{error:?} {error}"));

    let world = World::new();
    world.files.put(
        SaveRoot::RiotClientData,
        "RiotGamesPrivateSettings.yaml",
        b"refresh_token: \"\"\n",
    );
    let error = world.save(&no_vault(), NAME).unwrap_err();
    note(format!("{error:?} {error}"));

    let world = World::new();
    *world.script.puuid.borrow_mut() = format!("{PUUID} bad");
    let error = world.save(&no_vault(), NAME).unwrap_err();
    note(format!("{error:?} {error}"));

    let world = World::new();
    let outcome = world.save(&no_vault(), NAME).expect("save");
    note(format!("{outcome:?}"));

    // Each variant, with the worst case input.
    let all = [
        SaveError::InvalidName,
        SaveError::Vault(VaultError::Damaged),
        SaveError::Cancelled,
        SaveError::GameOpen,
        SaveError::LolClientOpen,
        SaveError::ClientNotRunning,
        SaveError::NotSignedIn,
        SaveError::StaySignedInOff,
        SaveError::ClientStillRuns,
        SaveError::NoSessionInFile,
        SaveError::NameInUse,
        SaveError::Files(FilesError::BadPath),
        SaveError::LockfileDamaged(LockfileError::EmptyPassword),
    ];
    for error in all {
        note(format!("{error:?} {error}"));
    }

    // The secret types.
    let puuid = Puuid::parse(PUUID).expect("puuid");
    note(format!("{puuid:?}"));
    let lockfile = super::lockfile::parse_lockfile(LOCKFILE).expect("lockfile");
    note(format!("{lockfile:?} {:?}", lockfile.password));

    for text in texts {
        for secret in SECRET_TEXTS {
            assert!(!text.contains(secret), "{text}");
        }
    }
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
