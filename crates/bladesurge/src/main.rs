//! The tray app of Bladesurge.
//!
//! The program shows a tray icon. A left click on the icon opens the popup
//! with the accounts next to the icon. A right click on the icon shows a
//! native menu. The program has no taskbar button, and it continues to run
//! when no window is open. Only one instance runs.
//!
//! On the first start the popup offers setup when no game runs.
//! The design is in `DESIGN.md`.

// The release build has no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod cli;
mod config;
mod hello;
mod log;
mod lol_api;
mod popup;
mod popup_model;
mod popup_view;
mod preferences;
#[cfg(debug_assertions)]
mod preview;
mod processes;
mod riot_api;
mod riot_files;
mod riot_installs;
mod riot_start;
mod riot_writer;
mod save_cmd;
mod selftest;
mod setup;
mod single_instance;
mod stopper;
mod switch_cmd;
mod switch_parts;
mod switch_task;
mod text_field;
mod theme;
mod tray;
mod tray_mark;
mod ui_text;
mod vault_file;
mod windows_look;
mod work;

use std::path::Path;

use futures::{StreamExt, channel::mpsc};
use gpui::{App, AsyncApp, QuitMode};

use crate::assets::{Assets, GameIcons};
use crate::log::log;
use crate::popup::{AppState, Backend};
use crate::popup_model::Accounts;
use crate::tray::{Tray, TrayEvent};

/// The real work behind the popup.
const BACKEND: Backend = Backend {
    accounts: || match save_cmd::account_names() {
        Ok(names) => Accounts::Names(names),
        Err(error) => Accounts::Unreadable(error),
    },
    switch: |target, prompts, observer| {
        switch_parts::run_switch(&target.account, target.game, prompts, observer)
    },
    names_account: switch_parts::main_file_names,
    work: work::run_work,
};

fn main() {
    // Read the arguments first. They need no other instance check and no GPUI.
    match cli::parse(std::env::args().skip(1)) {
        Ok(cli::Command::RunApp) => run_app(),
        Ok(cli::Command::VaultSelftest) => std::process::exit(selftest::run()),
        Ok(cli::Command::ListAccounts) => std::process::exit(save_cmd::list_accounts()),
        Ok(cli::Command::SaveActive(name)) => std::process::exit(save_cmd::save_active(&name)),
        Ok(cli::Command::Switch(name, game)) => std::process::exit(switch_cmd::switch(&name, game)),
        #[cfg(debug_assertions)]
        Ok(cli::Command::PopupPreview(screen)) => run_preview(&screen),
        Err(_) => {
            eprintln!("{}", cli::USAGE);
            std::process::exit(2);
        }
    }
}

/// Start GPUI with the fonts and the icons of the app.
fn run_gpui(start: impl FnOnce(&mut App) + 'static) {
    gpui_platform::application()
        .with_assets(Assets)
        // Windows default: quit when the last window closes. A tray app must not do that.
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            if let Err(error) = cx.text_system().add_fonts(assets::fonts()) {
                log(&format!("font error: {error}"));
            }
            start(cx);
        });
}

/// Read the game icons. With no folder, the buttons show a text.
fn game_icons() -> GameIcons {
    std::env::var_os(config::PROGRAM_DATA_VAR)
        .map(|folder| GameIcons::load(Path::new(&folder)))
        .unwrap_or_default()
}

fn run_app() {
    log("start");

    // Keep the guard until the end of the program.
    let Some(_instance) = single_instance::acquire(config::INSTANCE_MUTEX_NAME) else {
        log("another instance runs, stop");
        return;
    };

    run_gpui(|cx| {
        let (sender, receiver) = mpsc::unbounded::<TrayEvent>();
        let tray = match Tray::create(sender) {
            Ok(tray) => {
                log("tray icon added");
                tray
            }
            Err(error) => {
                log(&format!("tray icon error: {error}"));
                cx.quit();
                return;
            }
        };
        cx.set_global(AppState::new(Some(tray), BACKEND, game_icons()));
        popup::check_setup(true, cx);

        cx.spawn(async move |cx: &mut AsyncApp| {
            run_event_loop(receiver, cx).await;
        })
        .detach();
    });
}

async fn run_event_loop(mut receiver: mpsc::UnboundedReceiver<TrayEvent>, cx: &mut AsyncApp) {
    while let Some(event) = receiver.next().await {
        cx.update(|cx| match event {
            TrayEvent::LeftDown(at) => popup::note_press(at, cx),
            TrayEvent::LeftClick(rect) => popup::toggle(rect, cx),
            TrayEvent::DoubleClick(rect) => popup::keep_open(rect, cx),
            TrayEvent::Open => popup::open_from_menu(cx),
            TrayEvent::Quit => popup::quit(cx),
            TrayEvent::ThemeChanged => popup::refresh_tray(cx),
        });
    }
}

/// Open the popup with synthetic accounts for a short time.
#[cfg(debug_assertions)]
fn run_preview(screen: &str) {
    let Some(model) = preview::model(screen) else {
        eprintln!("This screen has no preview.");
        std::process::exit(2);
    };
    if !setup::can_open() {
        eprintln!("A game runs. The preview does not open.");
        std::process::exit(1);
    }
    run_gpui(move |cx| {
        let mut state = AppState::new(None, preview::BACKEND, game_icons());
        *state.model_mut() = model;
        cx.set_global(state);
        popup::open_preview(cx);
        cx.spawn(async move |cx: &mut AsyncApp| {
            cx.background_executor().timer(preview::PREVIEW_TIME).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
