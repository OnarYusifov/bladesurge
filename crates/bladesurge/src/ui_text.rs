//! All texts of the popup and of the tray icon. The list is in `DESIGN.md`,
//! section 8. No text holds session data.

use std::time::Duration;

use bladesurge_core::riot::launch::{Game, SignInResult};
use bladesurge_core::riot::prompts::Question;
use bladesurge_core::riot::switch::{OutgoingSave, SwitchError, SwitchOutcome, SwitchStep};
use bladesurge_core::vault::VaultError;

use crate::popup_model::{Action, Screen, SwitchEnd};
use crate::switch_parts::RunError;

pub const QUIT: &str = "Quit";
pub const OPEN: &str = "Open Bladesurge";
pub const WAITS: &str = "Bladesurge waits";
/// The text before the first step, while the switch looks at the processes.
const CHECKS: &str = "Bladesurge checks Riot Client";

/// The number of the steps in the footer.
pub const STEP_COUNT: usize = 4;

/// One button of a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub label: &'static str,
    pub action: Action,
}

const fn button(label: &'static str, action: Action) -> Button {
    Button { label, action }
}

const CANCEL: Button = button("Cancel", Action::Cancel);
const CLOSE: Button = button("Close", Action::Close);
const TRY_AGAIN: Button = button("Try again", Action::TryAgain);

/// A question, a wait or a problem. The first button is the main action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub title: String,
    pub text: String,
    pub actions: Vec<Button>,
    /// The title gets the red alert icon.
    pub is_problem: bool,
}

impl Message {
    fn new(title: impl Into<String>, text: impl Into<String>, actions: &[Button]) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            actions: actions.to_vec(),
            is_problem: false,
        }
    }

    fn problem(title: impl Into<String>, text: impl Into<String>, actions: &[Button]) -> Self {
        Self {
            is_problem: true,
            ..Self::new(title, text, actions)
        }
    }
}

/// The name of a game.
pub fn game_name(game: Game) -> &'static str {
    match game {
        Game::Lol => "League of Legends",
        Game::Valorant => "VALORANT",
    }
}

/// The text of a game button when its icon is missing.
pub fn game_short_name(game: Game) -> &'static str {
    match game {
        Game::Lol => "LoL",
        Game::Valorant => "VAL",
    }
}

/// The text of a step. `None` is the time before the first step.
pub fn step(step: Option<SwitchStep>) -> &'static str {
    match step {
        None => CHECKS,
        Some(SwitchStep::UnlockPrompt) => "Use your Windows Hello gesture",
        Some(SwitchStep::ClosingClient) => "Riot Client closes",
        Some(SwitchStep::RestoringSession) => "Bladesurge restores the session",
        Some(SwitchStep::WaitingForSignIn) => "Riot Client signs in",
    }
}

/// How many segments of the footer are on.
pub fn step_number(step: Option<SwitchStep>) -> usize {
    match step {
        None => 0,
        Some(SwitchStep::UnlockPrompt) => 1,
        Some(SwitchStep::ClosingClient) => 2,
        Some(SwitchStep::RestoringSession) => 3,
        Some(SwitchStep::WaitingForSignIn) => STEP_COUNT,
    }
}

/// The text of a good result.
pub fn done(game: Game) -> String {
    format!("{} is ready. Press Play.", game_name(game))
}

/// The time that is left, for example `2:41`.
pub fn time_left(left: Duration) -> String {
    let seconds = left.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The tooltip of the tray icon.
pub fn tooltip(app_name: &str, screen: &Screen) -> String {
    let (target, text) = match screen {
        Screen::List | Screen::Done(_) => return app_name.to_owned(),
        Screen::Running(target, now) => (target, step(*now).to_owned()),
        Screen::Waiting(target, _) => (target, WAITS.to_owned()),
        Screen::Asking(target, now) => (target, question(*now).title),
        Screen::Problem(target, end) => (target, problem(end, &target.account).title),
    };
    format!("{}: {text}", target.account)
}

pub fn no_accounts() -> Message {
    Message::new(
        "No accounts",
        "Sign in to Riot Client with “Stay signed in”. Then add the account.",
        &[button(QUIT, Action::Quit)],
    )
}

/// The vault file cannot be read when the popup opens. No switch ran, so there
/// is nothing to try again.
pub fn no_list(error: &VaultError) -> Message {
    Message::problem(
        "The accounts cannot be read",
        format!("{error} No session changed."),
        &[CLOSE],
    )
}

pub fn game_open() -> Message {
    Message::new(
        "A game is open",
        "Close the game. The switch continues after that.",
        &[CANCEL],
    )
}

pub fn question(question: Question) -> Message {
    match question {
        Question::MatchOpen => Message::new(
            "A champion select or a match is open",
            "Close it and switch? The active account can get a penalty.",
            &[button("Close and switch", Action::Confirm), CANCEL],
        ),
        Question::SessionNotKept => Message::new(
            "The active account does not stay signed in",
            "“Stay signed in” is off in Riot Client. The switch does not save this session.",
            &[button("Switch", Action::Confirm), CANCEL],
        ),
        Question::SessionDead => Message::new(
            "Riot Client asks for a sign-in",
            "The switch removes the session in its file and does not save it.",
            &[button("Switch", Action::Confirm), CANCEL],
        ),
    }
}

/// Tell if the user stopped the switch. The popup then shows no problem.
pub fn is_quiet_end(end: &SwitchEnd) -> bool {
    matches!(
        end,
        SwitchEnd::Failed(RunError::Switch(
            SwitchError::Declined | SwitchError::WaitCancelled
        ))
    )
}

/// Tell if the switch did all its work.
pub fn is_good_end(end: &SwitchEnd) -> bool {
    matches!(
        end,
        SwitchEnd::Finished(SwitchOutcome {
            sign_in: SignInResult::SignedIn,
            outgoing: OutgoingSave::NoActiveAccount
                | OutgoingSave::Saved
                | OutgoingSave::NotKept
                | OutgoingSave::DeadSession,
            ..
        })
    )
}

/// The title for a problem that has no row in `DESIGN.md`.
const STOPPED: &str = "The switch stopped";

/// The message for an end that is not good.
pub fn problem(end: &SwitchEnd, account: &str) -> Message {
    match end {
        SwitchEnd::Finished(outcome) => bad_result(outcome, account),
        SwitchEnd::Failed(RunError::Busy) => Message::problem(
            "Another switch or a save runs",
            "Wait until it ends. Then try again. Nothing changed.",
            &[TRY_AGAIN, CLOSE],
        ),
        SwitchEnd::Crashed => Message::problem(
            STOPPED,
            "Bladesurge had an internal error. Look at Riot Client. The vault holds the saved sessions.",
            &[CLOSE],
        ),
        SwitchEnd::Failed(RunError::Switch(error)) => switch_error(error),
        SwitchEnd::Failed(error) => Message::problem(STOPPED, error.to_string(), &[CLOSE]),
    }
}

fn switch_error(error: &SwitchError) -> Message {
    match error {
        SwitchError::Cancelled => Message::problem(
            "The unlock was cancelled",
            "Nothing changed.",
            &[TRY_AGAIN, CLOSE],
        ),
        SwitchError::ActiveNotInVault => Message::problem(
            "The active account is not saved",
            "A switch now loses its session. Add the account first.",
            &[CLOSE],
        ),
        SwitchError::ClientStillRuns => Message::problem(
            "Riot Client did not close",
            "Close Riot Client in Task Manager. Then try again.",
            &[TRY_AGAIN, CLOSE],
        ),
        // The text of the core tells the result of the rollback.
        SwitchError::Restore(_) => Message::problem(
            "The session is not restored",
            error.to_string(),
            &[TRY_AGAIN, CLOSE],
        ),
        SwitchError::Vault(
            VaultError::Decrypt | VaultError::Damaged | VaultError::UnsupportedMethod,
        ) => Message::problem(
            "The vault cannot be opened",
            "The vault file is damaged, or the vault key is not correct. No session changed.",
            &[TRY_AGAIN, CLOSE],
        ),
        SwitchError::Vault(VaultError::HelloUnavailable) => Message::problem(
            "Windows Hello is not available",
            "Set up Windows Hello in the Windows settings. Then try again.",
            &[button("Open settings", Action::OpenSettings), CLOSE],
        ),
        SwitchError::GameStillOpen
        | SwitchError::GameOpened
        | SwitchError::GameOpenedDuringClose
        | SwitchError::PhaseChanged
        | SwitchError::IdentityChanged => {
            Message::problem(STOPPED, error.to_string(), &[TRY_AGAIN, CLOSE])
        }
        other => Message::problem(STOPPED, other.to_string(), &[CLOSE]),
    }
}

/// The message for a switch that ran to the end with a result that is not
/// good.
fn bad_result(outcome: &SwitchOutcome, account: &str) -> Message {
    match outcome.sign_in {
        SignInResult::SignedIn => Message::problem(
            "The old account is not saved",
            format!(
                "Riot Client is signed in to {account}. The session file of the old account had no session. Its old record stays."
            ),
            &[CLOSE],
        ),
        SignInResult::OtherAccount => Message::problem(
            "A different account is signed in",
            format!("Riot Client did not sign in to {account}. Sign in to {account} again."),
            &[CLOSE],
        ),
        SignInResult::DeadSession => Message::problem(
            format!("The session of {account} is dead"),
            "Sign in to Riot Client with “Stay signed in”. Then save the account again.",
            &[CLOSE],
        ),
        SignInResult::NotKnown => Message::problem(
            "Riot Client does not answer",
            "The session is restored, but the result is not known. Look at Riot Client.",
            &[CLOSE],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popup_model::Target;
    use bladesurge_core::riot::files::{FileError, FileErrorKind, FilesError};
    use bladesurge_core::riot::identity::IdentityError;
    use bladesurge_core::riot::launch::StartError;
    use bladesurge_core::riot::process::ProcessError;
    use bladesurge_core::riot::restore::{RecordError, RestoreError, Rollback};

    fn failed(error: SwitchError) -> SwitchEnd {
        SwitchEnd::Failed(RunError::Switch(error))
    }

    fn finished(sign_in: SignInResult, outgoing: OutgoingSave) -> SwitchEnd {
        SwitchEnd::Finished(SwitchOutcome {
            sign_in,
            outgoing,
            forced_stop: false,
        })
    }

    #[test]
    fn each_problem_has_a_title_a_text_and_a_close_button() {
        let file = FileError {
            kind: FileErrorKind::Locked,
            os_code: None,
        };
        let restore = |rollback| {
            failed(SwitchError::Restore(RestoreError {
                cause: file,
                rollback,
            }))
        };
        let processes = ProcessError { os_code: None };
        for end in [
            restore(Rollback::NotNeeded),
            restore(Rollback::Done),
            restore(Rollback::Failed),
            failed(SwitchError::Processes(processes)),
            failed(SwitchError::ProcessesDuringClose(processes)),
            failed(SwitchError::Identity(IdentityError::Unknown)),
            failed(SwitchError::Record(RecordError::NoSession)),
            failed(SwitchError::RecordAfterClose(RecordError::NoSession)),
            failed(SwitchError::Files(FilesError::Source(file))),
            failed(SwitchError::VaultWrite(VaultError::Random)),
            failed(SwitchError::Start(StartError { os_code: None })),
            SwitchEnd::Failed(RunError::Busy),
            SwitchEnd::Crashed,
            SwitchEnd::Failed(RunError::NoLocalAppData),
            SwitchEnd::Failed(RunError::NoProgramData),
            failed(SwitchError::Cancelled),
            failed(SwitchError::UnknownAccount),
            failed(SwitchError::GameStillOpen),
            failed(SwitchError::GameOpened),
            failed(SwitchError::GameOpenedDuringClose),
            failed(SwitchError::PhaseChanged),
            failed(SwitchError::IdentityChanged),
            failed(SwitchError::ClientNotFound),
            failed(SwitchError::SessionFileChanged),
            failed(SwitchError::ActiveNotInVault),
            failed(SwitchError::ClientStillRuns),
            failed(SwitchError::LiveSessionOfOtherAccount),
            failed(SwitchError::LiveSessionOwnerUnknown),
            failed(SwitchError::Vault(VaultError::Decrypt)),
            failed(SwitchError::Vault(VaultError::KeyMissing)),
            failed(SwitchError::Vault(VaultError::HelloUnavailable)),
            finished(SignInResult::OtherAccount, OutgoingSave::Saved),
            finished(SignInResult::DeadSession, OutgoingSave::Saved),
            finished(SignInResult::NotKnown, OutgoingSave::Saved),
            finished(SignInResult::SignedIn, OutgoingSave::FileHadNoSession),
        ] {
            assert!(!is_good_end(&end) && !is_quiet_end(&end), "{end:?}");
            let message = problem(&end, "Smurf#TR");
            assert!(message.is_problem);
            assert!(!message.title.is_empty() && !message.title.ends_with('.'));
            assert!(message.text.ends_with('.'), "{end:?}");
            assert!((1..=2).contains(&message.actions.len()), "{end:?}");
            assert_eq!(message.actions.last(), Some(&CLOSE), "{end:?}");
        }
    }

    #[test]
    fn a_good_end_needs_the_sign_in_and_a_known_old_account() {
        for outgoing in [
            OutgoingSave::NoActiveAccount,
            OutgoingSave::Saved,
            OutgoingSave::NotKept,
            OutgoingSave::DeadSession,
        ] {
            assert!(is_good_end(&finished(SignInResult::SignedIn, outgoing)));
            assert!(!is_good_end(&finished(SignInResult::NotKnown, outgoing)));
        }
    }

    #[test]
    fn each_question_has_a_main_action_and_a_cancel() {
        for now in [
            Question::MatchOpen,
            Question::SessionNotKept,
            Question::SessionDead,
        ] {
            let message = question(now);
            assert_eq!(message.actions.len(), 2);
            assert_eq!(message.actions[0].action, Action::Confirm);
            assert_eq!(message.actions[1], CANCEL);
            assert!(!message.is_problem);
        }
    }

    #[test]
    fn the_time_has_two_digits_for_the_seconds() {
        assert_eq!(time_left(Duration::from_secs(161)), "2:41");
        assert_eq!(time_left(Duration::from_secs(5)), "0:05");
    }

    #[test]
    fn the_tooltip_tells_the_step() {
        let target = Target {
            account: "Smurf#TR".to_owned(),
            game: Game::Valorant,
        };
        assert_eq!(tooltip("Bladesurge", &Screen::List), "Bladesurge");
        let screen = Screen::Running(target, Some(SwitchStep::WaitingForSignIn));
        assert_eq!(
            tooltip("Bladesurge", &screen),
            "Smurf#TR: Riot Client signs in"
        );
    }

    #[test]
    fn the_result_tells_to_press_play() {
        assert_eq!(done(Game::Lol), "League of Legends is ready. Press Play.");
    }
}
