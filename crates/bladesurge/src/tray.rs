//! The tray icon, its native menu and the events from them.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bladesurge_core::APP_NAME;
use futures::channel::mpsc;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

use crate::log::log;
use crate::popup_model::{PopupModel, TrayState};
use crate::tray_mark;
use crate::ui_text;
use crate::windows_look;

/// An event from the tray thread callbacks to the GPUI foreground task.
#[derive(Debug)]
pub enum TrayEvent {
    /// The user pressed the left button on the icon. The time is from the tray callback.
    LeftDown(Instant),
    /// The user clicked the icon with the left button. The rect is the place of the icon.
    LeftClick(tray_icon::Rect),
    /// The second click of a double click. The popup must be open after it.
    DoubleClick(tray_icon::Rect),
    /// The user selected "Open Bladesurge" in the menu.
    Open,
    /// The user selected "Quit" in the menu.
    Quit,
    /// The colours of Windows changed.
    ThemeChanged,
}

/// The tray icon with its menu.
pub struct Tray {
    icon: TrayIcon,
    quit_item: MenuItem,
    /// What the icon shows now: the state, and true for a light taskbar.
    shown: Option<(TrayState, bool)>,
    tooltip: String,
}

impl Tray {
    /// Creates the tray icon and the menu, and sets the event handlers.
    ///
    /// The handlers run on the thread of the message loop of GPUI. They must be
    /// `Send` and `Sync`, so they only push events into the channel.
    pub fn create(sender: mpsc::UnboundedSender<TrayEvent>) -> Result<Self, tray_icon::Error> {
        handle_clicks(sender.clone());

        let menu = Menu::new();
        let open_item = MenuItem::new(ui_text::OPEN, true, None);
        let quit_item = MenuItem::new(ui_text::QUIT, true, None);
        if let Err(error) = menu.append_items(&[&open_item, &quit_item]) {
            log(&format!("menu error: {error}"));
        }
        let (open_id, quit_id) = (open_item.id().clone(), quit_item.id().clone());
        let menu_sender = sender.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let event = if event.id == open_id {
                TrayEvent::Open
            } else if event.id == quit_id {
                TrayEvent::Quit
            } else {
                return;
            };
            let _ = menu_sender.unbounded_send(event);
        })));
        windows_look::watch_theme(move || {
            let _ = sender.unbounded_send(TrayEvent::ThemeChanged);
        });

        let state = TrayState::Normal;
        let is_light = windows_look::taskbar_is_light();
        let mut builder = TrayIconBuilder::new()
            .with_tooltip(APP_NAME)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false);
        if let Some(icon) = make_icon(state, is_light) {
            builder = builder.with_icon(icon);
        }
        Ok(Self {
            icon: builder.build()?,
            quit_item,
            shown: Some((state, is_light)),
            tooltip: APP_NAME.to_owned(),
        })
    }

    /// Show the state of the app: the icon, the tooltip and the menu.
    pub fn show(&mut self, model: &PopupModel) {
        let look = (model.tray_state(), windows_look::taskbar_is_light());
        if self.shown != Some(look)
            && let Some(icon) = make_icon(look.0, look.1)
            && self.icon.set_icon(Some(icon)).is_ok()
        {
            self.shown = Some(look);
        }
        let tooltip = ui_text::tooltip(APP_NAME, model.screen());
        if self.tooltip != tooltip && self.icon.set_tooltip(Some(&tooltip)).is_ok() {
            self.tooltip = tooltip;
        }
        self.quit_item.set_enabled(model.can_quit());
    }

    /// The place of the icon on the screen.
    pub fn rect(&self) -> Option<tray_icon::Rect> {
        self.icon.rect()
    }
}

/// Send the left clicks. Windows sends a double click as a click, a double
/// click and one more release of the button.
fn handle_clicks(sender: mpsc::UnboundedSender<TrayEvent>) {
    let is_double = AtomicBool::new(false);
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        let event = match event {
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                is_double.store(true, Ordering::SeqCst);
                return;
            }
            TrayIconEvent::Click {
                rect,
                button: MouseButton::Left,
                button_state,
                ..
            } => match button_state {
                MouseButtonState::Down => TrayEvent::LeftDown(Instant::now()),
                MouseButtonState::Up if is_double.swap(false, Ordering::SeqCst) => {
                    TrayEvent::DoubleClick(rect)
                }
                MouseButtonState::Up => TrayEvent::LeftClick(rect),
            },
            _ => return,
        };
        let _ = sender.unbounded_send(event);
    }));
}

fn make_icon(state: TrayState, is_light: bool) -> Option<Icon> {
    let size = windows_look::tray_icon_size();
    Icon::from_rgba(tray_mark::draw(size, state, is_light), size, size).ok()
}
