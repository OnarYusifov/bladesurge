//! The tray icon, its native menu and the events from them.

use std::sync::Arc;
use std::time::Instant;

use futures::channel::mpsc;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

use crate::config::TOOLTIP;
use crate::log::log;

/// An event from the tray thread callbacks to the GPUI foreground task.
#[derive(Debug)]
pub enum TrayEvent {
    /// The user pressed the left button on the icon. The time is from the tray callback.
    LeftDown(Instant),
    /// The user clicked the icon with the left button. The rect is the place of the icon.
    LeftClick(tray_icon::Rect),
    /// The user selected "Quit" in the menu.
    Quit,
}

/// Creates the tray icon and the menu, and sets the event handlers.
///
/// The handlers run on the thread of the message loop of GPUI. They must be
/// `Send` and `Sync`, so they only push events into the channel.
pub fn create(sender: mpsc::UnboundedSender<TrayEvent>) -> Result<TrayIcon, tray_icon::Error> {
    let click_sender = sender.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            rect,
            button: MouseButton::Left,
            button_state,
            ..
        } = event
        {
            let event = match button_state {
                MouseButtonState::Down => TrayEvent::LeftDown(Instant::now()),
                MouseButtonState::Up => TrayEvent::LeftClick(rect),
            };
            let _ = click_sender.unbounded_send(event);
        }
    }));

    let menu = Menu::new();
    let quit_item = MenuItem::new("Quit", true, None);
    if let Err(error) = menu.append(&quit_item) {
        log(&format!("menu error: {error}"));
    }
    let quit_id = quit_item.id().clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if event.id == quit_id {
            let _ = sender.unbounded_send(TrayEvent::Quit);
        }
    })));

    TrayIconBuilder::new()
        .with_tooltip(TOOLTIP)
        .with_icon(make_icon())
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
}

/// A 32 x 32 placeholder icon: a blue square with a white border. No asset file.
/// The design of the real icon is issue #11.
fn make_icon() -> Icon {
    const SIDE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let border = x < 3 || y < 3 || x >= SIDE - 3 || y >= SIDE - 3;
            let pixel = if border {
                [0xff, 0xff, 0xff, 0xff]
            } else {
                [0x1e, 0x64, 0xd8, 0xff]
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    Icon::from_rgba(rgba, SIDE, SIDE).expect("the icon data has the correct size")
}
