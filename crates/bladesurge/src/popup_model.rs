//! The state of the popup, with no GPUI and no Windows call.
//!
//! The view draws a [`PopupModel`]. The clicks, the keys and the events of the
//! switch change it. The model also tells what the view must do with the
//! popup: keep it open, or close it.

use bladesurge_core::riot::launch::{ManualError, SignInResult};
use bladesurge_core::riot::save::{Reopen, SaveStep};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bladesurge_core::accounts::is_valid_name;
use bladesurge_core::riot::api::Puuid;
use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::launch::Game;
use bladesurge_core::riot::prompts::Question;
use bladesurge_core::riot::save::SaveKind;
use bladesurge_core::riot::switch::{SwitchOutcome, SwitchStep};
use bladesurge_core::vault::VaultError;

use crate::preferences::Preferences;
use crate::setup::{Checks, Games, Page};
use crate::switch_parts::RunError;
use crate::ui_text::{self, Button, Message};
use crate::work::{Work, WorkError, WorkResult, WorkStep};

/// The account and the game of a switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The name of the account.
    pub account: String,
    /// The game.
    pub game: Game,
}

/// The end of a switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchEnd {
    /// The switch ran to the end.
    Finished(SwitchOutcome),
    /// The switch failed.
    Failed(RunError),
    /// The thread of the switch stopped with a panic.
    Crashed,
}

/// The end of a change of the account list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkEnd {
    /// The change is in the vault.
    Finished(WorkResult),
    /// The change failed.
    Failed(WorkError),
    /// The thread of the change stopped with a panic.
    Crashed,
}

/// A message from the switch, or from a change of the list, to the popup. The
/// debug text goes into the log, so no variant shows a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchEvent {
    Expired(crate::work::Expired),
    /// A step starts.
    Step(SwitchStep),
    /// A game is open. The time is the time that is left.
    Wait(Duration),
    /// The switch asks and waits for the answer.
    Ask(Question),
    /// The switch ended.
    End(SwitchEnd),
    /// A step of a change of the list starts.
    WorkStep(WorkStep),
    /// The change of the list ended.
    WorkEnd(WorkEnd),
}

/// What a button of a message does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Answer "yes" to the question.
    Confirm,
    /// Cancel the question or the wait.
    Cancel,
    /// Start the same switch, or the same change of the list, again.
    TryAgain,
    /// Open the form of a new account.
    AddAccount,
    /// Use the name of the text field.
    UseName,
    /// Remove the account of the question.
    Remove,
    /// Go back to the list and close the popup.
    Close,
    /// Open the sign-in options of Windows.
    OpenSettings,
    CheckSetup,
    Continue,
    Back,
    Finish,
    SkipOptions,
    OpenList,
    ReviewSettings,
}

/// What the popup shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Setup(Page),
    /// The accounts.
    List,
    /// A switch runs. `None` is the time before the first step.
    Running(Target, Option<SwitchStep>),
    /// The switch waits for the close of a game.
    Waiting(Target, Duration),
    /// The switch asks.
    Asking(Target, Question),
    /// The switch has a problem.
    Problem(Target, SwitchEnd),
    /// The switch had a good end.
    Done(Target),
    /// The form of a new account, with the text of the field.
    Adding(String),
    /// The account of a row gets a new name.
    Renaming {
        row: usize,
        name: String,
    },
    /// The app asks before it removes this account.
    Removing(String),
    /// A change of the list runs. `None` is the time before the first step.
    Working(Work, Option<WorkStep>),
    /// A change of the list has a problem.
    WorkProblem(Work, WorkEnd),
    /// The active account is saved under this name.
    Saved(String, SaveKind),
}

/// What the header shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header<'a> {
    /// The mark and the name of the app.
    App,
    /// The account and the game of a switch.
    Target(&'a Target),
    /// A title.
    Title(&'static str),
}

/// A command of the account menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Rename,
    Remove,
}

/// The commands of the account menu, from the top to the bottom.
pub const MENU: [MenuItem; 2] = [MenuItem::Rename, MenuItem::Remove];

/// The accounts, or the reason why the popup has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accounts {
    /// The names, in the order of the vault.
    Names(Vec<String>),
    /// The vault cannot be read.
    Unreadable(VaultError),
}

/// A control that the keyboard can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The button of a game, in a row of the list.
    Game(usize, Game),
    /// The button of the account menu, in a row of the list.
    Menu(usize),
    /// A command of the account menu.
    Item(MenuItem),
    /// The text field.
    Name,
    /// The button "Add account" of the footer.
    Add,
    Settings,
    /// The button "Quit" of the footer.
    Quit,
    /// A button of a message or of a form. The number is the position.
    Action(usize),
    /// The close button of the header.
    Close,
}

/// A key that moves the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
    Next,
    Previous,
}

/// The state of the tray icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayState {
    Normal,
    Busy,
    Attention,
}

/// The state of the popup.
#[derive(Clone, Debug)]
pub struct PopupModel {
    accounts: Accounts,
    expired: Option<crate::work::Expired>,
    /// The accounts that have a dead session, with the game that the user
    /// selected and the account of the dead record. The mark lives until the
    /// app quits.
    dead: HashMap<String, (Game, Arc<Puuid>)>,
    pub preferences: Preferences,
    pub checks: Checks,
    screen: Screen,
    /// The thread of a switch or of a change runs. It can run a short time
    /// after a cancel.
    task_runs: bool,
    /// The account menu of this row is open.
    menu: Option<usize>,
    focus: Option<Focus>,
}

impl Default for PopupModel {
    fn default() -> Self {
        Self {
            accounts: Accounts::Names(Vec::new()),
            expired: None,
            dead: HashMap::new(),
            preferences: {
                let mut values = Preferences::default();
                values.setup_complete = true;
                values
            },
            checks: Checks {
                windows: true,
                hello: true,
                client: true,
                games: Games::BOTH,
            },
            screen: Screen::List,
            task_runs: false,
            menu: None,
            focus: None,
        }
    }
}

impl PopupModel {
    pub fn show_page(&mut self, page: Page) {
        self.menu = None;
        self.focus = None;
        self.screen = Screen::Setup(page);
    }

    pub fn open_settings(&mut self) {
        if self.can_start() && matches!(self.screen, Screen::List) && self.menu.is_none() {
            self.show_page(Page::Settings);
        }
    }

    pub fn loaded(&mut self, values: Preferences, checks: Checks, restored: bool, existing: bool) {
        self.preferences = values;
        self.checks = checks;
        if restored {
            self.show_page(Page::Restored);
        } else if !values.setup_complete {
            self.show_page(checks.page());
        } else if existing {
            self.show_page(Page::Existing);
        } else {
            self.screen = Screen::List;
            self.focus = None;
        }
    }

    pub fn advance(&mut self) {
        match self.screen {
            Screen::Setup(Page::Ready) if self.checks.page() == Page::Ready => {
                self.show_page(Page::Privacy)
            }
            Screen::Setup(Page::Privacy) => self.show_page(Page::Options),
            Screen::Setup(Page::Restored) => self.show_page(Page::Settings),
            Screen::Setup(Page::Existing | Page::Complete) if self.preferences.setup_complete => {
                self.screen = Screen::List;
                self.focus = None;
            }
            _ => {}
        }
    }

    /// Keep a failed save on the optional step. Only a successful write
    /// makes the account list available.
    pub fn finish(&mut self, skip: bool) -> Option<Preferences> {
        if !matches!(self.screen, Screen::Setup(Page::Options | Page::SaveFailed))
            || self.checks.page() != Page::Ready
        {
            return None;
        }
        let mut values = if skip {
            Preferences::default()
        } else {
            self.preferences
        };
        values.setup_complete = true;
        self.show_page(Page::Saving);
        Some(values)
    }

    pub fn saved(&mut self, result: Option<Preferences>) {
        if let Some(values) = result {
            self.preferences = values;
            self.show_page(Page::Complete);
        } else {
            self.show_page(Page::SaveFailed);
        }
    }

    pub fn back(&mut self) -> bool {
        match self.screen {
            Screen::Setup(Page::Privacy) => self.show_page(self.checks.page()),
            Screen::Setup(Page::Options) => self.show_page(Page::Privacy),
            Screen::Setup(Page::SaveFailed) => self.show_page(Page::Options),
            Screen::Setup(Page::Settings) if !self.preferences.setup_complete => {
                self.show_page(self.checks.page());
            }
            Screen::Setup(Page::Settings) => {
                self.screen = Screen::List;
                self.focus = Some(Focus::Settings);
                return true;
            }
            _ => return false,
        }
        self.focus = Some(Focus::Action(0));
        true
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub fn accounts(&self) -> &Accounts {
        &self.accounts
    }

    pub fn focus(&self) -> Option<Focus> {
        self.focus
    }

    /// Take the keyboard focus away. A text field keeps it.
    pub fn clear_focus(&mut self) {
        self.focus = self.name().map(|_| Focus::Name);
    }

    /// Put the accounts of the vault into the list.
    pub fn set_accounts(&mut self, accounts: Accounts) {
        if let Accounts::Names(names) = &accounts {
            self.dead.retain(|name, _| names.contains(name));
        }
        self.accounts = accounts;
        self.menu = None;
        self.focus = None;
    }

    /// Tell if a click on a game button starts a switch now.
    pub fn can_start(&self) -> bool {
        !self.task_runs
            && matches!(
                self.screen,
                Screen::List | Screen::Done(_) | Screen::Saved(..)
            )
    }

    /// Start a switch. Give the target, or `None` when a switch runs.
    pub fn start(&mut self, account: &str, game: Game) -> Option<Target> {
        if !self.can_start() || !self.checks.games.available(game) {
            return None;
        }
        Some(self.run(Target {
            account: account.to_owned(),
            game,
        }))
    }

    fn run(&mut self, target: Target) -> Target {
        self.expired = None;
        self.screen = Screen::Running(target.clone(), None);
        self.task_runs = true;
        self.menu = None;
        self.focus = None;
        target
    }

    /// Start the same switch again after a problem.
    pub fn try_again(&mut self) -> Option<Target> {
        if self.task_runs {
            return None;
        }
        let Screen::Problem(target, _) = &self.screen else {
            return None;
        };
        let target = target.clone();
        Some(self.run(target))
    }

    // --------------------------------------------------- the account list

    /// The row with an open account menu.
    pub fn menu(&self) -> Option<usize> {
        self.menu
    }

    /// Open the account menu of a row.
    pub fn open_menu(&mut self, row: usize) {
        if self.can_start() && self.account_at(row).is_some() {
            // The time that closes the popup after a result must not run.
            self.screen = Screen::List;
            self.menu = Some(row);
            self.focus = None;
        }
    }

    /// Close the account menu. Give true when one was open.
    pub fn close_menu(&mut self) -> bool {
        let row = self.menu.take();
        if let Some(row) = row {
            self.focus = self.focus.map(|_| Focus::Menu(row));
        }
        row.is_some()
    }

    fn account_at(&self, row: usize) -> Option<&String> {
        match &self.accounts {
            Accounts::Names(names) => names.get(row),
            Accounts::Unreadable(_) => None,
        }
    }

    /// Do a command of the account menu that is open.
    pub fn choose(&mut self, item: MenuItem) {
        let Some(row) = self.menu.take() else {
            return;
        };
        let Some(name) = self.account_at(row).cloned() else {
            return;
        };
        match item {
            MenuItem::Rename => {
                self.screen = Screen::Renaming { row, name };
                self.focus = Some(Focus::Name);
            }
            MenuItem::Remove => {
                self.screen = Screen::Removing(name);
                self.focus = None;
            }
        }
    }

    /// Open the form of a new account.
    pub fn open_form(&mut self) {
        let can_leave = matches!(
            self.screen,
            Screen::Problem(..) | Screen::Renaming { .. } | Screen::Setup(Page::Complete)
        );
        if !self.task_runs && (self.can_start() || can_leave) {
            self.screen = Screen::Adding(String::new());
            self.menu = None;
            self.focus = Some(Focus::Name);
        }
    }

    /// The text of the text field, if the screen has one.
    pub fn name(&self) -> Option<&str> {
        match &self.screen {
            Screen::Adding(name) | Screen::Renaming { name, .. } => Some(name),
            _ => None,
        }
    }

    /// The text field has a new text.
    pub fn set_name(&mut self, text: &str) {
        if let Screen::Adding(name) | Screen::Renaming { name, .. } = &mut self.screen {
            text.clone_into(name);
        }
    }

    /// Tell if another account has the name of the text field.
    pub fn name_in_use(&self) -> bool {
        let (Some(name), Accounts::Names(names)) = (self.name(), &self.accounts) else {
            return false;
        };
        let own_row = match self.screen {
            Screen::Renaming { row, .. } => Some(row),
            _ => None,
        };
        names
            .iter()
            .enumerate()
            .any(|(row, other)| other == name.trim() && own_row != Some(row))
    }

    /// Tell if the app can use the name of the text field.
    pub fn can_use_name(&self) -> bool {
        self.name()
            .is_some_and(|name| is_valid_name(name.trim(), &RiotConfig::default()))
            && !self.name_in_use()
    }

    /// Start the change of the form or of the question. `None` means that
    /// there is nothing to do.
    pub fn submit(&mut self) -> Option<Work> {
        if self.task_runs {
            return None;
        }
        let work = match &self.screen {
            Screen::Adding(name) if self.can_use_name() => Work::Add(name.trim().to_owned()),
            Screen::Renaming { row, name } if self.can_use_name() => {
                let (from, to) = (self.account_at(*row)?.clone(), name.trim().to_owned());
                if from == to {
                    self.screen = Screen::List;
                    self.focus = None;
                    return None;
                }
                Work::Rename { from, to }
            }
            Screen::Removing(name) => Work::Remove(name.clone()),
            _ => return None,
        };
        Some(self.run_work(work))
    }

    pub fn dead_game(&self, name: &str) -> Option<Game> {
        self.dead.get(name).map(|(game, _)| *game)
    }

    /// The account of the dead record that the mark of this row keeps. The
    /// caller must not log it.
    pub fn dead_owner(&self, name: &str) -> Option<Arc<Puuid>> {
        self.dead.get(name).map(|(_, owner)| Arc::clone(owner))
    }

    pub fn begin_recovery(&mut self) -> Option<Work> {
        let record = self.expired.take()?;
        let Screen::Problem(target, SwitchEnd::Finished(outcome)) = &self.screen else {
            return None;
        };
        if outcome.sign_in != SignInResult::DeadSession {
            return None;
        }
        let owner = Arc::clone(&record.expected);
        let work = Work::Recover {
            name: target.account.clone(),
            game: target.game,
            record,
        };
        self.dead
            .insert(target.account.clone(), (target.game, owner));
        Some(self.run_work(work))
    }

    pub fn can_cancel_recovery(&self) -> bool {
        matches!(
            self.screen,
            Screen::Working(Work::Recover { .. }, None | Some(WorkStep::Manual(_)))
        )
    }

    pub fn cancel_recovery(&mut self) {
        if self.can_cancel_recovery() {
            self.screen = Screen::List;
            self.focus = None;
        }
    }

    fn run_work(&mut self, work: Work) -> Work {
        self.screen = Screen::Working(work.clone(), None);
        self.task_runs = true;
        self.focus = None;
        work
    }

    /// Start the same change again after a problem.
    pub fn try_work_again(&mut self) -> Option<Work> {
        if self.task_runs {
            return None;
        }
        let Screen::WorkProblem(work, end) = &self.screen else {
            return None;
        };
        let work = match end {
            WorkEnd::Finished(WorkResult::Restart(result))
                if matches!(result.result, Reopen::Failed) || result.saved() =>
            {
                Work::Check(Box::new(work.clone()), result.clone())
            }
            _ => work.clone(),
        };
        Some(self.run_work(work))
    }

    fn end_work(&mut self, end: WorkEnd) {
        self.focus = None;
        let Screen::Working(work, _) = &self.screen else {
            return;
        };
        let work = if let Work::Check(previous, _) = work {
            previous.as_ref()
        } else {
            work
        };
        self.screen = match end {
            WorkEnd::Finished(WorkResult::Saved(name, kind)) => {
                self.dead.remove(&name.0);
                Screen::Saved(name.0, kind)
            }
            WorkEnd::Failed(WorkError::Manual(ManualError::Cancelled)) => Screen::List,
            WorkEnd::Finished(WorkResult::Restart(ref restart)) => {
                // A save that ends at the sign-in again keeps the mark: the
                // session is still dead for Riot Client.
                if restart.saved() && restart.result != Reopen::Started(SignInResult::DeadSession) {
                    self.dead.remove(work.account());
                }
                // A save that worked, with Riot Client signed in again, is a
                // good end. It closes like the other good ends. All other
                // results stay until the user answers.
                let good = match (&restart.save, restart.game) {
                    (Ok((name, kind)), None) if restart.is_good() => {
                        Some(Screen::Saved(name.0.clone(), *kind))
                    }
                    (Ok(_), Some(game)) if restart.is_good() => Some(Screen::Done(Target {
                        account: work.account().to_owned(),
                        game,
                    })),
                    _ => None,
                };
                match good {
                    Some(screen) => screen,
                    None => Screen::WorkProblem(work.clone(), end),
                }
            }
            WorkEnd::Finished(WorkResult::Renamed) => {
                if let Work::Rename { from, to } = work
                    && let Some(game) = self.dead.remove(from)
                {
                    self.dead.insert(to.clone(), game);
                }
                Screen::List
            }
            WorkEnd::Finished(WorkResult::Removed) => Screen::List,
            end => Screen::WorkProblem(work.clone(), end),
        };
    }

    /// The account that a switch or a change works on now.
    pub fn busy_account(&self) -> Option<&str> {
        match &self.screen {
            Screen::Running(target, _) => Some(&target.account),
            Screen::Working(work, _) => Some(work.account()),
            _ => None,
        }
    }

    /// What the header shows.
    pub fn header(&self) -> Header<'_> {
        match &self.screen {
            Screen::Waiting(target, _) | Screen::Asking(target, _) | Screen::Problem(target, _) => {
                Header::Target(target)
            }
            // The wait for the sign-in is the restore. The save starts at the
            // gesture.
            Screen::Working(Work::Recover { .. }, None | Some(WorkStep::Manual(_))) => {
                Header::Title(ui_text::RECOVER)
            }
            Screen::Working(Work::Recover { .. } | Work::Check(..), _)
            | Screen::Working(
                _,
                Some(
                    WorkStep::Reopening(_)
                    | WorkStep::Save(SaveStep::ReadingFiles | SaveStep::Writing),
                ),
            ) => Header::Title(ui_text::SAVE_SESSION),
            Screen::Adding(_) | Screen::Working(Work::Add(_), _) => {
                Header::Title(ui_text::ADD_ACCOUNT)
            }
            Screen::Setup(page) => Header::Title(ui_text::page_title(*page)),
            Screen::Removing(_) => Header::Title(ui_text::REMOVE_ACCOUNT),
            Screen::WorkProblem(work, end) => Header::Title(match work {
                Work::Add(_) => ui_text::ADD_ACCOUNT,
                Work::Recover { .. } if matches!(end, WorkEnd::Failed(WorkError::Manual(_))) => {
                    ui_text::RECOVER
                }
                Work::Recover { .. } => ui_text::SAVE_SESSION,
                Work::Check(..) => ui_text::SAVE_SESSION,
                Work::Rename { .. } => ui_text::RENAME_ACCOUNT,
                Work::Remove(_) => ui_text::REMOVE_ACCOUNT,
            }),
            _ => Header::App,
        }
    }

    // ------------------------------------------------------------- events

    /// Use an event of the switch or of a change of the list.
    pub fn apply(&mut self, event: SwitchEvent) {
        if !self.task_runs {
            return;
        }
        if let SwitchEvent::End(end) = event {
            self.task_runs = false;
            self.end(end);
            return;
        }
        if let SwitchEvent::WorkEnd(end) = event {
            self.task_runs = false;
            self.end_work(end);
            return;
        }
        if let SwitchEvent::Expired(record) = event {
            self.expired = Some(record);
            return;
        }
        if let SwitchEvent::WorkStep(step) = event {
            if let Screen::Working(_, now) = &mut self.screen {
                if std::mem::discriminant(&step)
                    != std::mem::discriminant(&now.unwrap_or(WorkStep::Unlock))
                {
                    self.focus = None;
                }
                *now = Some(step);
            }
            return;
        }
        // After a cancel, the screen is the list. A late event does not bring
        // the switch back.
        let Some(target) = self.target().cloned() else {
            return;
        };
        let was_waiting = matches!(self.screen, Screen::Waiting(..));
        self.screen = match event {
            SwitchEvent::Step(step) => Screen::Running(target, Some(step)),
            SwitchEvent::Wait(left) => Screen::Waiting(target, left),
            SwitchEvent::Ask(question) => Screen::Asking(target, question),
            SwitchEvent::Expired(_)
            | SwitchEvent::End(_)
            | SwitchEvent::WorkStep(_)
            | SwitchEvent::WorkEnd(_) => return,
        };
        // A new look at the time keeps the focus. A new screen does not.
        if !(was_waiting && matches!(self.screen, Screen::Waiting(..))) {
            self.focus = None;
        }
    }

    fn end(&mut self, end: SwitchEnd) {
        self.focus = None;
        let Some(target) = self.target().cloned() else {
            return;
        };
        self.screen = if ui_text::is_quiet_end(&end) {
            Screen::List
        } else if ui_text::is_good_end(&end) {
            self.dead.remove(&target.account);
            Screen::Done(target)
        } else {
            Screen::Problem(target, end)
        };
    }

    /// The account and the game of the screen.
    pub fn target(&self) -> Option<&Target> {
        match &self.screen {
            Screen::Running(target, _)
            | Screen::Waiting(target, _)
            | Screen::Asking(target, _)
            | Screen::Problem(target, _)
            | Screen::Done(target) => Some(target),
            _ => None,
        }
    }

    /// Answer "yes". Give true when a question was open.
    pub fn confirm(&mut self) -> bool {
        let Screen::Asking(target, _) = &self.screen else {
            return false;
        };
        self.screen = Screen::Running(target.clone(), None);
        self.focus = None;
        true
    }

    /// Cancel the question, the wait or the form. Give true when the switch
    /// waits for it. The caller then tells it to the switch.
    ///
    /// A question holds the switch, so a cancel always ends it. The switch
    /// looks at a cancel of the wait only one time in a second, and the game
    /// can close before that look. Thus the screen of the wait stays until
    /// the switch tells its end or its next step.
    pub fn cancel(&mut self) -> bool {
        match self.screen {
            Screen::Asking(..) => {
                self.screen = Screen::List;
                self.focus = None;
                true
            }
            Screen::Waiting(..) => true,
            Screen::Adding(_)
            | Screen::Renaming { .. }
            | Screen::Removing(_)
            | Screen::WorkProblem(..) => {
                self.screen = Screen::List;
                self.focus = None;
                false
            }
            _ => false,
        }
    }

    /// The popup closes. A question or a wait is then cancelled: the result
    /// is true, and the caller tells it to the switch. A step continues.
    pub fn popup_closed(&mut self) -> bool {
        self.focus = None;
        self.menu = None;
        match self.screen {
            Screen::Asking(..) | Screen::Waiting(..) => self.cancel(),
            Screen::Setup(Page::Settings | Page::Restored) if !self.preferences.setup_complete => {
                self.show_page(self.checks.page());
                false
            }
            Screen::Setup(page)
                if !matches!(
                    page,
                    Page::Complete | Page::Existing | Page::Settings | Page::Restored
                ) =>
            {
                false
            }
            Screen::List | Screen::Running(..) | Screen::Working(..) => false,
            _ => {
                self.screen = Screen::List;
                false
            }
        }
    }

    /// Tell if the popup stays open when it loses the focus.
    pub fn stays_open(&self) -> bool {
        !matches!(self.screen, Screen::List | Screen::Renaming { .. })
    }

    /// Tell if the menu of the tray icon has "Quit" on. It is off while the
    /// session files change. The `QuitGate` makes the last decision.
    pub fn can_quit(&self) -> bool {
        match self.screen {
            Screen::Running(_, Some(step)) => !matches!(
                step,
                SwitchStep::ClosingClient | SwitchStep::RestoringSession
            ),
            Screen::Working(_, Some(step)) => !step.is_critical(),
            _ => true,
        }
    }

    /// The state of the tray icon.
    pub fn tray_state(&self) -> TrayState {
        match self.screen {
            // A question or a wait can come after a close of the popup. The red
            // dot then tells that the switch needs Onar.
            Screen::Problem(..)
            | Screen::Asking(..)
            | Screen::Waiting(..)
            | Screen::WorkProblem(..) => TrayState::Attention,
            // The app waits for the user to sign in. The user must act.
            Screen::Working(Work::Recover { .. }, Some(WorkStep::Manual(_))) => {
                TrayState::Attention
            }
            Screen::Running(..) | Screen::Working(..) => TrayState::Busy,
            _ => TrayState::Normal,
        }
    }

    /// The message of the screen, if the screen is a message.
    pub fn message(&self) -> Option<Message> {
        match &self.screen {
            Screen::Setup(page) => Some(ui_text::page(*page)),
            Screen::Waiting(..) => Some(ui_text::game_open()),
            Screen::Asking(_, question) => Some(ui_text::question(*question)),
            Screen::Problem(target, end) => Some(ui_text::problem(end, &target.account)),
            Screen::Removing(name) => Some(ui_text::remove_question(name)),
            Screen::WorkProblem(work, end) => Some(ui_text::work_problem(work, end)),
            Screen::Working(work, step) => ui_text::saving(work, *step),
            Screen::Running(..)
            | Screen::Done(_)
            | Screen::Adding(_)
            | Screen::Renaming { .. }
            | Screen::Saved(..) => None,
            Screen::List => match &self.accounts {
                Accounts::Names(names) if names.is_empty() => Some(ui_text::no_accounts()),
                Accounts::Names(_) => None,
                Accounts::Unreadable(error) => Some(ui_text::no_list(error)),
            },
        }
    }

    /// The buttons of the message or of the form.
    pub fn actions(&self) -> Vec<Button> {
        match &self.screen {
            Screen::Adding(_) => ui_text::FORM_ACTIONS.to_vec(),
            Screen::Renaming { .. } => vec![ui_text::SAVE],
            _ => self.message().map(|now| now.actions).unwrap_or_default(),
        }
    }

    // ------------------------------------------------------------ keyboard

    /// The controls of the screen, in the order of the Tab key.
    fn controls(&self) -> Vec<Focus> {
        if self.menu.is_some() {
            return MENU.map(Focus::Item).to_vec();
        }
        let mut controls = Vec::new();
        if self.name().is_some() {
            controls.push(Focus::Name);
        }
        let actions = self.actions();
        if !actions.is_empty() {
            let is_on = |action| action != Action::UseName || self.can_use_name();
            let all = actions.iter().enumerate();
            controls.extend(
                all.filter(|(_, button)| is_on(button.action))
                    .map(|(index, _)| Focus::Action(index)),
            );
        } else if self.can_start()
            && let Accounts::Names(names) = &self.accounts
        {
            for (row, name) in names.iter().enumerate() {
                for game in [Game::Lol, Game::Valorant] {
                    if self.checks.games.available(game)
                        && self.dead_game(name).is_none_or(|selected| selected == game)
                    {
                        controls.push(Focus::Game(row, game));
                    }
                }
                controls.push(Focus::Menu(row));
            }
            // The result of a switch takes the place of the footer.
            if matches!(self.screen, Screen::List) {
                controls.extend([Focus::Add, Focus::Settings, Focus::Quit]);
            }
        }
        controls.push(Focus::Close);
        controls
    }

    /// Move the focus of the keyboard.
    pub fn move_focus(&mut self, direction: Move) {
        let controls = self.controls();
        let last = controls.len() - 1;
        let Some(at) = self
            .focus
            .and_then(|focus| controls.iter().position(|control| *control == focus))
        else {
            let from_the_end = matches!(direction, Move::Previous | Move::Up);
            self.focus = Some(controls[if from_the_end { last } else { 0 }]);
            return;
        };
        let next = controls[(at + 1) % controls.len()];
        let previous = controls[(at + last) % controls.len()];
        let candidate = match (controls[at], direction) {
            (_, Move::Next) => next,
            (_, Move::Previous) => previous,
            (Focus::Game(row, Game::Lol), Move::Left) => Focus::Menu(row),
            (Focus::Game(row, _), Move::Left) => {
                if self.checks.games.lol {
                    Focus::Game(row, Game::Lol)
                } else {
                    Focus::Menu(row)
                }
            }
            (Focus::Game(row, game), Move::Right) => {
                if self.checks.games.valorant {
                    Focus::Game(row, Game::Valorant)
                } else {
                    Focus::Game(row, game)
                }
            }
            (Focus::Menu(row), Move::Left) => Focus::Menu(row),
            (Focus::Menu(row), Move::Right) => {
                if self.checks.games.lol {
                    Focus::Game(row, Game::Lol)
                } else if self.checks.games.valorant {
                    Focus::Game(row, Game::Valorant)
                } else {
                    Focus::Menu(row)
                }
            }
            (now @ (Focus::Game(row, _) | Focus::Menu(row)), Move::Down) => {
                let below = match now {
                    Focus::Game(_, game) => Focus::Game(row + 1, game),
                    _ => Focus::Menu(row + 1),
                };
                let after_the_rows = controls
                    .iter()
                    .find(|control| !matches!(control, Focus::Game(..) | Focus::Menu(_)));
                if controls.contains(&below) {
                    below
                } else {
                    *after_the_rows.unwrap_or(&below)
                }
            }
            (Focus::Game(0, _) | Focus::Menu(0), Move::Up) => Focus::Close,
            (Focus::Game(row, game), Move::Up) => Focus::Game(row - 1, game),
            (Focus::Menu(row), Move::Up) => Focus::Menu(row - 1),
            (Focus::Add | Focus::Settings | Focus::Quit, Move::Up) => *controls
                .iter()
                .rev()
                .find(|control| matches!(control, Focus::Game(..)))
                .unwrap_or(&Focus::Close),
            (Focus::Add | Focus::Settings | Focus::Quit, Move::Down) => Focus::Close,
            (_, Move::Down | Move::Right) => next,
            (_, Move::Up | Move::Left) => previous,
        };
        self.focus = Some(if controls.contains(&candidate) {
            candidate
        } else if let Focus::Game(row, _) = candidate {
            controls
                .iter()
                .copied()
                .find(|f| matches!(f,Focus::Game(i,_) if *i==row))
                .unwrap_or(Focus::Menu(row))
        } else {
            controls[at]
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::HiddenName;
    use bladesurge_core::riot::launch::ManualStep;
    use bladesurge_core::riot::save::{SaveError, SaveStep};
    use bladesurge_core::riot::switch::{OutgoingSave, SwitchError};
    use bladesurge_core::vault::AccountId;

    fn list() -> PopupModel {
        let mut model = PopupModel::default();
        model.set_accounts(Accounts::Names(vec![
            "Main#EUW".to_owned(),
            "Smurf#TR".to_owned(),
        ]));
        model
    }

    fn running() -> PopupModel {
        let mut model = list();
        assert!(model.start("Smurf#TR", Game::Valorant).is_some());
        model
    }

    fn good() -> SwitchEnd {
        SwitchEnd::Finished(SwitchOutcome {
            sign_in: SignInResult::SignedIn,
            outgoing: OutgoingSave::Saved,
            forced_stop: false,
        })
    }

    fn failed(error: SwitchError) -> SwitchEvent {
        SwitchEvent::End(SwitchEnd::Failed(RunError::Switch(error)))
    }

    #[test]
    fn a_good_switch_goes_through_the_steps_to_done() {
        let mut model = running();
        assert!(matches!(model.screen(), Screen::Running(_, None)));
        for step in [
            SwitchStep::UnlockPrompt,
            SwitchStep::ClosingClient,
            SwitchStep::RestoringSession,
            SwitchStep::WaitingForSignIn,
        ] {
            model.apply(SwitchEvent::Step(step));
            assert!(matches!(model.screen(), Screen::Running(_, Some(now)) if *now == step));
            assert!(model.stays_open());
            assert_eq!(model.tray_state(), TrayState::Busy);
            let files_change = matches!(
                step,
                SwitchStep::ClosingClient | SwitchStep::RestoringSession
            );
            assert_eq!(model.can_quit(), !files_change, "{step:?}");
        }
        model.apply(SwitchEvent::End(good()));
        assert!(matches!(model.screen(), Screen::Done(target) if target.account == "Smurf#TR"));
        assert_eq!(model.tray_state(), TrayState::Normal);
        assert!(model.stays_open(), "Riot Client takes the focus");
        assert!(!model.popup_closed());
        assert!(model.can_start());
    }

    #[test]
    fn a_second_start_does_nothing_while_a_switch_runs() {
        let mut model = running();
        assert_eq!(model.start("Main#EUW", Game::Lol), None);
        assert_eq!(model.target().expect("target").account, "Smurf#TR");
    }

    #[test]
    fn a_yes_continues_and_a_no_goes_back_to_the_list() {
        for question in [
            Question::MatchOpen,
            Question::SessionNotKept,
            Question::SessionDead,
        ] {
            let mut model = running();
            model.apply(SwitchEvent::Ask(question));
            assert!(model.message().is_some());
            assert_eq!(model.tray_state(), TrayState::Attention);
            assert!(model.confirm());
            assert!(matches!(model.screen(), Screen::Running(_, None)));
            assert!(!model.confirm(), "one answer for one question");

            let mut model = running();
            model.apply(SwitchEvent::Ask(question));
            assert!(model.cancel());
            assert_eq!(model.screen(), &Screen::List);
        }
    }

    #[test]
    fn no_new_switch_starts_until_the_cancelled_one_ends() {
        let mut model = running();
        model.apply(SwitchEvent::Wait(Duration::from_secs(60)));
        assert!(model.cancel());
        assert!(!model.can_start());
        model.apply(failed(SwitchError::WaitCancelled));
        assert_eq!(model.screen(), &Screen::List);
        assert!(model.can_start());

        let mut model = running();
        model.apply(SwitchEvent::Ask(Question::MatchOpen));
        assert!(model.cancel());
        assert!(!model.can_start(), "the thread did not end");
        assert_eq!(model.start("Main#EUW", Game::Lol), None);
        model.apply(failed(SwitchError::Declined));
        assert!(model.can_start());
    }

    #[test]
    fn a_cancel_that_comes_too_late_shows_the_true_step() {
        let mut model = running();
        model.apply(SwitchEvent::Wait(Duration::from_secs(60)));
        assert!(model.cancel());
        // The game closed before the switch looked at the cancel.
        model.apply(SwitchEvent::Step(SwitchStep::UnlockPrompt));
        assert!(matches!(model.screen(), Screen::Running(..)));
        assert_eq!(model.tray_state(), TrayState::Busy);
    }

    #[test]
    fn a_close_of_the_popup_cancels_a_question_but_not_a_step() {
        let mut model = running();
        model.apply(SwitchEvent::Ask(Question::MatchOpen));
        assert!(model.popup_closed(), "a question is cancelled");

        let mut model = running();
        model.apply(SwitchEvent::Wait(Duration::from_secs(60)));
        assert!(model.popup_closed(), "a wait is cancelled");

        let mut model = running();
        model.apply(SwitchEvent::Step(SwitchStep::ClosingClient));
        assert!(!model.popup_closed());
        assert!(matches!(model.screen(), Screen::Running(..)));
        // A problem after that waits for the next open of the popup.
        model.apply(failed(SwitchError::ClientStillRuns));
        assert_eq!(model.tray_state(), TrayState::Attention);
        assert!(model.message().is_some());
    }

    #[test]
    fn a_problem_can_start_the_same_switch_again() {
        let mut model = running();
        assert_eq!(model.try_again(), None);
        model.apply(failed(SwitchError::Cancelled));
        let target = model.try_again().expect("target");
        assert_eq!(target.account, "Smurf#TR");
        assert_eq!(target.game, Game::Valorant);
        assert!(matches!(model.screen(), Screen::Running(_, None)));
    }

    #[test]
    fn a_declined_switch_shows_no_problem() {
        for error in [SwitchError::Declined, SwitchError::WaitCancelled] {
            let mut model = running();
            model.apply(failed(error));
            assert_eq!(model.screen(), &Screen::List);
        }
    }

    #[test]
    fn the_list_closes_on_a_focus_loss_and_the_other_screens_do_not() {
        assert!(!list().stays_open());
        assert!(running().stays_open());
        let mut model = running();
        model.apply(failed(SwitchError::Cancelled));
        assert!(model.stays_open());
    }

    #[test]
    fn an_empty_and_an_unreadable_vault_show_a_message() {
        let mut model = PopupModel::default();
        assert_eq!(model.message().expect("message").title, "No accounts");
        model.set_accounts(Accounts::Unreadable(VaultError::Damaged));
        let message = model.message().expect("message");
        assert_eq!(message.title, "The accounts cannot be read");
        assert_eq!(
            message.text,
            "The vault file is damaged. No session changed."
        );
        assert_eq!(message.actions.len(), 1);
        assert_eq!(message.actions[0].action, Action::Close);
    }

    #[test]
    fn closing_any_mandatory_page_keeps_the_list_locked() {
        for page in [
            Page::Checking,
            Page::Windows,
            Page::Client,
            Page::Hello,
            Page::Game,
            Page::Ready,
            Page::Privacy,
            Page::Options,
            Page::Saving,
            Page::SaveFailed,
            Page::LoadFailed(crate::preferences::Error::Unsupported),
        ] {
            let mut model = list();
            model.preferences = Preferences::default();
            model.show_page(page);
            assert!(!model.popup_closed());
            assert!(!model.can_start());
            model.open_form();
            model.open_settings();
            assert_eq!(model.screen(), &Screen::Setup(page));
            if !matches!(page, Page::Options | Page::SaveFailed) {
                assert!(model.finish(true).is_none());
            }
        }
    }

    #[test]
    fn setup_needs_all_checks_before_it_can_skip_the_options() {
        let mut model = PopupModel::default();
        model.checks.hello = false;
        model.loaded(Preferences::default(), model.checks, false, false);
        assert_eq!(model.screen(), &Screen::Setup(Page::Hello));
        model.advance();
        assert!(model.finish(true).is_none());
        model.checks.hello = true;
        model.loaded(Preferences::default(), model.checks, false, false);
        assert_eq!(model.screen(), &Screen::Setup(Page::Ready));
        model.advance();
        assert_eq!(model.screen(), &Screen::Setup(Page::Privacy));
        assert!(model.finish(true).is_none());
        model.advance();
        assert!(model.back());
        assert_eq!(model.focus(), Some(Focus::Action(0)));
        model.advance();
        let values = model.finish(true).unwrap();
        assert!(values.setup_complete && values.automatic_updates);
        assert!(!values.send_reports);
        model.saved(None);
        assert!(!model.preferences.setup_complete);
        assert_eq!(model.screen(), &Screen::Setup(Page::SaveFailed));
        let retry = model.finish(false);
        model.saved(retry);
        assert_eq!(model.screen(), &Screen::Setup(Page::Complete));
        model.advance();
        assert_eq!(model.screen(), &Screen::List);
        assert!(model.can_start());
        model.loaded(values, model.checks, false, false);
        assert_eq!(model.screen(), &Screen::List);
    }

    #[test]
    fn a_recovery_notice_cannot_bypass_first_start() {
        let mut model = PopupModel::default();
        model.loaded(Preferences::default(), model.checks, true, false);
        model.advance();
        assert_eq!(model.screen(), &Screen::Setup(Page::Settings));
        model.back();
        assert_eq!(model.screen(), &Screen::Setup(Page::Ready));
        model.loaded(Preferences::default(), model.checks, true, false);
        model.popup_closed();
        assert_eq!(model.screen(), &Screen::Setup(Page::Ready));
    }

    #[test]
    fn an_existing_vault_opens_the_list_without_a_second_setup() {
        let mut model = list();
        model.loaded(model.preferences, model.checks, false, true);
        assert_eq!(model.screen(), &Screen::Setup(Page::Existing));
        let previous = model.accounts.clone();
        model.advance();
        assert_eq!(model.accounts, previous);
        assert!(model.can_start());
    }

    #[test]
    fn the_gear_comes_before_quit_and_back_restores_focus() {
        for mut model in [PopupModel::default(), list()] {
            for focus in [Focus::Close, Focus::Quit, Focus::Settings] {
                model.move_focus(Move::Previous);
                assert_eq!(model.focus(), Some(focus));
            }
            model.open_settings();
            assert!(!model.can_start());
            model.move_focus(Move::Next);
            assert_eq!(model.focus(), Some(Focus::Action(0)));
            assert!(model.back());
            assert_eq!(model.focus(), Some(Focus::Settings));
            model.move_focus(Move::Previous);
            assert_eq!(model.focus(), Some(Focus::Add));
        }
    }

    #[test]
    fn a_missing_game_has_no_keyboard_or_mouse_action() {
        let mut model = list();
        model.checks.games.lol = false;
        assert!(model.start("Main", Game::Lol).is_none());
        model.move_focus(Move::Down);
        assert_eq!(model.focus(), Some(Focus::Game(0, Game::Valorant)));
        model.move_focus(Move::Left);
        assert_eq!(model.focus(), Some(Focus::Menu(0)));
        assert!(model.start("Main", Game::Valorant).is_some());
    }

    #[test]
    fn the_arrow_keys_move_in_the_list() {
        let mut model = list();
        assert_eq!(model.focus(), None);
        for (direction, expected) in [
            (Move::Down, Focus::Game(0, Game::Lol)),
            (Move::Right, Focus::Game(0, Game::Valorant)),
            (Move::Down, Focus::Game(1, Game::Valorant)),
            (Move::Left, Focus::Game(1, Game::Lol)),
            (Move::Left, Focus::Menu(1)),
            (Move::Right, Focus::Game(1, Game::Lol)),
            (Move::Down, Focus::Add),
            (Move::Right, Focus::Settings),
            (Move::Right, Focus::Quit),
            (Move::Up, Focus::Game(1, Game::Valorant)),
            (Move::Up, Focus::Game(0, Game::Valorant)),
            (Move::Up, Focus::Close),
            (Move::Next, Focus::Game(0, Game::Lol)),
            (Move::Previous, Focus::Close),
        ] {
            model.move_focus(direction);
            assert_eq!(model.focus(), Some(expected), "{direction:?}");
        }
    }

    #[test]
    fn the_keys_reach_each_button_of_a_message() {
        let mut model = running();
        model.apply(SwitchEvent::Ask(Question::MatchOpen));
        for expected in [
            Focus::Action(0),
            Focus::Action(1),
            Focus::Close,
            Focus::Action(0),
        ] {
            model.move_focus(Move::Next);
            assert_eq!(model.focus(), Some(expected));
        }
    }

    #[test]
    fn a_new_time_of_the_wait_keeps_the_focus() {
        let mut model = running();
        model.apply(SwitchEvent::Wait(Duration::from_secs(60)));
        model.move_focus(Move::Next);
        model.apply(SwitchEvent::Wait(Duration::from_secs(59)));
        assert_eq!(model.focus(), Some(Focus::Action(0)));
    }

    #[test]
    fn during_a_step_the_keys_reach_only_the_close_button() {
        let mut model = running();
        model.move_focus(Move::Down);
        assert_eq!(model.focus(), Some(Focus::Close));
    }

    // ------------------------------------------------------- the account list

    fn ended(end: WorkEnd) -> SwitchEvent {
        SwitchEvent::WorkEnd(end)
    }

    fn save_failed(error: SaveError) -> SwitchEvent {
        ended(WorkEnd::Failed(WorkError::Save {
            error,
            close_began: false,
        }))
    }

    #[test]
    fn an_account_goes_from_the_form_into_the_list() {
        let mut model = list();
        model.open_form();
        assert_eq!(model.focus(), Some(Focus::Name));
        assert!(model.stays_open());
        assert!(!model.can_use_name(), "the name is empty");
        assert_eq!(model.submit(), None);
        model.set_name("  Alt#EUW ");
        assert_eq!(model.submit(), Some(Work::Add("Alt#EUW".to_owned())));
        assert_eq!(model.submit(), None, "one save at a time");
        assert_eq!(model.tray_state(), TrayState::Busy);

        model.apply(SwitchEvent::WorkStep(WorkStep::Save(
            SaveStep::ClosingClient,
        )));
        assert!(!model.can_quit());
        assert!(!model.popup_closed());
        assert!(matches!(model.screen(), Screen::Working(..)));
        model.apply(ended(WorkEnd::Finished(WorkResult::Saved(
            HiddenName("Alt#EUW".to_owned()),
            SaveKind::Added,
        ))));
        assert!(matches!(model.screen(), Screen::Saved(name, _) if name == "Alt#EUW"));
        assert!(model.can_start() && model.can_quit());
    }

    #[test]
    fn the_name_of_another_account_is_not_good() {
        let mut model = list();
        model.open_form();
        model.set_name("Smurf#TR ");
        assert!(model.name_in_use() && !model.can_use_name());
        // The keys do not reach a button that is off.
        model.move_focus(Move::Next);
        assert_eq!(model.focus(), Some(Focus::Action(1)));
    }

    #[test]
    fn a_rename_keeps_its_own_name_and_refuses_the_other() {
        let mut model = list();
        model.open_menu(0);
        model.choose(MenuItem::Rename);
        assert_eq!(model.name(), Some("Main#EUW"));
        assert!(!model.stays_open(), "a click in another place ends it");
        model.set_name("Smurf#TR");
        assert!(model.name_in_use());
        model.set_name("Main#EUW");
        assert!(model.can_use_name());
        assert_eq!(model.submit(), None, "the same name is no change");
        assert_eq!(model.screen(), &Screen::List);

        model.open_menu(0);
        model.choose(MenuItem::Rename);
        model.set_name("First");
        let work = Work::Rename {
            from: "Main#EUW".to_owned(),
            to: "First".to_owned(),
        };
        assert_eq!(model.submit(), Some(work));
        assert_eq!(model.busy_account(), Some("Main#EUW"));
        model.apply(ended(WorkEnd::Finished(WorkResult::Renamed)));
        assert_eq!(model.screen(), &Screen::List);
    }

    #[test]
    fn a_remove_needs_one_answer() {
        let mut model = list();
        model.open_menu(1);
        model.choose(MenuItem::Remove);
        assert_eq!(model.actions()[0].action, Action::Remove);
        assert!(!model.cancel(), "no switch waits for the answer");
        assert_eq!(model.screen(), &Screen::List);

        model.open_menu(1);
        model.choose(MenuItem::Remove);
        assert_eq!(model.submit(), Some(Work::Remove("Smurf#TR".to_owned())));
    }

    #[test]
    fn a_failed_change_can_start_again_or_go_back() {
        let mut model = list();
        model.open_form();
        model.set_name("Alt#EUW");
        let work = model.submit();
        model.apply(save_failed(SaveError::NotSignedIn));
        assert_eq!(model.tray_state(), TrayState::Attention);
        assert_eq!(model.header(), Header::Title("Add account"));
        assert_eq!(model.try_again(), None, "this is not a switch");
        assert_eq!(model.try_work_again(), work);
        model.apply(save_failed(SaveError::LolClientOpen));
        assert!(!model.cancel());
        assert_eq!(model.screen(), &Screen::List);
        assert_eq!(model.tray_state(), TrayState::Normal);
    }

    #[test]
    fn the_menu_opens_only_at_rest_and_takes_the_keys() {
        let mut model = running();
        model.open_menu(0);
        assert_eq!(model.menu(), None);

        let mut model = list();
        model.open_menu(9);
        assert_eq!(model.menu(), None, "no such row");
        model.open_menu(1);
        for item in [MenuItem::Rename, MenuItem::Remove, MenuItem::Rename] {
            model.move_focus(Move::Down);
            assert_eq!(model.focus(), Some(Focus::Item(item)));
        }
        assert!(model.close_menu());
        assert_eq!(model.focus(), Some(Focus::Menu(1)));
        assert!(!model.close_menu());
    }

    #[test]
    fn a_close_of_the_popup_drops_a_form() {
        for open in [
            |model: &mut PopupModel| model.open_form(),
            |model: &mut PopupModel| {
                model.open_menu(0);
                model.choose(MenuItem::Rename);
            },
            |model: &mut PopupModel| {
                model.open_menu(0);
                model.choose(MenuItem::Remove);
            },
        ] {
            let mut model = list();
            open(&mut model);
            assert_ne!(model.screen(), &Screen::List);
            assert!(!model.popup_closed());
            assert_eq!(model.screen(), &Screen::List);
        }
    }

    #[test]
    fn a_switch_that_needs_the_active_account_leads_to_the_form() {
        let mut model = running();
        model.apply(failed(SwitchError::ActiveNotInVault));
        assert_eq!(model.actions()[0].action, Action::AddAccount);
        model.open_form();
        assert!(matches!(model.screen(), Screen::Adding(_)));
    }

    // ------------------------------------------------ the recovery

    fn record() -> crate::work::Expired {
        crate::work::Expired {
            id: AccountId::from_bytes([1; 16]),
            expected: Arc::new(Puuid::parse("synthetic-puuid").expect("a good PUUID")),
        }
    }

    fn dead_end() -> SwitchEvent {
        SwitchEvent::End(SwitchEnd::Finished(SwitchOutcome {
            sign_in: SignInResult::DeadSession,
            outgoing: OutgoingSave::Saved,
            forced_stop: false,
        }))
    }

    /// A switch that ended with a dead session, with its record.
    fn dead_switch() -> PopupModel {
        let mut model = running();
        model.apply(SwitchEvent::Expired(record()));
        model.apply(dead_end());
        model
    }

    /// A recovery that waits for the sign-in.
    fn recovering() -> PopupModel {
        let mut model = dead_switch();
        assert!(model.begin_recovery().is_some());
        model
    }

    fn manual(step: ManualStep) -> SwitchEvent {
        SwitchEvent::WorkStep(WorkStep::Manual(step))
    }

    const LEFT: Duration = Duration::from_secs(30);

    #[test]
    fn a_recovery_starts_only_after_a_dead_session_with_a_record() {
        // No record.
        let mut model = running();
        model.apply(dead_end());
        assert!(matches!(model.screen(), Screen::Problem(..)));
        assert_eq!(model.begin_recovery(), None);
        assert_eq!(model.dead_game("Smurf#TR"), None);

        // A record, but another result.
        let mut model = running();
        model.apply(SwitchEvent::Expired(record()));
        model.apply(SwitchEvent::End(SwitchEnd::Finished(SwitchOutcome {
            sign_in: SignInResult::OtherAccount,
            outgoing: OutgoingSave::Saved,
            forced_stop: false,
        })));
        assert_eq!(model.begin_recovery(), None);
        assert_eq!(model.dead_game("Smurf#TR"), None);

        // A record and a dead session.
        let mut model = dead_switch();
        let work = model.begin_recovery().expect("work");
        assert!(matches!(
            &work,
            Work::Recover { name, game: Game::Valorant, .. } if name == "Smurf#TR"
        ));
        assert!(matches!(
            model.screen(),
            Screen::Working(Work::Recover { .. }, None)
        ));
        assert_eq!(model.dead_game("Smurf#TR"), Some(Game::Valorant));
        assert!(!model.can_start());
        // The model gives the record only one time.
        assert_eq!(model.begin_recovery(), None);
    }

    #[test]
    fn a_new_switch_drops_the_old_record() {
        let mut model = running();
        model.apply(SwitchEvent::Expired(record()));
        model.apply(failed(SwitchError::Cancelled));
        assert!(model.try_again().is_some());
        model.apply(dead_end());
        assert_eq!(
            model.begin_recovery(),
            None,
            "the record was for the old run"
        );
    }

    #[test]
    fn the_user_can_cancel_a_recovery_only_before_the_gesture() {
        let mut model = recovering();
        assert!(model.can_cancel_recovery(), "before the first step");
        for step in [
            ManualStep::SignIn(LEFT),
            ManualStep::SecondFactor(LEFT),
            ManualStep::Notice(LEFT),
        ] {
            model.apply(manual(step));
            assert!(model.can_cancel_recovery(), "{step:?}");
        }
        for step in [
            WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 1 }),
            WorkStep::Save(SaveStep::ClosingClient),
            WorkStep::Save(SaveStep::Writing),
            WorkStep::Reopening(true),
        ] {
            model.apply(SwitchEvent::WorkStep(step));
            assert!(!model.can_cancel_recovery(), "{step:?}");
            model.cancel_recovery();
            assert!(matches!(model.screen(), Screen::Working(..)), "{step:?}");
        }
    }

    #[test]
    fn a_cancel_of_a_recovery_keeps_the_dead_mark() {
        let mut model = recovering();
        model.apply(manual(ManualStep::SignIn(LEFT)));
        model.cancel_recovery();
        assert_eq!(model.screen(), &Screen::List);
        assert_eq!(model.tray_state(), TrayState::Normal);
        assert_eq!(model.dead_game("Smurf#TR"), Some(Game::Valorant));
        assert!(!model.can_start(), "the thread has not ended");
        // A late step does not bring the screen back.
        model.apply(manual(ManualStep::SignIn(LEFT)));
        assert_eq!(model.screen(), &Screen::List);
        model.apply(ended(WorkEnd::Failed(WorkError::Manual(
            ManualError::Cancelled,
        ))));
        assert_eq!(model.screen(), &Screen::List);
        assert!(model.can_start());
        assert_eq!(model.dead_game("Smurf#TR"), Some(Game::Valorant));
        // The sign-in button of the row starts the switch with the same game.
        assert!(model.start("Smurf#TR", Game::Valorant).is_some());
    }

    fn restart_end(
        save: crate::work::SaveResult,
        result: Reopen,
        game: Option<Game>,
    ) -> SwitchEvent {
        ended(WorkEnd::Finished(WorkResult::Restart(
            crate::work::Restart::synthetic(save, result, game),
        )))
    }

    fn saved_ok(kind: SaveKind) -> crate::work::SaveResult {
        Ok((HiddenName("Smurf#TR".to_owned()), kind))
    }

    #[test]
    fn a_retry_after_a_restart_never_saves_a_second_time() {
        let signed_in = Reopen::Started(SignInResult::SignedIn);
        // A save that worked, with a result that is not good.
        for result in [
            Reopen::Failed,
            Reopen::Started(SignInResult::NotKnown),
            Reopen::Started(SignInResult::OtherAccount),
            Reopen::Started(SignInResult::DeadSession),
        ] {
            let mut model = recovering();
            model.apply(restart_end(
                saved_ok(SaveKind::Replaced),
                result,
                Some(Game::Valorant),
            ));
            assert!(
                matches!(model.screen(), Screen::WorkProblem(..)),
                "{result:?}"
            );
            assert_eq!(model.tray_state(), TrayState::Attention);
            let work = model.try_work_again().expect("work");
            assert!(matches!(work, Work::Check(..)), "{result:?}");
        }
        // A failed save, and Riot Client did not reopen: only open it again.
        let mut model = recovering();
        model.apply(restart_end(
            Err(SaveError::SessionNotRenewed),
            Reopen::Failed,
            Some(Game::Valorant),
        ));
        assert!(matches!(model.try_work_again(), Some(Work::Check(..))));
        // A failed save with a client that runs: wait for a new sign-in.
        let mut model = recovering();
        model.apply(restart_end(
            Err(SaveError::SessionNotRenewed),
            Reopen::Started(SignInResult::DeadSession),
            Some(Game::Valorant),
        ));
        assert!(matches!(model.try_work_again(), Some(Work::Recover { .. })));
        // A saved Add that did not sign in: check, never add again.
        let mut model = list();
        model.open_form();
        model.set_name("Alt#EUW");
        assert!(model.submit().is_some());
        model.apply(restart_end(
            saved_ok(SaveKind::Added),
            Reopen::Started(SignInResult::NotKnown),
            None,
        ));
        let work = model.try_work_again().expect("work");
        let Work::Check(previous, restart) = work else {
            panic!("a check");
        };
        assert_eq!(*previous, Work::Add("Alt#EUW".to_owned()));
        assert!(restart.saved());
        // The check ends well: the same result as a good save.
        model.apply(restart_end(saved_ok(SaveKind::Added), signed_in, None));
        assert!(
            matches!(model.screen(), Screen::Saved(name, SaveKind::Added) if name == "Smurf#TR")
        );
    }

    #[test]
    fn a_recovery_that_ended_well_closes_like_a_good_save() {
        let mut model = recovering();
        model.apply(restart_end(
            saved_ok(SaveKind::Replaced),
            Reopen::Started(SignInResult::SignedIn),
            Some(Game::Valorant),
        ));
        assert!(matches!(model.screen(), Screen::Done(target)
                if target.account == "Smurf#TR" && target.game == Game::Valorant));
        assert_eq!(model.tray_state(), TrayState::Normal, "no red dot");
        assert_eq!(model.dead_game("Smurf#TR"), None, "the mark is gone");
        assert!(model.can_start());
        // The popup closes this screen at once, when nobody looks.
        assert!(!model.popup_closed());
        assert_eq!(model.screen(), &Screen::List);
    }

    #[test]
    fn an_error_or_a_partial_result_of_a_recovery_stays() {
        let ends = [
            restart_end(
                Err(SaveError::SessionNotRenewed),
                Reopen::Started(SignInResult::SignedIn),
                Some(Game::Valorant),
            ),
            restart_end(
                saved_ok(SaveKind::Replaced),
                Reopen::Failed,
                Some(Game::Valorant),
            ),
            ended(WorkEnd::Failed(WorkError::Manual(
                ManualError::WrongAccount,
            ))),
            ended(WorkEnd::Failed(WorkError::Manual(ManualError::Timeout))),
            save_failed(SaveError::Cancelled),
        ];
        for end in ends {
            let mut model = recovering();
            model.apply(end.clone());
            assert!(matches!(model.screen(), Screen::WorkProblem(..)), "{end:?}");
            assert_eq!(model.tray_state(), TrayState::Attention, "{end:?}");
        }
    }

    #[test]
    fn the_dead_mark_follows_the_account_through_the_list() {
        let mut model = recovering();
        model.apply(manual(ManualStep::SignIn(LEFT)));
        model.cancel_recovery();
        model.apply(ended(WorkEnd::Failed(WorkError::Manual(
            ManualError::Cancelled,
        ))));
        // A rename moves the mark.
        model.open_menu(1);
        model.choose(MenuItem::Rename);
        model.set_name("Second#TR");
        assert!(matches!(model.submit(), Some(Work::Rename { .. })));
        model.apply(ended(WorkEnd::Finished(WorkResult::Renamed)));
        model.set_accounts(Accounts::Names(vec![
            "Main#EUW".to_owned(),
            "Second#TR".to_owned(),
        ]));
        assert_eq!(model.dead_game("Second#TR"), Some(Game::Valorant));
        assert_eq!(model.dead_game("Smurf#TR"), None);
        // A list that has the account keeps the mark. A list without it
        // drops the mark.
        model.set_accounts(Accounts::Unreadable(VaultError::Damaged));
        assert_eq!(model.dead_game("Second#TR"), Some(Game::Valorant));
        model.set_accounts(Accounts::Names(vec!["Main#EUW".to_owned()]));
        assert_eq!(model.dead_game("Second#TR"), None);
    }

    #[test]
    fn a_remove_drops_the_dead_mark() {
        let mut model = recovering();
        model.cancel_recovery();
        model.apply(ended(WorkEnd::Failed(WorkError::Manual(
            ManualError::Cancelled,
        ))));
        model.open_menu(1);
        model.choose(MenuItem::Remove);
        assert!(matches!(model.submit(), Some(Work::Remove(_))));
        model.apply(ended(WorkEnd::Finished(WorkResult::Removed)));
        model.set_accounts(Accounts::Names(vec!["Main#EUW".to_owned()]));
        assert_eq!(model.dead_game("Smurf#TR"), None);
    }

    #[test]
    fn the_tray_icon_asks_for_the_user_while_the_app_waits_for_a_sign_in() {
        let mut model = recovering();
        assert_eq!(model.tray_state(), TrayState::Busy, "before the first step");
        for step in [
            ManualStep::SignIn(LEFT),
            ManualStep::SecondFactor(LEFT),
            ManualStep::Notice(LEFT),
        ] {
            model.apply(manual(step));
            assert_eq!(model.tray_state(), TrayState::Attention, "{step:?}");
        }
        for step in [
            WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 1 }),
            WorkStep::Save(SaveStep::ClosingClient),
            WorkStep::Save(SaveStep::Writing),
            WorkStep::Reopening(true),
        ] {
            model.apply(SwitchEvent::WorkStep(step));
            assert_eq!(model.tray_state(), TrayState::Busy, "{step:?}");
        }
        // Another change that waits for a gesture is only busy.
        let mut other = list();
        other.open_form();
        other.set_name("Alt#EUW");
        other.submit();
        other.apply(SwitchEvent::WorkStep(WorkStep::Unlock));
        assert_eq!(other.tray_state(), TrayState::Busy);
    }

    #[test]
    fn the_app_can_quit_during_the_wait_and_the_reopen() {
        let mut model = recovering();
        for (step, can_quit) in [
            (WorkStep::Manual(ManualStep::SignIn(LEFT)), true),
            (WorkStep::Manual(ManualStep::Notice(LEFT)), true),
            (
                WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 1 }),
                true,
            ),
            (WorkStep::Save(SaveStep::ClosingClient), false),
            (WorkStep::Save(SaveStep::WaitingForExit), false),
            (WorkStep::Save(SaveStep::ReadingFiles), false),
            (WorkStep::Save(SaveStep::Writing), false),
            (WorkStep::Reopening(true), true),
        ] {
            model.apply(SwitchEvent::WorkStep(step));
            assert_eq!(model.can_quit(), can_quit, "{step:?}");
        }
    }

    /// A model that has the dead mark for `Smurf#TR`, with no thread.
    fn marked() -> PopupModel {
        let mut model = recovering();
        model.apply(manual(ManualStep::SignIn(LEFT)));
        model.cancel_recovery();
        model.apply(ended(WorkEnd::Failed(WorkError::Manual(
            ManualError::Cancelled,
        ))));
        model
    }

    fn owner_of(model: &PopupModel, name: &str) -> Option<String> {
        model
            .dead_owner(name)
            .map(|owner| owner.expose().to_owned())
    }

    #[test]
    fn the_dead_mark_keeps_the_account_of_the_record() {
        let model = marked();
        assert_eq!(
            owner_of(&model, "Smurf#TR").as_deref(),
            Some("synthetic-puuid")
        );
        assert_eq!(owner_of(&model, "Main#EUW"), None);
        // The debug text of the model does not show the value.
        assert!(!format!("{model:?}").contains("synthetic-puuid"));
    }

    #[test]
    fn the_owner_follows_a_rename_and_goes_with_the_mark() {
        // A rename.
        let mut model = marked();
        model.open_menu(1);
        model.choose(MenuItem::Rename);
        model.set_name("Second#TR");
        assert!(model.submit().is_some());
        model.apply(ended(WorkEnd::Finished(WorkResult::Renamed)));
        assert_eq!(owner_of(&model, "Smurf#TR"), None);
        assert_eq!(
            owner_of(&model, "Second#TR").as_deref(),
            Some("synthetic-puuid")
        );
        // A remove.
        let mut model = marked();
        model.open_menu(1);
        model.choose(MenuItem::Remove);
        assert!(model.submit().is_some());
        model.apply(ended(WorkEnd::Finished(WorkResult::Removed)));
        model.set_accounts(Accounts::Names(vec!["Main#EUW".to_owned()]));
        assert_eq!(owner_of(&model, "Smurf#TR"), None);
        // A list without the account.
        let mut model = marked();
        model.set_accounts(Accounts::Names(vec!["Main#EUW".to_owned()]));
        assert_eq!(owner_of(&model, "Smurf#TR"), None);
        // A good end of the recovery.
        let mut model = recovering();
        model.apply(restart_end(
            saved_ok(SaveKind::Replaced),
            Reopen::Started(SignInResult::SignedIn),
            Some(Game::Valorant),
        ));
        assert_eq!(owner_of(&model, "Smurf#TR"), None);
    }

    #[test]
    fn a_good_switch_of_another_row_leaves_the_mark_and_answers_nothing() {
        let mut model = marked();
        let target = model.start("Main#EUW", Game::Lol).expect("target");
        assert_eq!(target.account, "Main#EUW");
        model.apply(SwitchEvent::End(SwitchEnd::Finished(SwitchOutcome {
            sign_in: SignInResult::SignedIn,
            outgoing: OutgoingSave::Saved,
            forced_stop: false,
        })));
        assert!(matches!(model.screen(), Screen::Done(_)));
        assert_eq!(model.dead_game("Smurf#TR"), Some(Game::Valorant));
        assert!(model.dead_owner("Smurf#TR").is_some());
        // The question of a later switch shows: the model never answers.
        model.popup_closed();
        model.start("Smurf#TR", Game::Valorant).expect("target");
        model.apply(SwitchEvent::Ask(Question::SessionDead));
        assert!(matches!(model.screen(), Screen::Asking(..)));
    }

    #[test]
    fn a_saved_recovery_that_ends_at_the_sign_in_keeps_the_mark() {
        let mut model = recovering();
        model.apply(restart_end(
            saved_ok(SaveKind::Replaced),
            Reopen::Started(SignInResult::DeadSession),
            Some(Game::Valorant),
        ));
        assert!(matches!(model.screen(), Screen::WorkProblem(..)));
        assert_eq!(model.dead_game("Smurf#TR"), Some(Game::Valorant));
        assert!(model.dead_owner("Smurf#TR").is_some());
        // Other saved results drop the mark, as before.
        for result in [
            Reopen::Failed,
            Reopen::NotAttempted,
            Reopen::Started(SignInResult::NotKnown),
            Reopen::Started(SignInResult::OtherAccount),
        ] {
            let mut model = recovering();
            model.apply(restart_end(
                saved_ok(SaveKind::Replaced),
                result,
                Some(Game::Valorant),
            ));
            assert_eq!(model.dead_game("Smurf#TR"), None, "{result:?}");
        }
    }

    fn title(model: &PopupModel) -> &'static str {
        match model.header() {
            Header::Title(text) => text,
            Header::App | Header::Target(_) => "",
        }
    }

    #[test]
    fn the_header_of_a_recovery_changes_at_the_gesture() {
        let mut model = recovering();
        assert_eq!(title(&model), ui_text::RECOVER, "before the first step");
        for step in [
            ManualStep::SignIn(LEFT),
            ManualStep::SecondFactor(LEFT),
            ManualStep::Notice(LEFT),
        ] {
            model.apply(manual(step));
            assert_eq!(title(&model), ui_text::RECOVER, "{step:?}");
        }
        for step in [
            WorkStep::Save(SaveStep::UnlockPrompt { prompt: 1, of: 1 }),
            WorkStep::Save(SaveStep::ClosingClient),
            WorkStep::Save(SaveStep::Writing),
            WorkStep::Reopening(true),
        ] {
            model.apply(SwitchEvent::WorkStep(step));
            assert_eq!(title(&model), ui_text::SAVE_SESSION, "{step:?}");
        }
    }

    #[test]
    fn the_header_of_a_recovery_problem_follows_the_failure() {
        for error in [
            WorkError::Manual(ManualError::WrongAccount),
            WorkError::Manual(ManualError::Timeout),
        ] {
            let mut model = recovering();
            model.apply(ended(WorkEnd::Failed(error)));
            assert_eq!(title(&model), ui_text::RECOVER, "{error:?}");
        }
        for end in [
            save_failed(SaveError::Cancelled),
            restart_end(
                saved_ok(SaveKind::Replaced),
                Reopen::Failed,
                Some(Game::Valorant),
            ),
        ] {
            let mut model = recovering();
            model.apply(end.clone());
            assert_eq!(title(&model), ui_text::SAVE_SESSION, "{end:?}");
        }
    }
}
