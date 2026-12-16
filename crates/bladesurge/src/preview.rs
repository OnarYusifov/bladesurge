//! The preview of the popup, only in the debug program.
//!
//! `--popup-preview <screen>` opens the popup with synthetic accounts, so that
//! a person or an agent can compare it with `DESIGN.md`. It does not read the
//! vault, it does not touch Riot Client, and it makes no tray icon. It does
//! not start while a game runs. It ends after some seconds.

use std::time::Duration;

use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::launch::{Game, SignInResult};
use bladesurge_core::riot::process::{ProcessSource, running_games};
use bladesurge_core::riot::prompts::{Question, SwitchPrompts};
use bladesurge_core::riot::switch::{
    OutgoingSave, SwitchError, SwitchObserver, SwitchOutcome, SwitchStep,
};
use bladesurge_core::vault::VaultError;

use crate::popup::Backend;
use crate::popup_model::{Accounts, Move, PopupModel, SwitchEnd, SwitchEvent, Target};
use crate::processes::ToolhelpProcesses;
use crate::switch_parts::RunError;

/// The time that the preview stays open.
pub const PREVIEW_TIME: Duration = Duration::from_secs(6);

/// The work of the preview: synthetic names, and a switch that does nothing.
pub const BACKEND: Backend = Backend { accounts, switch };

fn accounts() -> Accounts {
    Accounts::Names(
        ["Main#EUW", "Smurf#TR", "Alt#EUW"]
            .map(str::to_owned)
            .into(),
    )
}

fn switch(
    _: &Target,
    _: &dyn SwitchPrompts,
    _: &dyn SwitchObserver,
) -> Result<SwitchOutcome, RunError> {
    Err(RunError::Switch(SwitchError::Cancelled))
}

/// Tell if the preview can open: no game runs, and the list of the processes
/// can be read.
pub fn can_open() -> bool {
    ToolhelpProcesses
        .list()
        .is_ok_and(|list| running_games(&list, &RiotConfig::default()).is_empty())
}

/// Make the state for a screen. `None` is an unknown name.
pub fn model(screen: &str) -> Option<PopupModel> {
    let mut model = PopupModel::default();
    model.set_accounts(accounts());
    let step = |step| Some(SwitchEvent::Step(step));
    let failed = |error| Some(SwitchEvent::End(SwitchEnd::Failed(RunError::Switch(error))));
    let finished = |sign_in| {
        Some(SwitchEvent::End(SwitchEnd::Finished(SwitchOutcome {
            sign_in,
            outgoing: OutgoingSave::Saved,
            forced_stop: false,
        })))
    };
    let event = match screen {
        "list" => return Some(model),
        "focus" => {
            for direction in [Move::Down, Move::Down] {
                model.move_focus(direction);
            }
            return Some(model);
        }
        "many" => {
            let mut names: Vec<String> = (1..=10).map(|n| format!("Account {n}#EUW")).collect();
            names[4] = "Flex with a very long account name that does not fit#EUW".to_owned();
            model.set_accounts(Accounts::Names(names));
            return Some(model);
        }
        "empty" => {
            model.set_accounts(Accounts::Names(Vec::new()));
            return Some(model);
        }
        "damaged" => {
            model.set_accounts(Accounts::Unreadable(VaultError::Damaged));
            return Some(model);
        }
        "step0" => None,
        "step1" => step(SwitchStep::UnlockPrompt),
        "step2" => step(SwitchStep::ClosingClient),
        "step3" => step(SwitchStep::RestoringSession),
        "step4" => step(SwitchStep::WaitingForSignIn),
        "done" => finished(SignInResult::SignedIn),
        "wait" => Some(SwitchEvent::Wait(Duration::from_secs(161))),
        "match" => Some(SwitchEvent::Ask(Question::MatchOpen)),
        "notkept" => Some(SwitchEvent::Ask(Question::SessionNotKept)),
        "refused" => Some(SwitchEvent::Ask(Question::SessionDead)),
        "cancelled" => failed(SwitchError::Cancelled),
        "notsaved" => failed(SwitchError::ActiveNotInVault),
        "hello" => failed(SwitchError::Vault(VaultError::HelloUnavailable)),
        "dead" => finished(SignInResult::DeadSession),
        "noanswer" => finished(SignInResult::NotKnown),
        _ => return None,
    };
    model.start("Smurf#TR", Game::Valorant);
    if let Some(event) = event {
        model.apply(event);
    }
    Some(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_screen_has_a_state() {
        for screen in [
            "list",
            "focus",
            "many",
            "empty",
            "damaged",
            "step0",
            "step1",
            "step2",
            "step3",
            "step4",
            "done",
            "wait",
            "match",
            "notkept",
            "refused",
            "cancelled",
            "notsaved",
            "hello",
            "dead",
            "noanswer",
        ] {
            assert!(model(screen).is_some(), "{screen}");
        }
        assert!(model("other").is_none());
    }
}
