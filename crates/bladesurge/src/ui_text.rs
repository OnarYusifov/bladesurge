//! All texts of the popup and of the tray icon. The list is in `DESIGN.md`,
//! section 8. No text holds session data.

use std::time::Duration;

use bladesurge_core::accounts::AccountError;
use bladesurge_core::riot::launch::{Game, SignInResult};
use bladesurge_core::riot::prompts::Question;
use bladesurge_core::riot::save::{SaveError, SaveKind, SaveStep};
use bladesurge_core::riot::switch::{OutgoingSave, SwitchError, SwitchOutcome, SwitchStep};
use bladesurge_core::vault::VaultError;

use crate::popup_model::{Action, MenuItem, Screen, SwitchEnd, WorkEnd};
use crate::preferences::{Error, Preferences};
use crate::save_cmd::closed_note;
use crate::setup::Page;
use crate::switch_parts::RunError;
use crate::work::{Restart, Work, WorkError, WorkResult, WorkStep};
use bladesurge_core::riot::launch::{ManualError, ManualStep};
use bladesurge_core::riot::save::Reopen;

pub const BACK: &str = "Back";
pub const SETTINGS: &str = "Settings";
pub const WAIT: &str = "Please wait";
pub const ON: &str = "On";
pub const OFF: &str = "Off";
pub const UNAVAILABLE: &str = "These options are unavailable in this build.";
pub const REQUIREMENTS: [&str; 4] = [
    "Windows 11 x64",
    "Windows Hello",
    "Riot Client",
    "League of Legends or VALORANT",
];

pub fn choices(values: Preferences) -> [(&'static str, bool); 5] {
    [
        ("Start with Windows", values.startup),
        ("Auto capture", values.auto_capture),
        ("Protect LoL settings", values.protect_lol),
        ("Automatic updates", values.automatic_updates),
        ("Send error reports", values.send_reports),
    ]
}

pub fn missing_game(game: Game) -> String {
    format!("Install {} to use this button.", game_name(game))
}

pub fn page_title(page: Page) -> &'static str {
    match page {
        Page::Settings | Page::Restored | Page::LoadFailed(_) | Page::SaveFailed | Page::Saving => {
            SETTINGS
        }
        Page::Options => "Optional settings",
        Page::Complete => "Setup complete",
        _ => "Set up Bladesurge",
    }
}

pub fn page(page: Page) -> Message {
    const NEXT: Button = button("Continue", Action::Continue);
    const BACK: Button = button(self::BACK, Action::Back);
    const RETRY: Button = button("Try again", Action::CheckSetup);
    const LIST: Button = button("Open list", Action::OpenList);
    match page {
        Page::Checking => Message::new(
            "Checking this PC",
            "Bladesurge checks Windows, Windows Hello, Riot Client and your games.",
            &[CLOSE],
        ),
        Page::Windows => Message::problem(
            "This PC cannot run Bladesurge",
            "Use Windows 11 on a 64-bit Intel or AMD PC.",
            &[CLOSE],
        ),
        Page::Hello => Message::new(
            "",
            "Set up a Windows PIN. You can also use your face or fingerprint.",
            &[button("Open Settings", Action::OpenSettings), RETRY],
        ),
        Page::Client => Message::problem(
            "Install Riot Client",
            "Bladesurge needs Riot Client and at least one supported game. After installation, try again.",
            &[RETRY, CLOSE],
        ),
        Page::Game => Message::problem(
            "Install a game",
            "Install League of Legends or VALORANT. Then try again.",
            &[RETRY, CLOSE],
        ),
        Page::Ready => Message::new(
            "",
            "All checks passed. You can now set your preferences.",
            &[NEXT],
        ),
        Page::Privacy => Message::new(
            "Your saved sessions",
            "Bladesurge encrypts sessions on this PC. Account names are visible. A save restarts Riot Client. Windows Hello can ask twice for the first save.",
            &[NEXT, BACK],
        ),
        Page::Options => Message::new(
            "",
            "",
            &[
                button("Finish", Action::Finish),
                button("Skip options", Action::SkipOptions),
            ],
        ),
        Page::Saving => Message::new(
            "Saving your settings",
            "Bladesurge saves your choices on this PC.",
            &[],
        ),
        Page::SaveFailed => Message::problem(
            "Could not save your settings",
            "Your previous settings still apply. Check that you can write to the app folder.",
            &[button("Try again", Action::Finish), BACK],
        ),
        Page::Complete => Message::new(
            "Bladesurge is ready",
            "Sign in to Riot Client. Select “Stay signed in”. Then add the account.",
            &[ADD, LIST],
        ),
        Page::Existing => Message::new(
            "Saved accounts found",
            "Your saved accounts will stay on this PC. Open the list to use them.",
            &[LIST],
        ),
        Page::Settings => Message::new("", "", &[BACK]),
        Page::Restored => Message::new(
            "Bladesurge restored the defaults",
            "Bladesurge found a damaged settings file. Only automatic updates are on. Your accounts are safe.",
            &[button("Review settings", Action::ReviewSettings), CLOSE],
        ),
        Page::LoadFailed(Error::Unsupported) => Message::problem(
            "Bladesurge cannot use these settings",
            "Check for an update. Bladesurge will leave this file unchanged.",
            &[RETRY, CLOSE],
        ),
        Page::LoadFailed(Error::Read) => Message::problem(
            "Could not read your settings",
            "Check that you can read the app folder. Then try again.",
            &[RETRY, CLOSE],
        ),
        Page::LoadFailed(Error::Write) => Message::problem(
            "Could not save your settings",
            "Check that you can write to the app folder. Then try again.",
            &[RETRY, CLOSE],
        ),
    }
}

pub const QUIT: &str = "Quit";
pub const OPEN: &str = "Open Bladesurge";
pub const ADD_ACCOUNT: &str = "Add account";
pub const RENAME_ACCOUNT: &str = "Rename account";
pub const REMOVE_ACCOUNT: &str = "Remove account";
pub const NAME_LABEL: &str = "Name";
pub const NAME_HELP: &str = "The name is not encrypted. Do not use a secret.";
pub const NAME_IN_USE: &str = "Another account has this name. Use a different name.";
/// The same in the footer, for a rename. The space there is small.
pub const NAME_IN_USE_SHORT: &str = "Another account has this name.";
pub const FORM_TEXT: &str =
    "After Windows Hello, Bladesurge will restart Riot Client to save your session.";
pub const RECOVER: &str = "Restore session";
pub const SAVE_SESSION: &str = "Save session";
pub const DEAD: &str = "Dead session";
pub const SIGN_IN: &str = "Sign in";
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
const ADD: Button = button(ADD_ACCOUNT, Action::AddAccount);
pub const SAVE: Button = button("Save", Action::UseName);
pub const FORM_ACTIONS: [Button; 2] = [button("Save account", Action::UseName), CANCEL];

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
        Some(SwitchStep::UnlockPrompt) => GESTURE,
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

/// The text of a command of the account menu.
pub fn menu_item(item: MenuItem) -> &'static str {
    match item {
        MenuItem::Rename => "Rename",
        MenuItem::Remove => "Remove",
    }
}

const GESTURE: &str = "Use your Windows Hello gesture";

/// The text of a step of a change of the list.
pub fn work_step(step: Option<WorkStep>) -> String {
    match step {
        None => CHECKS.to_owned(),
        Some(WorkStep::Manual(ManualStep::Notice(_))) => "Windows Hello starts in".to_owned(),
        Some(WorkStep::Manual(_)) => "Bladesurge waits for the sign-in".to_owned(),
        Some(WorkStep::Reopening(_)) => "Riot Client reopens".to_owned(),
        Some(WorkStep::Save(SaveStep::ClosingClient | SaveStep::WaitingForExit)) => {
            "Riot Client closes".to_owned()
        }
        Some(WorkStep::Save(SaveStep::ReadingFiles)) => "Bladesurge reads the session".to_owned(),
        Some(WorkStep::Save(SaveStep::UnlockPrompt { prompt, of })) if of > 1 => {
            format!("{GESTURE} ({prompt} of {of})")
        }
        Some(WorkStep::Save(SaveStep::UnlockPrompt { .. }) | WorkStep::Unlock) => {
            GESTURE.to_owned()
        }
        Some(WorkStep::Save(SaveStep::Writing) | WorkStep::Write) => {
            "Bladesurge saves the vault".to_owned()
        }
    }
}

/// How many segments of the footer are on during the save of an account.
pub fn save_step_number(step: Option<WorkStep>) -> usize {
    match step {
        Some(WorkStep::Save(step)) => match step {
            SaveStep::UnlockPrompt { .. } => 1,
            SaveStep::ClosingClient | SaveStep::WaitingForExit => 2,
            SaveStep::ReadingFiles => 3,
            SaveStep::Writing => STEP_COUNT,
        },
        Some(WorkStep::Reopening(_)) => STEP_COUNT,
        _ => 0,
    }
}

/// The text of a good save.
pub fn saved(name: &str, kind: SaveKind) -> String {
    match kind {
        SaveKind::Added => format!("{name} is saved"),
        // The active account was in the vault. Its old name stays.
        SaveKind::Replaced => format!("{name} has a new session"),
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
    let (account, text) = match screen {
        Screen::Running(target, now) => (target.account.as_str(), step(*now).to_owned()),
        Screen::Waiting(target, _) => (target.account.as_str(), WAITS.to_owned()),
        Screen::Asking(target, now) => (target.account.as_str(), question(*now).title),
        Screen::Problem(target, end) => {
            let text = problem(end, &target.account).title;
            (target.account.as_str(), text)
        }
        Screen::Working(work, now) => (work.account(), work_step(*now)),
        Screen::WorkProblem(work, end) => (work.account(), work_problem(work, end).title),
        _ => return app_name.to_owned(),
    };
    format!("{account}: {text}")
}

pub fn no_accounts() -> Message {
    Message::new(
        "No accounts",
        "Sign in to Riot Client with “Stay signed in”. Then add the account.",
        &[],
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
        SwitchEnd::Failed(RunError::Busy) => busy(),
        SwitchEnd::Crashed => Message::problem(
            STOPPED,
            "Bladesurge had an internal error. Look at Riot Client. The vault holds the saved sessions.",
            &[CLOSE],
        ),
        SwitchEnd::Failed(RunError::Switch(error)) => switch_error(error),
        SwitchEnd::Failed(error) => Message::problem(STOPPED, error.to_string(), &[CLOSE]),
    }
}

fn busy() -> Message {
    Message::problem(
        "Another switch or a save runs",
        "Wait until it ends. Then try again. Nothing changed.",
        &[TRY_AGAIN, CLOSE],
    )
}

fn no_hello() -> Message {
    Message::problem(
        "Windows Hello is not available",
        "Set up Windows Hello in the Windows settings. Then try again.",
        &[button("Open settings", Action::OpenSettings), CLOSE],
    )
}

fn bad_vault() -> Message {
    Message::problem(
        "The vault cannot be opened",
        "The vault file is damaged, or the vault key is not correct. No session changed.",
        &[TRY_AGAIN, CLOSE],
    )
}

/// The question before the app removes an account.
pub fn remove_question(name: &str) -> Message {
    Message::new(
        format!("Remove {name}?"),
        "This erases the saved session. The Riot account does not change. Windows Hello asks for your gesture.",
        &[button("Remove", Action::Remove), CANCEL],
    )
}

pub fn saving(work: &Work, step: Option<WorkStep>) -> Option<Message> {
    let hide = button("Hide", Action::Close);
    let recovery = matches!(work, Work::Recover { .. });
    Some(match step {
        Some(WorkStep::Manual(ManualStep::SecondFactor(_))) => Message::new(
            "Complete your sign-in",
            "Approve the request in Riot Client. Bladesurge will check the account when you finish.",
            &[CANCEL],
        ),
        Some(WorkStep::Manual(ManualStep::Notice(_))) => Message::new(
            "Your sign-in is complete",
            "After Windows Hello, Bladesurge will restart Riot Client to save your session.",
            &[CANCEL],
        ),
        Some(WorkStep::Manual(ManualStep::SignIn(_))) | None if recovery => Message::new(
            format!("The session of {} is dead", work.account()),
            "Sign in to Riot Client with \u{201c}Stay signed in\u{201d}. Bladesurge then saves the new session.",
            &[CANCEL],
        ),
        Some(WorkStep::Reopening(saved)) => Message::new(
            "Riot Client reopens",
            if saved {
                "Bladesurge saved your session. Riot Client opens now. This can take a moment."
            } else {
                "Bladesurge did not save your session. Riot Client opens now. This can take a moment."
            },
            &[hide],
        ),
        Some(WorkStep::Save(SaveStep::Writing | SaveStep::ReadingFiles)) => Message::new(
            "Saving your session",
            "Riot Client closed. Bladesurge will reopen it after the save.",
            &[hide],
        ),
        // The text about a restart shows only after the close starts. At the
        // gesture, the client stays open and the user can still cancel.
        Some(WorkStep::Save(SaveStep::ClosingClient | SaveStep::WaitingForExit)) if recovery => {
            Message::new(
                "Restarting Riot Client",
                "Bladesurge will save your session and reopen Riot Client.",
                &[hide],
            )
        }
        _ => return None,
    })
}

/// The text of a save that worked, and of the launch result that follows.
fn restart_result(restart: &Restart) -> Message {
    let launch = match restart.result {
        Reopen::Failed => "Riot Client did not reopen.",
        Reopen::Started(_) | Reopen::NotAttempted => "Riot Client is open again.",
    };
    match &restart.save {
        Ok((name, kind)) => {
            let saved = saved(&name.0, *kind);
            if restart.is_good() {
                let text = match restart.game {
                    Some(game) => format!(
                        "Bladesurge saved your session. Riot Client is open at {}. Press Play.",
                        game_name(game)
                    ),
                    None => format!("{saved}. Riot Client is open again."),
                };
                return Message::new(
                    "Your session is ready",
                    text,
                    &[button("Done", Action::Close)],
                );
            }
            if restart.result == Reopen::Started(SignInResult::DeadSession) {
                // Riot Client asks for the sign-in again. A new check would
                // show the same: the user must sign in again.
                Message::problem(
                    SAVED,
                    format!(
                        "{saved}. Riot Client asks for the sign-in again. Use Sign in on the account row."
                    ),
                    &[CLOSE],
                )
            } else if restart.result == Reopen::Failed {
                Message::problem(
                    SAVED,
                    format!("{saved}. {launch} You can try to open it again."),
                    &[button("Open client", Action::TryAgain), CLOSE],
                )
            } else {
                Message::problem(
                    SAVED,
                    format!(
                        "{saved}. Bladesurge could not check the sign-in. Check Riot Client before you try again."
                    ),
                    &[button("Check again", Action::TryAgain), CLOSE],
                )
            }
        }
        Err(error) => Message::problem(
            NOT_SAVED,
            format!("{error} Your saved accounts did not change. {launch}"),
            &[TRY_AGAIN, CLOSE],
        ),
    }
}

const SAVED: &str = "Session saved";
const NOT_SAVED: &str = "Session not saved";

/// The message for a change of the list that is not good.
pub fn work_problem(work: &Work, end: &WorkEnd) -> Message {
    let title = match work {
        Work::Add(_) => "The account is not saved",
        Work::Check(..) => "Check Riot Client",
        Work::Recover { .. } => NOT_SAVED,
        Work::Rename { .. } => "The name did not change",
        Work::Remove(_) => "The account is not removed",
    };
    match end {
        WorkEnd::Finished(WorkResult::Restart(result)) => restart_result(result),
        WorkEnd::Failed(WorkError::Manual(ManualError::WrongAccount)) => Message::problem(
            format!("This is not {}", work.account()),
            format!(
                "Riot Client is signed in to a different account. Sign in to {}.",
                work.account()
            ),
            &[TRY_AGAIN, CANCEL],
        ),
        WorkEnd::Failed(WorkError::Manual(ManualError::Timeout)) => Message::problem(
            "The wait ended",
            "Riot Client is open. Bladesurge did not save a new session.",
            &[button(SIGN_IN, Action::TryAgain), CLOSE],
        ),
        WorkEnd::Failed(WorkError::Manual(ManualError::Cancelled)) => Message::new(
            "Sign-in cancelled",
            "Your saved accounts did not change.",
            &[CLOSE],
        ),
        WorkEnd::Failed(WorkError::NoClient) => Message::problem(
            "Could not find Riot Client",
            "Check your installation. Then try again.",
            &[TRY_AGAIN, CLOSE],
        ),
        WorkEnd::Failed(WorkError::Busy) => busy(),
        WorkEnd::Failed(WorkError::Save { error, close_began }) => {
            save_error(title, error, *close_began)
        }
        WorkEnd::Failed(WorkError::Account(error)) => account_error(title, error),
        WorkEnd::Failed(WorkError::NoLocalAppData) => Message::problem(
            title,
            "The app cannot find the folder for the local app data. Nothing changed.",
            &[CLOSE],
        ),
        WorkEnd::Finished(_) | WorkEnd::Crashed => Message::problem(
            title,
            "Bladesurge had an internal error. Look at the list and at Riot Client.",
            &[CLOSE],
        ),
    }
}

fn account_error(title: &'static str, error: &AccountError) -> Message {
    match error {
        AccountError::Cancelled => Message::problem(
            "The unlock was cancelled",
            "Nothing changed.",
            &[TRY_AGAIN, CLOSE],
        ),
        AccountError::Vault(VaultError::HelloUnavailable) => no_hello(),
        AccountError::Vault(
            VaultError::Decrypt | VaultError::Damaged | VaultError::UnsupportedMethod,
        ) => bad_vault(),
        AccountError::Vault(_) => Message::problem(title, error.to_string(), &[TRY_AGAIN, CLOSE]),
        other => Message::problem(title, other.to_string(), &[CLOSE]),
    }
}

fn save_error(title: &'static str, error: &SaveError, close_began: bool) -> Message {
    match error {
        SaveError::QuitNotConfirmed | SaveError::ClientStillRuns => Message::problem(
            "Could not confirm the close",
            "Bladesurge did not save your session. Check whether Riot Client is still open.",
            &[TRY_AGAIN, CLOSE],
        ),
        SaveError::NotSignedIn | SaveError::ClientNotRunning => Message::problem(
            "No account is signed in",
            "Sign in to Riot Client with “Stay signed in”. Then try again.",
            &[TRY_AGAIN, CANCEL],
        ),
        SaveError::LolClientOpen => Message::problem(
            "The League of Legends client is open",
            "Close it. Then try again.",
            &[TRY_AGAIN, CANCEL],
        ),
        SaveError::GameOpen => Message::problem(
            "A game is open",
            "Close the game. Then try again.",
            &[TRY_AGAIN, CANCEL],
        ),
        SaveError::StaySignedInOff => Message::problem(
            "The account does not stay signed in",
            "Sign out of Riot Client. Then sign in with “Stay signed in”, and try again.",
            &[TRY_AGAIN, CANCEL],
        ),
        SaveError::Cancelled if !close_began => Message::problem(
            "You cancelled the unlock",
            "Riot Client is open. Bladesurge did not save this session.",
            &[TRY_AGAIN, CLOSE],
        ),
        SaveError::SessionNotRenewed => {
            Message::problem(NOT_SAVED, error.to_string(), &[TRY_AGAIN, CLOSE])
        }
        SaveError::Vault(VaultError::HelloUnavailable) if !close_began => no_hello(),
        // Riot Client is closed, so the same save cannot start again.
        other => {
            let text = match closed_note(close_began, other) {
                Some(note) => format!("{other} {note}"),
                None => other.to_string(),
            };
            Message::problem(title, text, &[CLOSE])
        }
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
            &[ADD, CLOSE],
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
        ) => bad_vault(),
        SwitchError::Vault(VaultError::HelloUnavailable) => no_hello(),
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

    #[test]
    fn each_failed_change_has_a_title_a_text_and_a_way_out() {
        let save = |error| {
            [false, true].map(|close_began| WorkEnd::Failed(WorkError::Save { error, close_began }))
        };
        let account = |error| WorkEnd::Failed(WorkError::Account(error));
        let mut ends = vec![
            WorkEnd::Crashed,
            WorkEnd::Failed(WorkError::Busy),
            WorkEnd::Failed(WorkError::NoLocalAppData),
            account(AccountError::InvalidName),
            account(AccountError::NameInUse),
            account(AccountError::UnknownAccount),
            account(AccountError::Cancelled),
            account(AccountError::Vault(VaultError::HelloUnavailable)),
            account(AccountError::Vault(VaultError::Decrypt)),
            account(AccountError::Vault(VaultError::Random)),
        ];
        for error in [
            SaveError::InvalidName,
            SaveError::Vault(VaultError::HelloUnavailable),
            SaveError::Vault(VaultError::Damaged),
            SaveError::Cancelled,
            SaveError::GameOpen,
            SaveError::LolClientOpen,
            SaveError::ClientNotRunning,
            SaveError::NotSignedIn,
            SaveError::StaySignedInOff,
            SaveError::ClientStillRuns,
            SaveError::NoSessionInFile,
            SaveError::SessionOfOtherAccount,
            SaveError::SessionOwnerUnknown,
            SaveError::NameInUse,
            SaveError::QuitNotConfirmed,
            SaveError::VaultChanged,
            SaveError::SessionNotRenewed,
        ] {
            ends.extend(save(error));
        }
        let rename = Work::Rename {
            from: "Main#EUW".to_owned(),
            to: "First".to_owned(),
        };
        for work in [
            Work::Add("Alt#EUW".to_owned()),
            rename,
            Work::Remove("Alt#EUW".to_owned()),
        ] {
            for end in &ends {
                let message = work_problem(&work, end);
                assert!(message.is_problem);
                assert!(!message.title.is_empty() && !message.title.ends_with('.'));
                assert!(message.text.ends_with('.'), "{end:?}: {}", message.text);
                let last = message.actions.last().expect("a button");
                assert!([CLOSE, CANCEL].contains(last), "{end:?}");
            }
        }
    }

    #[test]
    fn the_first_save_tells_the_number_of_the_gesture() {
        let step =
            |prompt, of| work_step(Some(WorkStep::Save(SaveStep::UnlockPrompt { prompt, of })));
        assert_eq!(step(1, 1), "Use your Windows Hello gesture");
        assert_eq!(step(2, 2), "Use your Windows Hello gesture (2 of 2)");
    }

    #[test]
    fn a_save_of_a_known_account_tells_its_old_name() {
        assert_eq!(saved("Main#EUW", SaveKind::Added), "Main#EUW is saved");
        assert_eq!(
            saved("Main#EUW", SaveKind::Replaced),
            "Main#EUW has a new session"
        );
    }

    // ------------------------------------------------ the recovery

    const LEFT: Duration = Duration::from_secs(30);

    fn recover() -> Work {
        Work::Recover {
            name: "Main#EUW".to_owned(),
            game: Game::Valorant,
            record: crate::work::Expired {
                id: bladesurge_core::vault::AccountId::from_bytes([1; 16]),
                expected: std::sync::Arc::new(
                    bladesurge_core::riot::api::Puuid::parse("synthetic-puuid").expect("a PUUID"),
                ),
            },
        }
    }

    fn is_way_out(button: &Button) -> bool {
        matches!(button.action, Action::Close | Action::Cancel)
    }

    fn assert_complete(message: &Message, what: &str) {
        assert!(
            !message.title.is_empty() && !message.title.ends_with('.'),
            "{what}"
        );
        assert!(message.text.ends_with('.'), "{what}: {}", message.text);
        assert!((1..=2).contains(&message.actions.len()), "{what}");
        assert!(message.actions.iter().any(is_way_out), "{what}");
    }

    #[test]
    fn the_steps_of_a_recovery_use_the_texts_of_the_design() {
        let manual = |step| work_step(Some(WorkStep::Manual(step)));
        assert_eq!(
            manual(ManualStep::SignIn(LEFT)),
            "Bladesurge waits for the sign-in"
        );
        assert_eq!(
            manual(ManualStep::SecondFactor(LEFT)),
            "Bladesurge waits for the sign-in"
        );
        assert_eq!(work_step(None), "Bladesurge checks Riot Client");
        assert_eq!(
            work_step(Some(WorkStep::Reopening(true))),
            "Riot Client reopens"
        );
        assert_eq!(
            work_step(Some(WorkStep::Save(SaveStep::ClosingClient))),
            "Riot Client closes"
        );
        assert_eq!(
            work_step(Some(WorkStep::Save(SaveStep::Writing))),
            "Bladesurge saves the vault"
        );
        assert_eq!(
            FORM_TEXT,
            "After Windows Hello, Bladesurge will restart Riot Client to save your session."
        );
    }

    #[test]
    fn each_step_of_a_recovery_has_a_title_a_text_and_a_way_out() {
        let work = recover();
        let manual = |step| Some(WorkStep::Manual(step));
        for step in [
            None,
            manual(ManualStep::SignIn(LEFT)),
            manual(ManualStep::SecondFactor(LEFT)),
            manual(ManualStep::Notice(LEFT)),
            Some(WorkStep::Save(SaveStep::ClosingClient)),
            Some(WorkStep::Save(SaveStep::WaitingForExit)),
            Some(WorkStep::Save(SaveStep::ReadingFiles)),
            Some(WorkStep::Save(SaveStep::Writing)),
            Some(WorkStep::Reopening(true)),
            Some(WorkStep::Reopening(false)),
        ] {
            let message = saving(&work, step).unwrap_or_else(|| panic!("{step:?}"));
            assert_complete(&message, &format!("{step:?}"));
            assert!(!message.is_problem, "{step:?}");
        }
    }

    #[test]
    fn the_sign_in_wait_is_the_dead_session_screen_of_the_design() {
        let message = saving(&recover(), None).expect("message");
        assert_eq!(message.title, "The session of Main#EUW is dead");
        assert_eq!(
            message.text,
            "Sign in to Riot Client with \u{201c}Stay signed in\u{201d}. Bladesurge then saves the new session."
        );
        assert_eq!(message.actions, vec![CANCEL]);
        let notice = saving(&recover(), Some(WorkStep::Manual(ManualStep::Notice(LEFT))));
        let notice = notice.expect("message");
        assert_eq!(notice.title, "Your sign-in is complete");
        assert_eq!(notice.actions, vec![CANCEL]);
    }

    #[test]
    fn the_restart_text_comes_only_after_the_close_starts() {
        let work = recover();
        let prompt = Some(WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 1 }));
        assert_eq!(saving(&work, prompt), None, "the client is still open");
        for step in [SaveStep::ClosingClient, SaveStep::WaitingForExit] {
            let message = saving(&work, Some(WorkStep::Save(step))).expect("message");
            assert_eq!(message.title, "Restarting Riot Client");
        }
        // A save of a new account shows its form until the files change.
        let add = Work::Add("Alt#EUW".to_owned());
        assert_eq!(
            saving(&add, Some(WorkStep::Save(SaveStep::ClosingClient))),
            None
        );
    }

    fn restart(save: crate::work::SaveResult, result: Reopen, game: Option<Game>) -> WorkEnd {
        WorkEnd::Finished(WorkResult::Restart(Restart::synthetic(save, result, game)))
    }

    fn named(kind: SaveKind) -> crate::work::SaveResult {
        Ok((crate::work::HiddenName("Main#EUW".to_owned()), kind))
    }

    #[test]
    fn each_end_of_a_recovery_has_a_title_a_text_and_a_way_out() {
        let reopens = [
            Reopen::NotAttempted,
            Reopen::Failed,
            Reopen::Started(SignInResult::SignedIn),
            Reopen::Started(SignInResult::OtherAccount),
            Reopen::Started(SignInResult::DeadSession),
            Reopen::Started(SignInResult::NotKnown),
        ];
        let errors = [
            SaveError::Cancelled,
            SaveError::NoSessionInFile,
            SaveError::SessionNotRenewed,
            SaveError::QuitNotConfirmed,
            SaveError::Vault(VaultError::Damaged),
        ];
        let mut ends = vec![
            WorkEnd::Failed(WorkError::Manual(ManualError::WrongAccount)),
            WorkEnd::Failed(WorkError::Manual(ManualError::Timeout)),
            WorkEnd::Failed(WorkError::Manual(ManualError::Cancelled)),
            WorkEnd::Failed(WorkError::NoClient),
        ];
        for result in reopens {
            for game in [None, Some(Game::Lol)] {
                for kind in [SaveKind::Added, SaveKind::Replaced] {
                    ends.push(restart(named(kind), result, game));
                }
                for error in errors {
                    ends.push(restart(Err(error), result, game));
                }
            }
        }
        for work in [recover(), Work::Add("Alt#EUW".to_owned())] {
            for end in &ends {
                let message = work_problem(&work, end);
                assert_complete(&message, &format!("{end:?}"));
            }
        }
    }

    #[test]
    fn a_failed_save_after_the_close_shows_its_reason() {
        for error in [
            SaveError::SessionNotRenewed,
            SaveError::NoSessionInFile,
            SaveError::Cancelled,
            SaveError::Vault(VaultError::Damaged),
        ] {
            for result in [
                Reopen::Failed,
                Reopen::Started(SignInResult::DeadSession),
                Reopen::Started(SignInResult::SignedIn),
            ] {
                let end = restart(Err(error), result, Some(Game::Valorant));
                let message = work_problem(&recover(), &end);
                assert_eq!(message.title, "Session not saved");
                assert!(message.text.contains(&error.to_string()), "{error:?}");
                assert_eq!(message.actions, vec![TRY_AGAIN, CLOSE]);
                assert!(message.is_problem);
            }
        }
    }

    #[test]
    fn a_save_that_worked_tells_what_it_did_with_the_name() {
        for (kind, text) in [
            (SaveKind::Added, "Main#EUW is saved."),
            (SaveKind::Replaced, "Main#EUW has a new session."),
        ] {
            for result in [Reopen::Failed, Reopen::Started(SignInResult::NotKnown)] {
                let end = restart(named(kind), result, None);
                let message = work_problem(&Work::Add("Alt#EUW".to_owned()), &end);
                assert_eq!(message.title, "Session saved");
                assert!(message.text.starts_with(text), "{}", message.text);
            }
        }
    }

    #[test]
    fn the_new_core_error_has_its_own_message() {
        let error = SaveError::SessionNotRenewed;
        for close_began in [false, true] {
            let end = WorkEnd::Failed(WorkError::Save { error, close_began });
            let message = work_problem(&recover(), &end);
            assert_eq!(message.title, "Session not saved");
            assert_eq!(message.text, error.to_string());
            assert_eq!(message.actions, vec![TRY_AGAIN, CLOSE]);
        }
    }

    #[test]
    fn a_cancel_of_the_unlock_before_the_close_uses_the_text_of_the_design() {
        let end = WorkEnd::Failed(WorkError::Save {
            error: SaveError::Cancelled,
            close_began: false,
        });
        let message = work_problem(&Work::Add("Alt#EUW".to_owned()), &end);
        assert_eq!(message.title, "You cancelled the unlock");
        assert_eq!(
            message.text,
            "Riot Client is open. Bladesurge did not save this session."
        );
        assert_eq!(message.actions, vec![TRY_AGAIN, CLOSE]);
    }

    #[test]
    fn a_saved_recovery_that_ends_at_the_sign_in_again_has_only_a_close() {
        for game in [None, Some(Game::Valorant)] {
            let end = restart(
                named(SaveKind::Replaced),
                Reopen::Started(SignInResult::DeadSession),
                game,
            );
            let message = work_problem(&recover(), &end);
            assert_eq!(message.title, "Session saved");
            assert_eq!(
                message.text,
                "Main#EUW has a new session. Riot Client asks for the sign-in again. Use Sign in on the account row."
            );
            assert_eq!(message.actions, vec![CLOSE]);
            assert!(message.is_problem);
        }
    }

    #[test]
    fn the_reopen_step_tells_if_the_save_worked() {
        let work = recover();
        let yes = saving(&work, Some(WorkStep::Reopening(true))).expect("message");
        let no = saving(&work, Some(WorkStep::Reopening(false))).expect("message");
        assert!(yes.text.starts_with("Bladesurge saved your session."));
        assert!(no.text.starts_with("Bladesurge did not save your session."));
        assert_eq!(yes.title, no.title);
    }
}
