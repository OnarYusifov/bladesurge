//! The preview of the popup, only in the debug program.
//!
//! `--popup-preview <screen>` opens the popup with synthetic accounts, so that
//! a person or an agent can compare it with `DESIGN.md`. It does not read the
//! vault, it does not touch Riot Client, and it makes no tray icon. It does
//! not start while a game runs. It ends after some seconds.

use std::time::Duration;

use bladesurge_core::riot::launch::{Game, SignInResult};
use bladesurge_core::riot::prompts::{Question, SwitchPrompts};
use bladesurge_core::riot::save::{SaveError, SaveKind, SaveStep};
use bladesurge_core::riot::switch::{
    OutgoingSave, SwitchError, SwitchObserver, SwitchOutcome, SwitchStep,
};
use bladesurge_core::vault::VaultError;

use crate::popup::Backend;
use crate::popup_model::{
    Accounts, MenuItem, Move, PopupModel, SwitchEnd, SwitchEvent, Target, WorkEnd,
};
use crate::setup::Page;
use crate::switch_parts::RunError;
use crate::work::{HiddenName, Work, WorkError, WorkResult, WorkStep};

/// The time that the preview stays open.
pub const PREVIEW_TIME: Duration = Duration::from_secs(6);

/// The work of the preview: synthetic names, and a switch that does nothing.
pub const BACKEND: Backend = Backend {
    accounts,
    switch,
    work,
};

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

fn work(_: &Work, _: &dyn Fn(WorkStep), _: &dyn Fn() -> bool) -> Result<WorkResult, WorkError> {
    Err(WorkError::Busy)
}

/// Make the state for a screen of the account list.
fn list_model(screen: &str) -> Option<PopupModel> {
    let mut model = PopupModel::default();
    model.set_accounts(accounts());
    let item = match screen {
        "menu" | "menulast" | "menukeys" => None,
        "remove" | "removing" | "notremoved" => Some(MenuItem::Remove),
        "rename" | "renameused" | "renaming" => Some(MenuItem::Rename),
        _ => {
            model.open_form();
            if screen != "add" {
                model.set_name(if screen == "addused" {
                    "Smurf#TR"
                } else {
                    "Flex#EUW"
                });
            }
            let save = |error| {
                SwitchEvent::WorkEnd(WorkEnd::Failed(WorkError::Save {
                    error,
                    close_began: true,
                }))
            };
            let event = match screen {
                "add" | "addname" | "addused" => return Some(model),
                "saving" => SwitchEvent::WorkStep(WorkStep::Save(SaveStep::UnlockPrompt {
                    prompt: 1,
                    of: 2,
                })),
                "saved" => SwitchEvent::WorkEnd(WorkEnd::Finished(WorkResult::Saved(
                    HiddenName("Flex#EUW".to_owned()),
                    SaveKind::Added,
                ))),
                "notsignedin" => save(SaveError::NotSignedIn),
                "lolopen" => save(SaveError::LolClientOpen),
                "savecancelled" => save(SaveError::Cancelled),
                _ => return None,
            };
            model.submit();
            model.apply(event);
            return Some(model);
        }
    };
    model.open_menu(if screen == "menulast" { 2 } else { 1 });
    if screen == "menukeys" {
        model.move_focus(Move::Down);
    }
    if let Some(item) = item {
        model.choose(item);
    }
    match screen {
        "renameused" => model.set_name("Main#EUW"),
        "renaming" => {
            model.set_name("Second#TR");
            model.submit();
            model.apply(SwitchEvent::WorkStep(WorkStep::Unlock));
        }
        "removing" => {
            model.submit();
            model.apply(SwitchEvent::WorkStep(WorkStep::Unlock));
        }
        "notremoved" => {
            model.submit();
            model.apply(SwitchEvent::WorkEnd(WorkEnd::Crashed));
        }
        _ => {}
    }
    Some(model)
}

const SETUP_PAGES: &[(&str, Page)] = &[
    ("settings", Page::Settings),
    ("checking", Page::Checking),
    ("setup", Page::Ready),
    ("setuphello", Page::Hello),
    ("setupwindows", Page::Windows),
    ("setupclient", Page::Client),
    ("setupgame", Page::Game),
    ("privacy", Page::Privacy),
    ("options", Page::Options),
    ("setupcomplete", Page::Complete),
    ("existing", Page::Existing),
    ("restored", Page::Restored),
    (
        "newersettings",
        Page::LoadFailed(crate::preferences::Error::Unsupported),
    ),
    ("savefailed", Page::SaveFailed),
    ("savesettings", Page::Saving),
];

/// Make the state for a screen. `None` is an unknown name.
pub fn model(screen: &str) -> Option<PopupModel> {
    let mut model = PopupModel::default();
    model.set_accounts(accounts());
    if let Some((_, page)) = SETUP_PAGES.iter().find(|(name, _)| *name == screen) {
        model.preferences.setup_complete = matches!(
            page,
            Page::Existing | Page::Complete | Page::Settings | Page::Restored
        );
        model.checks.hello = *page != Page::Hello;
        model.show_page(*page);
        return Some(model);
    }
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
        "onegame" => {
            model.checks.games.valorant = false;
            return Some(model);
        }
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
        _ => return list_model(screen),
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
        for &(name, page) in SETUP_PAGES {
            assert_eq!(
                model(name).unwrap().screen(),
                &crate::popup_model::Screen::Setup(page)
            );
        }
        for screen in [
            "onegame",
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
            "add",
            "addname",
            "addused",
            "saving",
            "saved",
            "notsignedin",
            "lolopen",
            "savecancelled",
            "menu",
            "menulast",
            "menukeys",
            "rename",
            "renameused",
            "renaming",
            "remove",
            "removing",
            "notremoved",
        ] {
            assert!(model(screen).is_some(), "{screen}");
        }
        assert!(model("other").is_none());
    }
}
