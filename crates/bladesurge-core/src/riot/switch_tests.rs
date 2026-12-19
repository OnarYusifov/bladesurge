//! Tests of the switch. All data is synthetic. No test reads a real file,
//! starts or stops a process, or calls an API.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use zeroize::Zeroizing;

use super::api::{ApiCall, ApiErrorKind, Puuid, SessionKind, SessionState};
use super::close::{self, CloseDeps, CloseError};
use super::config::RiotConfig;
use super::files::{FileError, FileErrorKind, FilesError, SaveRoot};
use super::identity::IdentityError;
use super::launch::{Game, SignInResult, StartError};
use super::prompts::Question;
use super::restore::{self, RecordError, RestoreError, Rollback};
use super::switch::{OutgoingSave, SwitchError, SwitchOutcome, SwitchStep, switch_account};
use super::switch_fakes::{Sim, SimKeys, SimStore, api_error};
use crate::vault::{KeySourceError, Session, SessionFile, Vault, VaultError};

const A: &str = "00000000-0000-4000-8000-00000000000a";
const B: &str = "00000000-0000-4000-8000-00000000000b";
const C: &str = "00000000-0000-4000-8000-00000000000c";
const NAME_A: &str = "Main#EUW";
const NAME_B: &str = "Alt#EUW";
const MAIN: &str = "RiotGamesPrivateSettings.yaml";

type TestVault = Vault<SimKeys, SimStore>;
type Files = Vec<(String, Vec<u8>)>;

fn token(sub: &str) -> String {
    format!(
        "synthetic.{}.synthetic",
        URL_SAFE_NO_PAD.encode(format!(r#"{{"sub":"{sub}"}}"#))
    )
}

/// A session file with a session of the account `puuid`.
fn main_file(puuid: &str, marker: &str) -> String {
    format!(
        "psl:\n  authorization:\n    riot-client:\n      refresh_token: \"synthetic-{marker}\"\n      id_token: \"{}\"\n",
        token(puuid)
    )
}

/// A session file with a session and without a named account.
fn main_file_no_owner(marker: &str) -> String {
    format!(
        "psl:\n  authorization:\n    riot-client:\n      refresh_token: \"synthetic-{marker}\"\n"
    )
}

const NO_SESSION: &str = "rso-authenticator:\n  tdid:\n    value: \"synthetic-device\"\n";

fn record(puuid: &str, marker: &str, extra: bool) -> Files {
    let mut files = vec![
        (
            format!("riot-client-data/{MAIN}"),
            main_file(puuid, marker).into_bytes(),
        ),
        (
            "riot-client-data/Sessions/extra.dat".to_owned(),
            format!("extra-{marker}").into_bytes(),
        ),
        (
            format!("lol-data/{MAIN}"),
            format!("lol-{marker}").into_bytes(),
        ),
    ];
    if extra {
        files.push((
            "riot-client-data/Config/only.dat".to_owned(),
            format!("only-{marker}").into_bytes(),
        ));
    }
    files
}

fn build_vault(sim: &Rc<Sim>, accounts: Vec<(&str, &str, Files)>) -> TestVault {
    let vault = Vault::new(
        SimKeys(Rc::clone(sim)),
        SimStore {
            sim: Rc::clone(sim),
            bytes: RefCell::new(None),
        },
    );
    vault.create().expect("create");
    let mut open = vault.unlock().expect("unlock");
    for (name, puuid, files) in accounts {
        let files = files
            .into_iter()
            .map(|(path, bytes)| SessionFile {
                path,
                bytes: Zeroizing::new(bytes),
            })
            .collect();
        open.add(
            name,
            Session {
                puuid: puuid.to_owned(),
                files,
                saved_at: 1,
            },
        )
        .expect("add");
    }
    vault.save(open).expect("save");
    sim.key_calls.set(0);
    sim.log.borrow_mut().clear();
    vault
}

/// The live files of account A: three files of the client, one file of the
/// LoL client.
fn put_live_of_a(sim: &Sim) {
    sim.put(
        SaveRoot::RiotClientData,
        MAIN,
        main_file(A, "live-a").as_bytes(),
    );
    sim.put(
        SaveRoot::RiotClientData,
        "Sessions/extra.dat",
        b"extra-live-a",
    );
    sim.put(SaveRoot::RiotClientData, "Sessions/a-only.dat", b"a-only");
    sim.put(SaveRoot::LolData, MAIN, b"lol-live-a");
}

/// A PC with Riot Client signed in as A. The vault holds A (an old copy) and
/// B. The switch goes to B.
fn world() -> (Rc<Sim>, TestVault) {
    world_with(|_| {})
}

fn world_with(configure: impl FnOnce(&mut Sim)) -> (Rc<Sim>, TestVault) {
    let mut sim = Sim::new(A, B);
    put_live_of_a(&sim);
    configure(&mut sim);
    let sim = Rc::new(sim);
    let vault = build_vault(
        &sim,
        vec![
            (NAME_A, A, record(A, "old-a", false)),
            (NAME_B, B, record(B, "b", true)),
        ],
    );
    (sim, vault)
}

fn run(sim: &Sim, vault: &TestVault, name: &str) -> Result<SwitchOutcome, SwitchError> {
    switch_account(&sim.deps(), vault, name, Game::Lol)
}

fn vault_bytes(vault: &TestVault) -> Option<Vec<u8>> {
    vault.store().bytes.borrow().clone()
}

/// The files of the record of one account, read from the vault.
fn vault_files(vault: &TestVault, puuid: &str) -> Files {
    let open = vault.unlock().expect("unlock");
    let row = open
        .index()
        .into_iter()
        .find(|row| open.session(&row.id).is_some_and(|s| s.puuid == puuid))
        .expect("record");
    open.session(&row.id)
        .expect("session")
        .files
        .iter()
        .map(|file| (file.path.clone(), file.bytes.to_vec()))
        .collect()
}

fn text_of(files: &Files, path: &str) -> String {
    let bytes = &files.iter().find(|(p, _)| p == path).expect("file").1;
    String::from_utf8_lossy(bytes).into_owned()
}

fn live_main(sim: &Sim) -> String {
    String::from_utf8_lossy(&sim.file(SaveRoot::RiotClientData, MAIN).expect("main")).into_owned()
}

/// The live files that B's record holds.
fn expect_live_of_b(sim: &Sim) {
    let mut expected: Vec<(SaveRoot, String, Vec<u8>)> = Vec::new();
    for (path, bytes) in record(B, "b", true) {
        let (root, relative) = super::files::parse_record_path(&path).expect("path");
        expected.push((root, relative, bytes));
    }
    let snapshot = sim.snapshot();
    assert_eq!(snapshot.len(), expected.len(), "the set of files");
    for (root, relative, bytes) in expected {
        assert_eq!(
            snapshot.get(&(root, relative.clone())),
            Some(&bytes),
            "{relative}"
        );
    }
}

fn assert_no_secret(text: &str) {
    for secret in [
        A,
        B,
        C,
        "0000-4000",
        "synthetic",
        "refresh_token",
        "id_token",
    ] {
        assert!(!text.contains(secret), "secret in: {text}");
    }
}

/// Make sure that a refusal closed nothing and changed nothing.
fn assert_refused(sim: &Sim, vault: &TestVault, expected: SwitchError, unlocks: u32) {
    let vault_before = vault_bytes(vault);
    let files_before = sim.snapshot();
    let error = run(sim, vault, NAME_B).expect_err("refused");
    assert_eq!(error, expected);
    assert_no_secret(&format!("{error:?} {error}"));
    assert_eq!(sim.quits.get(), 0, "no quit");
    assert!(sim.stops.borrow().is_empty(), "no stop");
    assert!(!sim.changed_a_file(), "no file change");
    assert!(!sim.has_event("vault-write"), "no vault write");
    assert!(!sim.has_event("start"), "no start");
    assert_eq!(vault_bytes(vault), vault_before, "vault bytes");
    assert_eq!(sim.snapshot(), files_before, "files");
    assert_eq!(sim.key_calls.get(), unlocks, "unlocks");
}

// ---------------------------------------------------------------- full run

#[test]
fn a_switch_restores_the_selected_account_and_saves_the_outgoing_one() {
    let (sim, vault) = world();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(
        outcome,
        SwitchOutcome {
            sign_in: SignInResult::SignedIn,
            outgoing: OutgoingSave::Saved,
            forced_stop: false,
        }
    );
    expect_live_of_b(&sim);
    assert_eq!(sim.key_calls.get(), 1, "one gesture");
    assert_eq!(sim.quits.get(), 1);
    assert!(sim.stops.borrow().is_empty());
    // The vault holds the live copy of A, and B is as before.
    let files_a = vault_files(&vault, A);
    assert_eq!(
        text_of(&files_a, &format!("riot-client-data/{MAIN}")),
        main_file(A, "live-a")
    );
    assert_eq!(
        text_of(&files_a, "lol-data/RiotGamesPrivateSettings.yaml"),
        "lol-live-a"
    );
    assert!(
        files_a
            .iter()
            .any(|(p, _)| p == "riot-client-data/Sessions/a-only.dat")
    );
    assert_eq!(vault_files(&vault, B), record(B, "b", true));
}

#[test]
fn the_game_gets_its_launch_arguments() {
    let (sim, vault) = world();
    switch_account(&sim.deps(), &vault, NAME_B, Game::Valorant).expect("switch");
    assert_eq!(
        *sim.started_with.borrow(),
        [(
            Game::Valorant,
            vec![
                "--launch-product=valorant".to_owned(),
                "--launch-patchline=live".to_owned()
            ]
        )]
    );
    let (sim, vault) = world();
    run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(
        sim.started_with.borrow()[0].1,
        [
            "--launch-product=league_of_legends",
            "--launch-patchline=live"
        ]
    );
}

#[test]
fn the_steps_are_shown_in_order() {
    let (sim, vault) = world();
    run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(
        *sim.steps.borrow(),
        [
            SwitchStep::UnlockPrompt,
            SwitchStep::ClosingClient,
            SwitchStep::RestoringSession,
            SwitchStep::WaitingForSignIn,
        ]
    );
}

#[test]
fn the_events_have_the_order_of_the_plan() {
    let (sim, vault) = world();
    run(&sim, &vault, NAME_B).expect("switch");
    let at = |prefix: &str| sim.position(prefix).unwrap_or_else(|| panic!("{prefix}"));
    let last_write = sim
        .events()
        .iter()
        .rposition(|e| e.starts_with("write:") || e.starts_with("remove:"))
        .expect("write");
    assert!(at("unlock") < at("quit"));
    assert!(at("quit") < at("vault-write"));
    assert!(
        at("vault-write") < at("remove:"),
        "vault before the live files"
    );
    assert!(at("vault-write") < at("write:"));
    assert!(last_write < at("start"));
}

#[test]
fn an_unknown_account_name_changes_nothing_and_asks_for_no_gesture() {
    let (sim, vault) = world();
    let before = vault_bytes(&vault);
    assert_eq!(
        run(&sim, &vault, "Nobody#EUW"),
        Err(SwitchError::UnknownAccount)
    );
    assert_eq!(sim.key_calls.get(), 0);
    assert_eq!(sim.quits.get(), 0);
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn a_missing_or_damaged_vault_stops_before_the_unlock() {
    let (sim, vault) = world();
    *vault.store().bytes.borrow_mut() = None;
    assert_refused(&sim, &vault, SwitchError::Vault(VaultError::NoVault), 0);
    let (sim, vault) = world();
    *vault.store().bytes.borrow_mut() = Some(b"not a vault".to_vec());
    let error = run(&sim, &vault, NAME_B).expect_err("damaged");
    assert!(matches!(error, SwitchError::Vault(_)));
    assert_eq!(sim.key_calls.get(), 0);
    assert_eq!(sim.quits.get(), 0);
}

// --------------------------------------------------------------- questions

#[test]
fn an_open_game_is_waited_for_until_it_is_gone() {
    let (sim, vault) = world();
    sim.add_process(900, "VALORANT-Win64-Shipping.exe");
    sim.game_leaves_at.set(Some(3));
    run(&sim, &vault, NAME_B).expect("switch");
    let lefts: Vec<u64> = sim
        .wait_lefts
        .borrow()
        .iter()
        .map(Duration::as_secs)
        .collect();
    assert_eq!(lefts, [180, 179, 178], "the prompt sees the time left");
    assert!(sim.sleeps_total() >= Duration::from_secs(3));
    // The unlock came after the wait.
    assert_eq!(sim.key_calls.get(), 1);
}

#[test]
fn a_cancel_during_the_wait_closes_nothing_and_asks_for_no_gesture() {
    let (sim, vault) = world();
    sim.add_process(900, "League of Legends.exe");
    sim.cancel_wait_at.set(Some(2));
    assert_refused(&sim, &vault, SwitchError::WaitCancelled, 0);
    assert_eq!(sim.wait_lefts.borrow().len(), 2);
}

#[test]
fn a_cancel_after_the_last_look_at_the_game_asks_for_no_gesture() {
    let (sim, vault) = world();
    sim.add_process(900, "VALORANT-Win64-Shipping.exe");
    // The game closes, and the cancel comes in the same second.
    sim.game_leaves_at.set(Some(1));
    sim.late_cancel.set(true);
    assert_refused(&sim, &vault, SwitchError::WaitCancelled, 0);
}

#[test]
fn a_cancel_during_the_unlock_closes_nothing() {
    let (sim, vault) = world();
    *sim.after_unlock.borrow_mut() = Some(Box::new(|sim| sim.late_cancel.set(true)));
    assert_refused(&sim, &vault, SwitchError::WaitCancelled, 1);
}

#[test]
fn a_game_that_stays_open_ends_the_wait_after_the_wait_time() {
    let (sim, vault) = world_with(|sim| {
        sim.config.game_wait = Duration::from_secs(3);
        sim.add_process(900, "League of Legends.exe");
    });
    assert_refused(&sim, &vault, SwitchError::GameStillOpen, 0);
    let lefts: Vec<u64> = sim
        .wait_lefts
        .borrow()
        .iter()
        .map(Duration::as_secs)
        .collect();
    assert_eq!(lefts, [3, 2, 1]);
}

#[test]
fn the_phases_of_the_list_ask_a_question() {
    for phase in [
        "ReadyCheck",
        "ChampSelect",
        "GameStart",
        "InProgress",
        "Reconnect",
        "CheckedIntoTournament",
        "\"champselect\"",
    ] {
        let (sim, vault) = world();
        sim.add_process(901, "LeagueClient.exe");
        *sim.phase.borrow_mut() = Ok(phase.to_owned());
        run(&sim, &vault, NAME_B).expect("switch");
        assert_eq!(*sim.asked.borrow(), [Question::MatchOpen], "{phase}");
    }
}

#[test]
fn the_lobby_and_other_phases_ask_no_question() {
    for phase in ["Lobby", "None", "Matchmaking", "EndOfGame"] {
        let (sim, vault) = world();
        sim.add_process(901, "LeagueClient.exe");
        *sim.phase.borrow_mut() = Ok(phase.to_owned());
        run(&sim, &vault, NAME_B).expect("switch");
        assert!(sim.asked.borrow().is_empty(), "{phase}");
        assert_eq!(sim.phase_calls.get(), 2, "before and after the unlock");
    }
}

#[test]
fn a_phase_that_cannot_be_read_asks_a_question() {
    let (sim, vault) = world();
    sim.add_process(901, "LeagueClientUx.exe");
    *sim.phase.borrow_mut() = Err(super::prompts::PhaseError);
    run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(*sim.asked.borrow(), [Question::MatchOpen]);
    let (sim, vault) = world();
    sim.add_process(901, "LeagueClientUx.exe");
    *sim.phase.borrow_mut() = Ok(String::new());
    run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(*sim.asked.borrow(), [Question::MatchOpen]);
}

#[test]
fn the_phase_is_not_read_when_no_lol_client_runs() {
    let (sim, vault) = world();
    *sim.phase.borrow_mut() = Ok("ChampSelect".to_owned());
    run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(sim.phase_calls.get(), 0);
    assert!(sim.asked.borrow().is_empty());
}

#[test]
fn a_no_to_the_match_question_closes_nothing_and_asks_for_no_gesture() {
    let (sim, vault) = world();
    sim.add_process(901, "LeagueClient.exe");
    *sim.phase.borrow_mut() = Ok("InProgress".to_owned());
    sim.match_answer.set(false);
    assert_refused(&sim, &vault, SwitchError::Declined, 0);
    assert_eq!(*sim.asked.borrow(), [Question::MatchOpen]);
}

#[test]
fn a_game_that_opens_after_the_gesture_stops_the_switch() {
    let (sim, vault) = world();
    *sim.after_unlock.borrow_mut() = Some(Box::new(|sim| {
        sim.add_process(902, "VALORANT-Win64-Shipping.exe");
    }));
    assert_refused(&sim, &vault, SwitchError::GameOpened, 1);
}

#[test]
fn a_phase_that_needs_a_question_after_the_gesture_stops_the_switch() {
    let (sim, vault) = world();
    sim.add_process(901, "LeagueClient.exe");
    *sim.phase.borrow_mut() = Ok("Lobby".to_owned());
    *sim.after_unlock.borrow_mut() = Some(Box::new(|sim| {
        *sim.phase.borrow_mut() = Ok("ChampSelect".to_owned());
    }));
    assert_refused(&sim, &vault, SwitchError::PhaseChanged, 1);
}

#[test]
fn a_phase_that_got_a_yes_before_the_gesture_does_not_stop_the_switch() {
    let (sim, vault) = world();
    sim.add_process(901, "LeagueClient.exe");
    *sim.phase.borrow_mut() = Ok("ChampSelect".to_owned());
    run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(*sim.asked.borrow(), [Question::MatchOpen], "asked once");
}

// ---------------------------------------------------------------- identity

#[test]
fn a_sign_in_that_is_not_kept_asks_and_the_switch_does_not_save_it() {
    let (sim, vault) = world_with(|sim| {
        sim.state.set(SessionState {
            kind: SessionKind::Authenticated,
            persist_login: false,
        });
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    });
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(*sim.asked.borrow(), [Question::SessionNotKept]);
    assert_eq!(outcome.outgoing, OutgoingSave::NotKept);
    assert!(!sim.has_event("vault-write"));
    assert_eq!(vault_files(&vault, A), record(A, "old-a", false));
    expect_live_of_b(&sim);
}

#[test]
fn a_no_to_the_not_kept_question_closes_nothing_and_asks_for_no_gesture() {
    let (sim, vault) = world_with(|sim| {
        sim.state.set(SessionState {
            kind: SessionKind::Authenticated,
            persist_login: false,
        });
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
        sim.not_kept_answer.set(false);
    });
    assert_refused(&sim, &vault, SwitchError::Declined, 0);
    assert_eq!(*sim.asked.borrow(), [Question::SessionNotKept]);
}

#[test]
fn the_file_decides_when_riot_client_says_not_kept() {
    // The file holds a session of the same account: it is kept.
    let (sim, vault) = world_with(|sim| {
        sim.state.set(SessionState {
            kind: SessionKind::Authenticated,
            persist_login: false,
        });
    });
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert!(sim.asked.borrow().is_empty());
    assert_eq!(outcome.outgoing, OutgoingSave::Saved);
}

#[test]
fn a_not_kept_answer_with_a_session_of_another_account_stops_before_the_unlock() {
    // Riot Client says "not kept", but the file holds a session that is not
    // of the active account. The file decides: the switch must not go on.
    for (file, expected) in [
        (main_file(C, "x"), IdentityError::SessionOfOtherAccount),
        (main_file_no_owner("x"), IdentityError::SessionOwnerUnknown),
    ] {
        let (sim, vault) = world_with(|sim| {
            sim.state.set(SessionState {
                kind: SessionKind::Authenticated,
                persist_login: false,
            });
            sim.put(SaveRoot::RiotClientData, MAIN, file.as_bytes());
        });
        assert_refused(&sim, &vault, SwitchError::Identity(expected), 0);
        assert!(sim.asked.borrow().is_empty(), "no question");
        let text = SwitchError::Identity(expected).to_string();
        assert!(text.ends_with("Nothing changed."), "{text}");
    }
}

const PROMPTS: [SessionKind; 2] = [SessionKind::NeedsCredentials, SessionKind::NeedsMultifactor];

fn state(kind: SessionKind) -> SessionState {
    SessionState {
        kind,
        persist_login: true,
    }
}

#[test]
fn a_prompt_with_no_session_in_the_file_gives_no_active_account_and_no_wait() {
    for kind in PROMPTS {
        let (sim, vault) = world_with(|sim| {
            sim.state.set(state(kind));
            sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
        });
        let before = vault_bytes(&vault);
        let outcome = run(&sim, &vault, NAME_B).expect("switch");
        assert_eq!(outcome.outgoing, OutgoingSave::NoActiveAccount);
        assert!(sim.asked.borrow().is_empty());
        assert_eq!(sim.sleeps_total(), Duration::ZERO, "no wait");
        assert_eq!(vault_bytes(&vault), before, "no vault write");
        expect_live_of_b(&sim);
    }
}

#[test]
fn a_prompt_that_stays_with_a_session_in_the_file_asks_and_saves_nothing() {
    for kind in PROMPTS {
        let (sim, vault) = world_with(|sim| sim.state.set(state(kind)));
        let before = vault_bytes(&vault);
        let outcome = run(&sim, &vault, NAME_B).expect("switch");
        assert_eq!(*sim.asked.borrow(), [Question::SessionDead], "{kind:?}");
        assert_eq!(outcome.outgoing, OutgoingSave::DeadSession);
        assert!(
            sim.sleeps_total() >= sim.config.dead_session_stable,
            "the prompt had to stay for the stable time"
        );
        assert!(!sim.has_event("vault-write"));
        assert_eq!(vault_bytes(&vault), before, "the old record stays");
        assert_eq!(vault_files(&vault, A), record(A, "old-a", false));
        expect_live_of_b(&sim);
    }
}

#[test]
fn a_no_to_the_dead_session_question_changes_nothing() {
    let (sim, vault) = world_with(|sim| {
        sim.state.set(state(SessionKind::NeedsCredentials));
        sim.dead_answer.set(false);
    });
    assert_refused(&sim, &vault, SwitchError::Declined, 0);
    assert_eq!(*sim.asked.borrow(), [Question::SessionDead]);
}

#[test]
fn a_prompt_that_goes_away_gives_the_account_as_usual() {
    let (sim, vault) = world_with(|sim| {
        *sim.state_script.borrow_mut() = [
            state(SessionKind::NeedsCredentials),
            state(SessionKind::NeedsCredentials),
            state(SessionKind::Authenticated),
        ]
        .into();
    });
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert!(sim.asked.borrow().is_empty(), "no question");
    assert_eq!(outcome.outgoing, OutgoingSave::Saved);
    assert_eq!(
        text_of(&vault_files(&vault, A), &format!("riot-client-data/{MAIN}")),
        main_file(A, "live-a")
    );
}

#[test]
fn another_state_with_a_session_in_the_file_uses_the_file() {
    let (sim, vault) = world_with(|sim| sim.state.set(state(SessionKind::Other)));
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::Saved);
    assert!(sim.asked.borrow().is_empty());
}

#[test]
fn a_prompt_with_a_session_of_an_account_not_in_the_vault_still_asks_only_the_dead_question() {
    let (sim, vault) = world_with(|sim| {
        sim.state.set(state(SessionKind::NeedsCredentials));
        sim.put(SaveRoot::RiotClientData, MAIN, main_file(C, "x").as_bytes());
    });
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::DeadSession);
    assert_eq!(*sim.asked.borrow(), [Question::SessionDead]);
}

// ------------------------------------------------- the last guard (step 7)

#[test]
fn a_session_that_appears_after_a_not_kept_state_is_saved_when_it_is_of_the_active_account() {
    let (sim, vault) = world_with(|sim| {
        sim.state.set(SessionState {
            kind: SessionKind::Authenticated,
            persist_login: false,
        });
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    });
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(
            SaveRoot::RiotClientData,
            MAIN,
            main_file(A, "late").as_bytes(),
        );
    }));
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::Saved);
    assert_eq!(
        text_of(&vault_files(&vault, A), &format!("riot-client-data/{MAIN}")),
        main_file(A, "late")
    );
}

#[test]
fn a_session_that_appears_after_a_not_kept_state_stops_when_it_is_not_of_the_active_account() {
    for (file, expected) in [
        (main_file(C, "x"), SwitchError::LiveSessionOfOtherAccount),
        (
            main_file_no_owner("x"),
            SwitchError::LiveSessionOwnerUnknown,
        ),
    ] {
        let (sim, vault) = world_with(|sim| {
            sim.state.set(SessionState {
                kind: SessionKind::Authenticated,
                persist_login: false,
            });
            sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
        });
        *sim.on_quit.borrow_mut() = Some(Box::new(move |sim| {
            sim.put(SaveRoot::RiotClientData, MAIN, file.as_bytes());
        }));
        let before = vault_bytes(&vault);
        assert_eq!(run(&sim, &vault, NAME_B), Err(expected));
        assert!(!sim.changed_a_file());
        assert_eq!(vault_bytes(&vault), before);
    }
}

#[test]
fn a_session_that_appears_with_no_active_account_and_no_consent_stops_before_any_write() {
    let (sim, vault) = world_with(|sim| {
        sim.state.set(state(SessionKind::NeedsCredentials));
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    });
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(
            SaveRoot::RiotClientData,
            MAIN,
            main_file(A, "late").as_bytes(),
        );
    }));
    let before = vault_bytes(&vault);
    let error = run(&sim, &vault, NAME_B).expect_err("stop");
    assert_eq!(error, SwitchError::SessionFileChanged);
    assert_eq!(
        error.to_string(),
        "The session file changed during the switch. Riot Client is closed. No file changed."
    );
    assert!(!sim.changed_a_file());
    assert!(!sim.has_event("vault-write"));
    assert!(!sim.has_event("start"));
    assert_eq!(vault_bytes(&vault), before);
    assert_eq!(live_main(&sim), main_file(A, "late"));
}

#[test]
fn a_forced_stop_accepts_only_a_named_owner_for_the_save() {
    let (sim, vault) = world();
    sim.quit_stops_client.set(false);
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(
            SaveRoot::RiotClientData,
            MAIN,
            main_file_no_owner("cut").as_bytes(),
        );
    }));
    let before = vault_bytes(&vault);
    assert_eq!(
        run(&sim, &vault, NAME_B),
        Err(SwitchError::LiveSessionOwnerUnknown)
    );
    assert!(!sim.stops.borrow().is_empty(), "the stop ran");
    assert!(!sim.changed_a_file());
    assert_eq!(vault_bytes(&vault), before, "the good record stays");
}

// ----------------------------------------------- the start, the games, S4

#[test]
fn a_start_that_cannot_be_found_stops_before_the_unlock() {
    let (sim, vault) = world();
    sim.check_error.set(Some(StartError { os_code: None }));
    assert_refused(&sim, &vault, SwitchError::ClientNotFound, 0);
    assert_eq!(
        SwitchError::ClientNotFound.to_string(),
        "The app cannot find Riot Client. Nothing changed."
    );
    assert!(sim.has_event("check-start"));
}

#[test]
fn a_game_in_the_list_at_the_start_of_the_close_sends_no_quit_and_no_stop() {
    let (sim, _vault) = world();
    sim.add_process(902, "League of Legends.exe");
    let deps = CloseDeps {
        config: &sim.config,
        lockfile: &*sim,
        processes: &*sim,
        api: &*sim,
        stopper: &*sim,
        clock: &*sim,
    };
    assert_eq!(close::close_clients(&deps), Err(CloseError::GameOpen));
    assert_eq!(sim.quits.get(), 0);
    assert!(sim.stops.borrow().is_empty());
}

#[test]
fn a_game_that_opens_during_the_close_stops_the_forced_stop() {
    let (sim, vault) = world();
    sim.quit_stops_client.set(false);
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.add_process(902, "VALORANT-Win64-Shipping.exe");
    }));
    let files = sim.snapshot();
    let error = run(&sim, &vault, NAME_B).expect_err("stop");
    assert_eq!(error, SwitchError::GameOpenedDuringClose);
    assert!(error.to_string().contains("partly closed"), "{error}");
    assert!(error.to_string().contains("No file changed."), "{error}");
    assert!(sim.stops.borrow().is_empty(), "no forced stop");
    assert!(!sim.changed_a_file());
    assert_eq!(sim.snapshot(), files);
}

#[test]
fn a_game_that_opens_before_a_clean_exit_stops_the_switch() {
    let (sim, vault) = world();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.add_process(902, "League of Legends.exe");
    }));
    let before = vault_bytes(&vault);
    assert_eq!(
        run(&sim, &vault, NAME_B),
        Err(SwitchError::GameOpenedDuringClose)
    );
    assert!(sim.stops.borrow().is_empty(), "no forced stop");
    assert!(!sim.changed_a_file());
    assert_eq!(vault_bytes(&vault), before);
}

/// The switch stopped with `IdentityChanged` after the gesture. The hook of
/// the test changed the live state before, so the files are not compared.
fn assert_changed_nothing(sim: &Sim, vault: &TestVault) {
    let vault_before = vault_bytes(vault);
    assert_eq!(run(sim, vault, NAME_B), Err(SwitchError::IdentityChanged));
    assert_eq!(sim.quits.get(), 0, "no quit");
    assert!(sim.stops.borrow().is_empty(), "no stop");
    assert!(!sim.changed_a_file(), "no file change");
    assert!(!sim.has_event("vault-write") && !sim.has_event("start"));
    assert_eq!(vault_bytes(vault), vault_before);
    assert_eq!(sim.key_calls.get(), 1, "one gesture");
}

#[test]
fn an_account_that_changes_during_the_gesture_stops_the_switch() {
    // A different account is active after the gesture.
    let (sim, vault) = world();
    *sim.after_unlock.borrow_mut() = Some(Box::new(|sim| {
        *sim.puuid.borrow_mut() = B.to_owned();
    }));
    assert_refused(&sim, &vault, SwitchError::IdentityChanged, 1);
    assert_eq!(
        SwitchError::IdentityChanged.to_string(),
        "The account in Riot Client changed. Try again. Nothing changed."
    );
}

#[test]
fn a_sign_out_during_the_gesture_stops_the_switch() {
    let (sim, vault) = world();
    *sim.after_unlock.borrow_mut() = Some(Box::new(|sim| {
        sim.state.set(state(SessionKind::NeedsCredentials));
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    }));
    assert_changed_nothing(&sim, &vault);
}

#[test]
fn a_change_of_the_keep_state_during_the_gesture_stops_the_switch() {
    let (sim, vault) = world();
    *sim.after_unlock.borrow_mut() = Some(Box::new(|sim| {
        sim.state.set(SessionState {
            kind: SessionKind::Authenticated,
            persist_login: false,
        });
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    }));
    assert_changed_nothing(&sim, &vault);
}

#[test]
fn a_prompt_that_did_not_change_is_not_waited_for_a_second_time() {
    let (sim, vault) = world_with(|sim| sim.state.set(state(SessionKind::NeedsCredentials)));
    let at_unlock = Rc::new(std::cell::Cell::new(Duration::ZERO));
    let at_quit = Rc::new(std::cell::Cell::new(Duration::MAX));
    let (a, b) = (Rc::clone(&at_unlock), Rc::clone(&at_quit));
    *sim.after_unlock.borrow_mut() = Some(Box::new(move |sim| a.set(sim.sleeps_total())));
    *sim.on_quit.borrow_mut() = Some(Box::new(move |sim| b.set(sim.sleeps_total())));
    run(&sim, &vault, NAME_B).expect("switch");
    assert!(at_unlock.get() >= sim.config.dead_session_stable);
    assert_eq!(at_quit.get(), at_unlock.get(), "no second wait");
    assert_eq!(*sim.asked.borrow(), [Question::SessionDead], "asked once");
}

#[test]
fn the_error_after_a_close_that_could_not_read_the_list_says_possibly_closed() {
    let text = SwitchError::ProcessesDuringClose(super::process::ProcessError { os_code: None })
        .to_string();
    assert!(text.contains("Riot Client is possibly closed."), "{text}");
    assert!(!text.contains("can be closed"));
}

#[test]
fn the_account_comes_from_the_file_when_riot_client_does_not_run() {
    let (sim, vault) = world();
    sim.stop_client();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::Saved);
    assert_eq!(sim.quits.get(), 0, "no client, no quit");
    assert_eq!(
        text_of(&vault_files(&vault, A), &format!("riot-client-data/{MAIN}")),
        main_file(A, "live-a")
    );
    expect_live_of_b(&sim);
}

#[test]
fn a_session_file_without_a_named_account_stops_before_the_close() {
    let (sim, vault) = world();
    sim.stop_client();
    sim.put(
        SaveRoot::RiotClientData,
        MAIN,
        main_file_no_owner("x").as_bytes(),
    );
    assert_refused(
        &sim,
        &vault,
        SwitchError::Identity(IdentityError::Unknown),
        0,
    );
}

#[test]
fn tokens_of_two_accounts_in_the_file_stop_before_the_close() {
    let (sim, vault) = world();
    sim.stop_client();
    let both = format!("{}{}", main_file(A, "x"), main_file(C, "y"));
    sim.put(SaveRoot::RiotClientData, MAIN, both.as_bytes());
    assert_refused(
        &sim,
        &vault,
        SwitchError::Identity(IdentityError::Unknown),
        0,
    );
}

#[test]
fn no_session_in_the_file_gives_no_active_account() {
    let (sim, vault) = world();
    sim.stop_client();
    sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    let before = vault_bytes(&vault);
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::NoActiveAccount);
    assert_eq!(vault_bytes(&vault), before);
}

#[test]
fn an_active_account_that_is_not_in_the_vault_closes_nothing() {
    let (sim, vault) = world();
    *sim.puuid.borrow_mut() = C.to_owned();
    assert_refused(&sim, &vault, SwitchError::ActiveNotInVault, 1);
}

#[test]
fn an_api_failure_of_the_identity_closes_nothing() {
    let (sim, vault) = world();
    *sim.lockfile.borrow_mut() = Some("broken".to_owned());
    let error = run(&sim, &vault, NAME_B).expect_err("damaged lockfile");
    assert!(matches!(
        error,
        SwitchError::Identity(IdentityError::LockfileDamaged(_))
    ));
    assert_eq!(sim.key_calls.get(), 0);
    assert_eq!(sim.quits.get(), 0);
    assert!(!sim.changed_a_file());
}

// ----------------------------------------------------------- damaged record

fn damaged_world(files: Files) -> (Rc<Sim>, TestVault) {
    damaged_world_with(files, |_| {})
}

fn damaged_world_with(
    files: Files,
    configure: impl FnOnce(&mut RiotConfig),
) -> (Rc<Sim>, TestVault) {
    let mut sim = Sim::new(A, B);
    put_live_of_a(&sim);
    configure(&mut sim.config);
    let sim = Rc::new(sim);
    let vault = build_vault(
        &sim,
        vec![(NAME_A, A, record(A, "old-a", false)), (NAME_B, B, files)],
    );
    (sim, vault)
}

fn good_b() -> Files {
    record(B, "b", false)
}

#[test]
fn each_kind_of_a_damaged_record_changes_no_live_file_and_closes_nothing() {
    let with = |extra: (&str, &[u8])| {
        let mut files = good_b();
        files.push((extra.0.to_owned(), extra.1.to_vec()));
        files
    };
    let main_path = format!("riot-client-data/{MAIN}");
    let without_main: Files = good_b()
        .into_iter()
        .filter(|(p, _)| *p != main_path)
        .collect();
    let replaced = |bytes: String| -> Files {
        good_b()
            .into_iter()
            .map(|(p, b)| {
                if p == main_path {
                    (p, bytes.clone().into_bytes())
                } else {
                    (p, b)
                }
            })
            .collect()
    };
    let cases: Vec<(&str, Files, RecordError)> = vec![
        (
            "a path with a parent part",
            with(("riot-client-data/../x.dat", b"x")),
            RecordError::BadPath,
        ),
        (
            "a path with a backslash",
            with(("riot-client-data/a\\b.dat", b"x")),
            RecordError::BadPath,
        ),
        (
            "a drive letter",
            with(("riot-client-data/C:/x.dat", b"x")),
            RecordError::BadPath,
        ),
        (
            "an unknown root",
            with(("other-root/x.dat", b"x")),
            RecordError::BadPath,
        ),
        ("no root", with(("x.dat", b"x")), RecordError::BadPath),
        (
            "a name that ends with a dot",
            with(("riot-client-data/x.dat.", b"x")),
            RecordError::BadPath,
        ),
        (
            "a part that ends with a space",
            with(("riot-client-data/dir /x.dat", b"x")),
            RecordError::BadPath,
        ),
        (
            "another file in the LoL root",
            with(("lol-data/other.yaml", b"x")),
            RecordError::BadPath,
        ),
        (
            "the same path twice",
            with(("riot-client-data/Sessions/extra.dat", b"x")),
            RecordError::Duplicate,
        ),
        (
            "the same path in other case",
            with(("riot-client-data/SESSIONS/Extra.dat", b"x")),
            RecordError::Duplicate,
        ),
        (
            "a lockfile",
            with(("riot-client-data/lockfile", b"x")),
            RecordError::Lockfile,
        ),
        (
            "a lockfile in a folder, in other case",
            with(("riot-client-data/Sessions/LockFile", b"x")),
            RecordError::Lockfile,
        ),
        ("no session file", without_main, RecordError::NoSessionFile),
        (
            "a session file without a session",
            replaced(NO_SESSION.to_owned()),
            RecordError::NoSession,
        ),
        (
            "a session of another account",
            replaced(main_file(C, "x")),
            RecordError::OtherAccount,
        ),
    ];
    for (what, files, kind) in cases {
        let (sim, vault) = damaged_world(files);
        assert_refused(&sim, &vault, SwitchError::Record(kind), 1);
        eprintln!("ok: {what}");
    }
}

#[test]
fn a_record_with_too_many_files_or_too_much_data_changes_nothing() {
    let (sim, vault) = damaged_world_with(good_b(), |config| config.max_files = 2);
    assert_refused(
        &sim,
        &vault,
        SwitchError::Record(RecordError::TooManyFiles),
        1,
    );
    let (sim, vault) = damaged_world_with(good_b(), |config| config.max_total_bytes = 100);
    let error = run(&sim, &vault, NAME_B).expect_err("too large");
    assert!(matches!(
        error,
        SwitchError::Record(RecordError::TooLarge) | SwitchError::Files(FilesError::TooLarge)
    ));
    assert_eq!(sim.quits.get(), 0);
    assert!(!sim.changed_a_file());
}

#[test]
fn a_record_with_a_wrong_puuid_is_damaged() {
    let puuid = Puuid::parse(A).expect("puuid");
    let files: Vec<SessionFile> = Vec::new();
    assert_eq!(
        restore::examine_files(&files, &puuid, &RiotConfig::default()),
        Err(RecordError::NoSessionFile)
    );
    let session = Session {
        puuid: "bad value".to_owned(),
        files: Vec::new(),
        saved_at: 0,
    };
    assert_eq!(
        restore::examine_record(&session, &RiotConfig::default()),
        Err(RecordError::BadPuuid)
    );
}

// ----------------------------------------------------------------- the close

#[test]
fn a_client_that_ignores_the_quit_is_stopped_by_force() {
    let (sim, vault) = world();
    sim.quit_stops_client.set(false);
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert!(outcome.forced_stop);
    // The stop got the pid and the name from the list.
    assert_eq!(
        *sim.stops.borrow(),
        [
            (1234, "Riot Client.exe".to_owned()),
            (1300, "RiotClientServices.exe".to_owned())
        ]
    );
}

#[test]
fn a_failed_quit_leads_to_the_wait_and_then_to_the_forced_stop() {
    for kind in [
        ApiErrorKind::Closed,
        ApiErrorKind::Timeout,
        ApiErrorKind::Status,
        ApiErrorKind::Other,
    ] {
        let (sim, vault) = world();
        sim.quit_stops_client.set(false);
        sim.quit_error.set(Some(api_error(ApiCall::Quit, kind)));
        let outcome = run(&sim, &vault, NAME_B).expect("switch");
        assert!(outcome.forced_stop, "{kind:?}");
        assert_eq!(sim.quits.get(), 1);
        assert!(
            sim.sleeps_total() >= sim.config.exit_wait,
            "the wait came first"
        );
    }
}

#[test]
fn a_client_that_stays_after_four_rounds_stops_the_switch_with_no_restore() {
    let (sim, vault) = world();
    sim.quit_stops_client.set(false);
    sim.stop_works.set(false);
    let before = vault_bytes(&vault);
    let files = sim.snapshot();
    assert_eq!(run(&sim, &vault, NAME_B), Err(SwitchError::ClientStillRuns));
    assert_eq!(sim.stops.borrow().len(), 8, "four rounds, two processes");
    assert!(!sim.changed_a_file());
    assert!(!sim.has_event("start"));
    assert_eq!(vault_bytes(&vault), before);
    assert_eq!(sim.snapshot(), files);
}

#[test]
fn the_number_of_rounds_is_data() {
    let (sim, vault) = world_with(|sim| {
        sim.config.stop_rounds = 2;
        sim.quit_stops_client.set(false);
        sim.stop_works.set(false);
    });
    assert_eq!(run(&sim, &vault, NAME_B), Err(SwitchError::ClientStillRuns));
    assert_eq!(sim.stops.borrow().len(), 4);
}

#[test]
fn no_quit_goes_out_when_riot_client_does_not_run() {
    let (sim, vault) = world();
    sim.stop_client();
    sim.add_process(901, "LeagueClient.exe");
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(sim.quits.get(), 0);
    assert!(outcome.forced_stop, "the LoL client is stopped by force");
    assert_eq!(*sim.stops.borrow(), [(901, "LeagueClient.exe".to_owned())]);
}

#[test]
fn vanguard_never_reaches_the_stop_also_when_it_is_in_the_client_list() {
    let (sim, vault) = world_with(|sim| {
        for name in ["vgc.exe", "VGTRAY", "vgc", "vgtray.exe"] {
            sim.config.client_processes.push(name.to_owned());
        }
        sim.add_process(50, "vgc.exe");
        sim.add_process(51, "VGTRAY.EXE");
        sim.quit_stops_client.set(false);
    });
    assert_eq!(run(&sim, &vault, NAME_B), Err(SwitchError::ClientStillRuns));
    let stopped: Vec<u32> = sim.stops.borrow().iter().map(|(pid, _)| *pid).collect();
    assert!(
        !stopped.contains(&50) && !stopped.contains(&51),
        "{stopped:?}"
    );
    assert!(stopped.contains(&1234), "the real clients are stopped");
}

#[test]
fn a_game_never_reaches_the_stop_also_when_it_is_in_the_client_list() {
    for clear_game_list in [false, true] {
        let (sim, _vault) = world_with(|sim| {
            sim.config
                .client_processes
                .push("VALORANT-Win64-Shipping.exe".to_owned());
            sim.config
                .client_processes
                .push("league of legends".to_owned());
            sim.config
                .client_processes
                .push("League of Legends.exe".to_owned());
            if clear_game_list {
                sim.config.game_processes.clear();
            }
            sim.add_process(60, "VALORANT-Win64-Shipping.exe");
            sim.add_process(61, "League of Legends.exe");
            sim.quit_stops_client.set(false);
        });
        let result = close::close_clients(&CloseDeps {
            config: &sim.config,
            lockfile: &*sim,
            processes: &*sim,
            api: &*sim,
            stopper: &*sim,
            clock: &*sim,
        });
        // A game in the list stops the close at once. With the game list
        // cleared (only the guard of the names is left), the stop skips the
        // names and the clients stay.
        let expected = if clear_game_list {
            CloseError::StillRuns
        } else {
            CloseError::GameOpen
        };
        assert_eq!(result, Err(expected));
        let stopped: Vec<u32> = sim.stops.borrow().iter().map(|(pid, _)| *pid).collect();
        assert!(
            !stopped.contains(&60) && !stopped.contains(&61),
            "{stopped:?}"
        );
    }
}

#[test]
fn the_guard_knows_the_names_with_and_without_exe_in_any_case() {
    let config = RiotConfig::default();
    for name in [
        "vgc",
        "VGC.EXE",
        "vgtray.exe",
        "VgTray",
        "League of Legends.exe",
        "league of legends",
        "valorant-win64-shipping.EXE",
    ] {
        assert!(close::is_protected(name, &config), "{name}");
    }
    for name in [
        "Riot Client.exe",
        "LeagueClient.exe",
        "vgcx.exe",
        "notepad.exe",
    ] {
        assert!(!close::is_protected(name, &config), "{name}");
    }
}

// --------------------------------------------------------------- after close

#[test]
fn a_newer_live_session_of_the_active_account_replaces_its_record() {
    let (sim, vault) = world();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(
            SaveRoot::RiotClientData,
            MAIN,
            main_file(A, "newest").as_bytes(),
        );
    }));
    run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(
        text_of(&vault_files(&vault, A), &format!("riot-client-data/{MAIN}")),
        main_file(A, "newest")
    );
}

#[test]
fn a_live_file_without_a_session_does_not_overwrite_the_good_record() {
    let (sim, vault) = world();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    }));
    let before = vault_bytes(&vault);
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::FileHadNoSession);
    assert_eq!(vault_bytes(&vault), before, "the vault is not written");
    assert_eq!(vault_files(&vault, A), record(A, "old-a", false));
    expect_live_of_b(&sim);
}

#[test]
fn a_live_file_that_is_gone_does_not_overwrite_the_good_record() {
    let (sim, vault) = world();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.remove_main();
    }));
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::FileHadNoSession);
    assert_eq!(vault_files(&vault, A), record(A, "old-a", false));
}

#[test]
fn a_live_session_of_another_account_stops_before_any_write() {
    let (sim, vault) = world();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(SaveRoot::RiotClientData, MAIN, main_file(C, "x").as_bytes());
    }));
    let vault_before = vault_bytes(&vault);
    let error = run(&sim, &vault, NAME_B).expect_err("other account");
    assert_eq!(error, SwitchError::LiveSessionOfOtherAccount);
    assert_no_secret(&format!("{error:?} {error}"));
    assert!(!sim.changed_a_file());
    assert!(!sim.has_event("vault-write"));
    assert_eq!(vault_bytes(&vault), vault_before);
    assert_eq!(live_main(&sim), main_file(C, "x"), "the live files stay");
}

#[test]
fn an_older_form_without_a_named_account_is_good_only_when_riot_client_kept_it() {
    let (sim, vault) = world();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(
            SaveRoot::RiotClientData,
            MAIN,
            main_file_no_owner("old-form").as_bytes(),
        );
    }));
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::Saved);
    // The API said not kept, and the file named the account before the close.
    let (sim, vault) = world_with(|sim| {
        sim.state.set(SessionState {
            kind: SessionKind::Authenticated,
            persist_login: false,
        });
    });
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(
            SaveRoot::RiotClientData,
            MAIN,
            main_file_no_owner("old-form").as_bytes(),
        );
    }));
    assert_eq!(
        run(&sim, &vault, NAME_B),
        Err(SwitchError::LiveSessionOwnerUnknown)
    );
    assert!(!sim.changed_a_file());
}

#[test]
fn the_selected_account_that_is_the_active_account_gets_the_new_copy() {
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [(SessionKind::Authenticated, A.to_owned())].into();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(
            SaveRoot::RiotClientData,
            MAIN,
            main_file(A, "newest").as_bytes(),
        );
    }));
    let outcome = run(&sim, &vault, NAME_A).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::SignedIn);
    assert_eq!(outcome.outgoing, OutgoingSave::Saved);
    assert_eq!(live_main(&sim), main_file(A, "newest"), "the new copy");
    assert_eq!(
        text_of(&vault_files(&vault, A), &format!("riot-client-data/{MAIN}")),
        main_file(A, "newest")
    );
    // The files of the live copy that the record did not hold are in place.
    assert!(
        sim.file(SaveRoot::RiotClientData, "Sessions/a-only.dat")
            .is_some()
    );
}

#[test]
fn the_selected_account_that_is_active_with_no_new_session_restores_the_old_copy() {
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [(SessionKind::Authenticated, A.to_owned())].into();
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(SaveRoot::RiotClientData, MAIN, NO_SESSION.as_bytes());
    }));
    let outcome = run(&sim, &vault, NAME_A).expect("switch");
    assert_eq!(outcome.outgoing, OutgoingSave::FileHadNoSession);
    assert_eq!(live_main(&sim), main_file(A, "old-a"));
}

#[test]
fn a_failed_vault_write_stops_before_the_first_live_change() {
    let (sim, vault) = world();
    sim.fail_vault_write.set(true);
    let before = vault_bytes(&vault);
    let files = sim.snapshot();
    let error = run(&sim, &vault, NAME_B).expect_err("vault write");
    assert!(matches!(error, SwitchError::VaultWrite(_)));
    assert!(error.to_string().contains("No file changed"));
    assert!(!sim.changed_a_file());
    assert!(!sim.has_event("start"));
    assert_eq!(vault_bytes(&vault), before);
    assert_eq!(sim.snapshot(), files);
}

#[test]
fn live_files_that_cannot_be_read_after_the_close_stop_before_any_write() {
    let (sim, vault) = world_with(|sim| {
        sim.config.max_total_bytes = 5000;
    });
    // The record is small. The live file is too large after the close.
    *sim.on_quit.borrow_mut() = Some(Box::new(|sim| {
        sim.put(SaveRoot::RiotClientData, "Sessions/big.dat", &vec![0; 6000]);
    }));
    let error = run(&sim, &vault, NAME_B).expect_err("too large");
    assert!(matches!(error, SwitchError::Files(FilesError::TooLarge)));
    assert!(!sim.changed_a_file());
}

// ------------------------------------------------------------------ rollback

#[test]
fn a_failed_write_at_each_position_puts_all_kept_files_back() {
    let writes = record(B, "b", true).len();
    for position in 1..=writes {
        let (sim, vault) = world();
        sim.fail_write_at.set(Some(position));
        let files = sim.snapshot();
        let error = run(&sim, &vault, NAME_B).expect_err("write fails");
        assert_eq!(
            error,
            SwitchError::Restore(RestoreError {
                cause: FileError {
                    kind: FileErrorKind::Other,
                    os_code: Some(5)
                },
                rollback: Rollback::Done
            }),
            "position {position}"
        );
        assert_eq!(sim.snapshot(), files, "all kept files are back, {position}");
        assert!(!sim.has_event("start"));
        // The vault holds the new session of the outgoing account.
        assert_eq!(
            text_of(&vault_files(&vault, A), &format!("riot-client-data/{MAIN}")),
            main_file(A, "live-a"),
            "position {position}"
        );
        assert_no_secret(&format!("{error:?} {error}"));
    }
}

#[test]
fn a_failed_remove_at_each_position_puts_the_removed_files_back() {
    let live = 4;
    for position in 1..=live {
        let (sim, vault) = world();
        sim.fail_remove_at.set(Some(position));
        let files = sim.snapshot();
        let error = run(&sim, &vault, NAME_B).expect_err("remove fails");
        let expected = if position == 1 {
            Rollback::NotNeeded
        } else {
            Rollback::Done
        };
        assert!(
            matches!(error, SwitchError::Restore(RestoreError { rollback, .. }) if rollback == expected),
            "position {position}: {error:?}"
        );
        assert_eq!(sim.snapshot(), files, "position {position}");
    }
}

#[test]
fn a_failed_rollback_is_reported_as_failed() {
    let (sim, vault) = world();
    sim.fail_writes_from.set(Some(2));
    let files = sim.snapshot();
    let error = run(&sim, &vault, NAME_B).expect_err("write fails");
    let SwitchError::Restore(restore_error) = error else {
        panic!("{error:?}");
    };
    assert_eq!(restore_error.rollback, Rollback::Failed);
    assert!(error.to_string().contains("by hand"), "{error}");
    assert_ne!(sim.snapshot(), files);
    assert_no_secret(&format!("{error:?} {error}"));
}

#[test]
fn a_locked_file_is_tried_again_a_small_number_of_times() {
    let (sim, vault) = world();
    sim.locked_writes.set(3);
    run(&sim, &vault, NAME_B).expect("switch");
    expect_live_of_b(&sim);
    assert!(sim.sleeps_total() >= sim.config.retry_pause * 3);

    // More locks than tries: the restore fails and the rollback works.
    let (sim, vault) = world();
    sim.locked_writes.set(sim.config.write_retries + 1);
    let files = sim.snapshot();
    let error = run(&sim, &vault, NAME_B).expect_err("locked");
    assert!(matches!(
        error,
        SwitchError::Restore(RestoreError {
            cause: FileError {
                kind: FileErrorKind::Locked,
                ..
            },
            rollback: Rollback::Done
        })
    ));
    assert_eq!(sim.snapshot(), files);
}

// ------------------------------------------------------------------- result

#[test]
fn a_different_account_after_the_start_is_an_outcome() {
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [(SessionKind::Authenticated, C.to_owned())].into();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::OtherAccount);
}

#[test]
fn a_sign_in_prompt_that_stays_is_a_dead_session() {
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [(SessionKind::NeedsCredentials, String::new())].into();
    let before_sleep = sim.sleeps_total();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::DeadSession);
    let waited = sim.sleeps_total() - before_sleep;
    assert!(waited >= sim.config.dead_session_stable);
    assert!(waited < sim.config.result_wait, "{waited:?}");
    // The second factor counts the same.
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [(SessionKind::NeedsMultifactor, String::new())].into();
    assert_eq!(
        run(&sim, &vault, NAME_B).expect("switch").sign_in,
        SignInResult::DeadSession
    );
}

#[test]
fn a_dead_session_calls_expired_with_the_selected_record_at_the_end() {
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [(SessionKind::NeedsCredentials, String::new())].into();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::DeadSession);
    let id_of_b = vault
        .read_index()
        .expect("index")
        .into_iter()
        .find(|row| row.name == NAME_B)
        .expect("row")
        .id;
    assert_eq!(*sim.expired.borrow(), [(id_of_b, B.to_owned())]);
    // The callback comes last. The vault is not unlocked after the start.
    let events = sim.events();
    assert_eq!(events.last().map(String::as_str), Some("expired"));
    let start = events.iter().position(|e| e == "start").expect("start");
    let last_unlock = events.iter().rposition(|e| e == "unlock").expect("unlock");
    assert!(last_unlock < start);
    // Another result does not call it.
    let (sim, vault) = world();
    run(&sim, &vault, NAME_B).expect("switch");
    assert!(sim.expired.borrow().is_empty());
}

#[test]
fn a_short_sign_in_prompt_that_becomes_authenticated_is_a_success() {
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [
        (SessionKind::NeedsCredentials, String::new()),
        (SessionKind::NeedsCredentials, String::new()),
        (SessionKind::NeedsMultifactor, String::new()),
        (SessionKind::Authenticated, B.to_owned()),
    ]
    .into();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::SignedIn);
}

#[test]
fn a_prompt_that_is_broken_by_another_state_starts_the_time_again() {
    let (sim, vault) = world();
    let mut script = Vec::new();
    // 8 looks of 0.5 seconds are 4 seconds: shorter than the stable time.
    for _ in 0..3 {
        for _ in 0..8 {
            script.push((SessionKind::NeedsCredentials, String::new()));
        }
        script.push((SessionKind::Other, String::new()));
    }
    script.push((SessionKind::Authenticated, B.to_owned()));
    *sim.signin.borrow_mut() = script.into();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::SignedIn);
}

#[test]
fn no_answer_in_time_is_not_known() {
    let (sim, vault) = world();
    *sim.signin.borrow_mut() = [(SessionKind::Other, String::new())].into();
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::NotKnown);
    assert!(sim.sleeps_total() >= sim.config.result_wait);
}

#[test]
fn a_lockfile_that_is_missing_at_the_start_is_not_an_error() {
    let (sim, vault) = world();
    sim.lockfile_delay.set(5);
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::SignedIn);
}

#[test]
fn an_old_lockfile_at_the_start_is_not_an_error() {
    // The lockfile of the old client stays for some looks. Its process is gone.
    let (sim, vault) = world();
    sim.lockfile_delay.set(5);
    *sim.stale_lockfile.borrow_mut() = Some(super::switch_fakes::LOCKFILE.to_owned());
    let outcome = run(&sim, &vault, NAME_B).expect("switch");
    assert_eq!(outcome.sign_in, SignInResult::SignedIn);
}

#[test]
fn a_start_that_fails_tells_that_the_session_is_restored() {
    let (sim, vault) = world();
    sim.start_error.set(Some(StartError { os_code: Some(2) }));
    let error = run(&sim, &vault, NAME_B).expect_err("start");
    assert!(matches!(error, SwitchError::Start(_)));
    assert!(error.to_string().contains("restored"));
    expect_live_of_b(&sim);
}

// -------------------------------------------------------------------- others

#[test]
fn a_cancelled_unlock_closes_nothing_and_says_that_nothing_changed() {
    let (sim, vault) = world();
    sim.key_error.set(Some(KeySourceError::Cancelled));
    assert_refused(&sim, &vault, SwitchError::Cancelled, 1);
    assert!(
        SwitchError::Cancelled
            .to_string()
            .contains("Nothing changed.")
    );
}

#[test]
fn another_unlock_failure_is_a_vault_error_and_closes_nothing() {
    let (sim, vault) = world();
    sim.key_error.set(Some(KeySourceError::Unavailable));
    assert_refused(
        &sim,
        &vault,
        SwitchError::Vault(VaultError::HelloUnavailable),
        1,
    );
}

#[test]
fn the_process_list_that_fails_closes_nothing() {
    // The fake process list does not fail. Check the text of the error.
    let error = SwitchError::Processes(super::process::ProcessError { os_code: Some(5) });
    assert!(error.to_string().contains("Nothing changed"));
}

#[test]
fn a_process_list_that_fails_after_the_quit_does_not_say_nothing_changed() {
    let (sim, vault) = world();
    sim.list_fails_after_quit.set(true);
    let files_before = sim.snapshot();
    let error = run(&sim, &vault, NAME_B).expect_err("refused");
    assert_eq!(
        error,
        SwitchError::ProcessesDuringClose(super::process::ProcessError { os_code: Some(5) })
    );
    let text = error.to_string();
    assert!(text.contains("Riot Client is possibly closed."), "{text}");
    assert!(text.contains("No file changed."), "{text}");
    assert!(!text.contains("Nothing changed."), "{text}");
    assert_eq!(sim.quits.get(), 1, "the quit went out");
    assert!(!sim.changed_a_file());
    assert!(!sim.has_event("vault-write"));
    assert!(!sim.has_event("start"));
    assert_eq!(sim.snapshot(), files_before);
    assert_no_secret(&format!("{error:?} {error}"));
}

#[test]
fn no_error_and_no_outcome_shows_a_secret() {
    let file_error = FileError {
        kind: FileErrorKind::Locked,
        os_code: Some(32),
    };
    let errors = vec![
        SwitchError::Vault(VaultError::Damaged),
        SwitchError::UnknownAccount,
        SwitchError::Cancelled,
        SwitchError::Declined,
        SwitchError::WaitCancelled,
        SwitchError::GameStillOpen,
        SwitchError::GameOpened,
        SwitchError::PhaseChanged,
        SwitchError::Processes(super::process::ProcessError { os_code: Some(5) }),
        SwitchError::ProcessesDuringClose(super::process::ProcessError { os_code: Some(5) }),
        SwitchError::Identity(IdentityError::Unknown),
        SwitchError::Identity(IdentityError::SessionOfOtherAccount),
        SwitchError::Identity(IdentityError::SessionOwnerUnknown),
        SwitchError::IdentityChanged,
        SwitchError::ClientNotFound,
        SwitchError::SessionFileChanged,
        SwitchError::GameOpenedDuringClose,
        SwitchError::Identity(IdentityError::Files(FilesError::TooLarge)),
        SwitchError::ActiveNotInVault,
        SwitchError::Record(RecordError::OtherAccount),
        SwitchError::ClientStillRuns,
        SwitchError::Files(FilesError::BadPath),
        SwitchError::LiveSessionOfOtherAccount,
        SwitchError::LiveSessionOwnerUnknown,
        SwitchError::RecordAfterClose(RecordError::Duplicate),
        SwitchError::VaultWrite(VaultError::Random),
        SwitchError::Restore(RestoreError {
            cause: file_error,
            rollback: Rollback::NotNeeded,
        }),
        SwitchError::Restore(RestoreError {
            cause: file_error,
            rollback: Rollback::Done,
        }),
        SwitchError::Restore(RestoreError {
            cause: file_error,
            rollback: Rollback::Failed,
        }),
        SwitchError::Start(StartError { os_code: None }),
    ];
    for error in errors {
        let text = format!("{error:?} {error}");
        assert_no_secret(&text);
        // Each message is short.
        assert!(
            error
                .to_string()
                .split(". ")
                .all(|s| s.split(' ').count() <= 25)
        );
    }
    for result in [
        SignInResult::SignedIn,
        SignInResult::OtherAccount,
        SignInResult::DeadSession,
        SignInResult::NotKnown,
    ] {
        let outcome = SwitchOutcome {
            sign_in: result,
            outgoing: OutgoingSave::Saved,
            forced_stop: false,
        };
        assert_no_secret(&format!("{outcome:?}"));
    }
}

#[test]
fn the_active_account_shows_no_value_in_debug() {
    let active = super::identity::Active {
        puuid: Puuid::parse(A).expect("puuid"),
        keeps: super::identity::Keeps::No,
    };
    assert_no_secret(&format!("{active:?}"));
}

#[test]
fn the_launch_arguments_come_from_the_config() {
    let config = RiotConfig {
        launch_lol: "--a".to_owned(),
        launch_patchline: "--b".to_owned(),
        ..RiotConfig::default()
    };
    assert_eq!(config.launch_args(Game::Lol), ["--a", "--b"]);
}
