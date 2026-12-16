//! The state of the popup, with no GPUI and no Windows call.
//!
//! The view draws a [`PopupModel`]. The clicks, the keys and the events of the
//! switch change it. The model also tells what the view must do with the
//! popup: keep it open, or close it.

use std::time::Duration;

use bladesurge_core::riot::launch::Game;
use bladesurge_core::riot::prompts::Question;
use bladesurge_core::riot::switch::{SwitchError, SwitchOutcome, SwitchStep};
use bladesurge_core::vault::VaultError;

use crate::switch_parts::RunError;
use crate::ui_text::{self, Message};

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

/// A message from the switch to the popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchEvent {
    /// A step starts.
    Step(SwitchStep),
    /// A game is open. The time is the time that is left.
    Wait(Duration),
    /// The switch asks and waits for the answer.
    Ask(Question),
    /// The switch ended.
    End(SwitchEnd),
}

/// What a button of a message does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Answer "yes" to the question.
    Confirm,
    /// Cancel the question or the wait.
    Cancel,
    /// Start the same switch again.
    TryAgain,
    /// Go back to the list and close the popup.
    Close,
    /// Open the sign-in options of Windows.
    OpenSettings,
    /// Stop the app.
    Quit,
}

/// What the popup shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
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
}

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
    /// The button "Quit" of the footer.
    Quit,
    /// A button of a message. The number is the position.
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
    screen: Screen,
    /// The thread of a switch runs. It can run a short time after a cancel.
    task_runs: bool,
    focus: Option<Focus>,
}

impl Default for PopupModel {
    fn default() -> Self {
        Self {
            accounts: Accounts::Names(Vec::new()),
            screen: Screen::List,
            task_runs: false,
            focus: None,
        }
    }
}

impl PopupModel {
    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub fn accounts(&self) -> &Accounts {
        &self.accounts
    }

    pub fn focus(&self) -> Option<Focus> {
        self.focus
    }

    /// Take the keyboard focus away.
    pub fn clear_focus(&mut self) {
        self.focus = None;
    }

    /// Put the accounts of the vault into the list.
    pub fn set_accounts(&mut self, accounts: Accounts) {
        self.accounts = accounts;
        self.focus = None;
    }

    /// Tell if a click on a game button starts a switch now.
    pub fn can_start(&self) -> bool {
        !self.task_runs && matches!(self.screen, Screen::List | Screen::Done(_))
    }

    /// Start a switch. Give the target, or `None` when a switch runs.
    pub fn start(&mut self, account: &str, game: Game) -> Option<Target> {
        if !self.can_start() {
            return None;
        }
        Some(self.run(Target {
            account: account.to_owned(),
            game,
        }))
    }

    fn run(&mut self, target: Target) -> Target {
        self.screen = Screen::Running(target.clone(), None);
        self.task_runs = true;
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

    /// Use an event of the switch.
    pub fn apply(&mut self, event: SwitchEvent) {
        if !self.task_runs {
            return;
        }
        if let SwitchEvent::End(end) = event {
            self.task_runs = false;
            self.end(end);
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
            SwitchEvent::End(_) => return,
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
            Screen::Done(target)
        } else {
            Screen::Problem(target, end)
        };
    }

    /// The account and the game of the screen.
    pub fn target(&self) -> Option<&Target> {
        match &self.screen {
            Screen::List => None,
            Screen::Running(target, _)
            | Screen::Waiting(target, _)
            | Screen::Asking(target, _)
            | Screen::Problem(target, _)
            | Screen::Done(target) => Some(target),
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

    /// Cancel the question or the wait. Give true when one was open. The
    /// caller then tells it to the switch.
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
            _ => false,
        }
    }

    /// The popup closes. A question or a wait is then cancelled: the result
    /// is true, and the caller tells it to the switch. A step continues.
    pub fn popup_closed(&mut self) -> bool {
        self.focus = None;
        match self.screen {
            Screen::Asking(..) | Screen::Waiting(..) => self.cancel(),
            Screen::Problem(..) | Screen::Done(_) => {
                self.screen = Screen::List;
                false
            }
            Screen::List | Screen::Running(..) => false,
        }
    }

    /// Tell if the popup stays open when it loses the focus.
    pub fn stays_open(&self) -> bool {
        !matches!(self.screen, Screen::List)
    }

    /// Tell if the menu of the tray icon has "Quit" on. It is off while the
    /// session files change. The `QuitGate` makes the last decision.
    pub fn can_quit(&self) -> bool {
        !matches!(
            self.screen,
            Screen::Running(
                _,
                Some(SwitchStep::ClosingClient | SwitchStep::RestoringSession)
            )
        )
    }

    /// The state of the tray icon.
    pub fn tray_state(&self) -> TrayState {
        match self.screen {
            // A question can come after a close of the popup. The red dot then
            // tells that the switch needs an answer.
            Screen::Problem(..) | Screen::Asking(..) => TrayState::Attention,
            Screen::Running(..) | Screen::Waiting(..) => TrayState::Busy,
            Screen::List | Screen::Done(_) => TrayState::Normal,
        }
    }

    /// The message of the screen, if the screen is a message.
    pub fn message(&self) -> Option<Message> {
        match &self.screen {
            Screen::Waiting(..) => Some(ui_text::game_open()),
            Screen::Asking(_, question) => Some(ui_text::question(*question)),
            Screen::Problem(target, end) => Some(ui_text::problem(end, &target.account)),
            Screen::Running(..) | Screen::Done(_) => None,
            Screen::List => match &self.accounts {
                Accounts::Names(names) if names.is_empty() => Some(ui_text::no_accounts()),
                Accounts::Names(_) => None,
                // "Try again" needs a switch, and there is none.
                Accounts::Unreadable(error) => {
                    let end = SwitchEnd::Failed(RunError::Switch(SwitchError::Vault(*error)));
                    Some(ui_text::problem(&end, "").with_only_close())
                }
            },
        }
    }

    // ------------------------------------------------------------ keyboard

    /// The controls of the screen, in the order of the Tab key.
    fn controls(&self) -> Vec<Focus> {
        let mut controls = Vec::new();
        if let Some(message) = self.message() {
            controls.extend((0..message.actions.len()).map(Focus::Action));
        } else if self.can_start()
            && let Accounts::Names(names) = &self.accounts
        {
            for row in 0..names.len() {
                controls.push(Focus::Game(row, Game::Lol));
                controls.push(Focus::Game(row, Game::Valorant));
            }
            // The result of a switch takes the place of the footer.
            if matches!(self.screen, Screen::List) {
                controls.push(Focus::Quit);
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
        self.focus = Some(match (controls[at], direction) {
            (_, Move::Next) => next,
            (_, Move::Previous) => previous,
            (Focus::Game(row, _), Move::Left) => Focus::Game(row, Game::Lol),
            (Focus::Game(row, _), Move::Right) => Focus::Game(row, Game::Valorant),
            (Focus::Game(row, game), Move::Down) => {
                let below = Focus::Game(row + 1, game);
                let after_the_rows = controls
                    .iter()
                    .find(|control| !matches!(control, Focus::Game(..)));
                if controls.contains(&below) {
                    below
                } else {
                    *after_the_rows.unwrap_or(&below)
                }
            }
            (Focus::Game(0, _), Move::Up) => Focus::Close,
            (Focus::Game(row, game), Move::Up) => Focus::Game(row - 1, game),
            (_, Move::Down | Move::Right) => next,
            (_, Move::Up | Move::Left) => previous,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bladesurge_core::riot::launch::SignInResult;
    use bladesurge_core::riot::switch::OutgoingSave;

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
        assert_eq!(message.title, "The vault cannot be opened");
        assert_eq!(message.actions.len(), 1);
        assert_eq!(message.actions[0].action, Action::Close);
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
            (Move::Down, Focus::Quit),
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
}
