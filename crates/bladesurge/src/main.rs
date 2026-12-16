//! The tray app of Bladesurge.
//!
//! The program shows a tray icon. A left click on the icon opens a small popup
//! next to the icon. The popup closes when it loses the focus. A right click on
//! the icon shows a native menu with "Quit". The program has no taskbar button,
//! and it continues to run when no window is open. Only one instance runs.
//!
//! The popup opens only on a click of the user. No code opens it by itself.
//! The visual design is issue #11.

// The release build has no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod config;
mod hello;
mod log;
mod lol_api;
mod popup;
mod processes;
mod riot_api;
mod riot_files;
mod riot_installs;
mod riot_start;
mod riot_writer;
mod save_cmd;
mod selftest;
mod single_instance;
mod stopper;
mod switch_cmd;
mod switch_parts;
mod tray;
mod vault_file;

use futures::{StreamExt, channel::mpsc};
use gpui::{App, AsyncApp, QuitMode};

use crate::log::log;
use crate::popup::AppState;
use crate::tray::TrayEvent;

fn main() {
    // Read the arguments first. They need no other instance check and no GPUI.
    match cli::parse(std::env::args().skip(1)) {
        Ok(cli::Command::RunApp) => {}
        Ok(cli::Command::VaultSelftest) => std::process::exit(selftest::run()),
        Ok(cli::Command::ListAccounts) => std::process::exit(save_cmd::list_accounts()),
        Ok(cli::Command::SaveActive(name)) => std::process::exit(save_cmd::save_active(&name)),
        Ok(cli::Command::Switch(name, game)) => std::process::exit(switch_cmd::switch(&name, game)),
        Err(_) => {
            eprintln!("{}", cli::USAGE);
            std::process::exit(2);
        }
    }

    log("start");

    // Keep the guard until the end of the program.
    let Some(_instance) = single_instance::acquire(config::INSTANCE_MUTEX_NAME) else {
        log("another instance runs, stop");
        return;
    };

    gpui_platform::application()
        // Windows default: quit when the last window closes. A tray app must not do that.
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            let (sender, receiver) = mpsc::unbounded::<TrayEvent>();
            let tray = match tray::create(sender) {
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
            cx.set_global(AppState::new(tray));

            cx.spawn(async move |cx: &mut AsyncApp| {
                run_event_loop(receiver, cx).await;
            })
            .detach();
        });
}

async fn run_event_loop(mut receiver: mpsc::UnboundedReceiver<TrayEvent>, cx: &mut AsyncApp) {
    while let Some(event) = receiver.next().await {
        match event {
            TrayEvent::LeftDown(at) => cx.update(|cx| popup::note_press(at, cx)),
            TrayEvent::LeftClick(rect) => cx.update(|cx| popup::toggle(rect, cx)),
            TrayEvent::Quit => {
                cx.update(|cx| {
                    popup::close(cx);
                    // Drop the tray icon first, so that no ghost icon stays in the tray.
                    cx.global_mut::<AppState>().tray.take();
                    log("quit");
                    cx.quit();
                });
                break;
            }
        }
    }
}
