//! The popup window: its view, its place and its open and close logic.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, AsyncApp, Bounds, Context, Global, Pixels, PlatformDisplay, Render, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, point, prelude::*, px, rgb, size,
};
use tray_icon::TrayIcon;

use bladesurge_core::APP_NAME;

use crate::config::{POPUP_HEIGHT, POPUP_WIDTH, PRESS_MARGIN, REOPEN_GUARD, SCREEN_MARGIN};
use crate::log::log;

/// The global state of the app: the tray icon and the popup.
pub struct AppState {
    /// The tray icon. The app drops it at the quit, so that no ghost icon stays.
    pub tray: Option<TrayIcon>,
    popup: Option<WindowHandle<Popup>>,
    closed_at: Option<Instant>,
    pressed_at: Option<Instant>,
}

impl AppState {
    pub fn new(tray: TrayIcon) -> Self {
        Self {
            tray: Some(tray),
            popup: None,
            closed_at: None,
            pressed_at: None,
        }
    }
}

impl Global for AppState {}

/// The view of the popup. It shows only the name of the app.
#[derive(Debug)]
struct Popup;

impl Render for Popup {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x000000))
            .child(APP_NAME)
    }
}

/// Records the time of the left mouse-down on the tray icon.
pub fn note_press(at: Instant, cx: &mut App) {
    cx.global_mut::<AppState>().pressed_at = Some(at);
}

/// Decides if a click on the tray icon opens the popup. The popup is closed.
///
/// The popup closes by focus loss at the mouse-down on the icon, and the
/// click ends at the mouse-up. The click does not open the popup when the
/// popup closed at or after the mouse-down (with a small margin before it).
/// When no mouse-down is known, the click does not open the popup when the
/// close was less than `REOPEN_GUARD` ago. The guard also applies when the
/// mouse-down is known.
fn should_open(pressed_at: Option<Instant>, closed_at: Option<Instant>, now: Instant) -> bool {
    let Some(closed_at) = closed_at else {
        return true;
    };
    if pressed_at.is_some_and(|pressed_at| closed_at + PRESS_MARGIN >= pressed_at) {
        return false;
    }
    now.saturating_duration_since(closed_at) >= REOPEN_GUARD
}

/// Opens the popup, or closes it when it is open. Called on a click of the user.
pub fn toggle(rect: tray_icon::Rect, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let pressed_at = state.pressed_at.take();
    if state.popup.is_some() {
        close(cx);
        return;
    }
    if !should_open(pressed_at, state.closed_at, Instant::now()) {
        log("click ignored: the popup closed by focus loss on this click");
        return;
    }
    open(rect, cx);
}

/// Removes the popup from the state and records the time of the close.
fn forget(cx: &mut App) -> Option<WindowHandle<Popup>> {
    let state = cx.global_mut::<AppState>();
    let handle = state.popup.take()?;
    state.closed_at = Some(Instant::now());
    Some(handle)
}

/// Closes the popup, if it is open.
pub fn close(cx: &mut App) {
    let Some(handle) = forget(cx) else {
        return;
    };
    let _ = handle.update(cx, |_, window, _| window.remove_window());
    log("popup closed");
}

fn open(rect: tray_icon::Rect, cx: &mut App) {
    let display = target_display(rect, cx);
    let bounds = popup_bounds(rect, display.as_deref());
    let display_id = display.as_ref().map(|display| display.id());

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        titlebar: None,
        kind: WindowKind::PopUp,
        focus: true,
        show: true,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };

    let task = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, cx| {
                let active = window.is_window_active();
                log(&format!("popup active: {active}"));
                if !active {
                    // This window is in an update now, so remove it here and
                    // not through its handle.
                    forget(cx);
                    window.remove_window();
                    log("popup closed by focus loss");
                }
            })
            .detach();
            Popup
        })
    });

    cx.spawn(async move |cx: &mut AsyncApp| match task.await {
        Ok(handle) => {
            cx.update(|cx| {
                cx.global_mut::<AppState>().popup = Some(handle);
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            });
            log(&format!("popup opened at {bounds:?}"));
        }
        Err(error) => log(&format!("popup error: {error}")),
    })
    .detach();
}

/// Finds the GPUI display of the monitor that holds the tray icon.
///
/// The logical areas of two monitors with different scales can overlap, so
/// the search uses the physical point of the icon. The display id of GPUI is
/// the `HMONITOR` of the monitor. When no display matches, the result is the
/// primary display.
fn target_display(rect: tray_icon::Rect, cx: &App) -> Option<Rc<dyn PlatformDisplay>> {
    let monitor = monitor_at(
        rect.position.x + f64::from(rect.size.width) / 2.0,
        rect.position.y + f64::from(rect.size.height) / 2.0,
    );
    cx.displays()
        .into_iter()
        .find(|display| u64::from(display.id()) == monitor)
        .or_else(|| cx.primary_display())
}

/// Converts the physical rect of the tray icon to GPUI logical pixels and puts
/// the popup next to the icon, inside the work area of the display.
fn popup_bounds(rect: tray_icon::Rect, display: Option<&dyn PlatformDisplay>) -> Bounds<Pixels> {
    let scale = monitor_scale(rect.position.x, rect.position.y);
    let icon_x = rect.position.x as f32 / scale;
    let icon_y = rect.position.y as f32 / scale;
    let icon_width = rect.size.width as f32 / scale;
    let icon_height = rect.size.height as f32 / scale;
    let icon_center = point(
        px(icon_x + icon_width / 2.0),
        px(icon_y + icon_height / 2.0),
    );

    let popup_size = size(px(POPUP_WIDTH), px(POPUP_HEIGHT));
    let margin = px(SCREEN_MARGIN);

    let Some(work_area) = display.map(|display| display.visible_bounds()) else {
        return Bounds::new(point(px(0.0), px(0.0)), popup_size);
    };

    let min_x = work_area.left() + margin;
    let max_x = (work_area.right() - popup_size.width - margin).max(min_x);
    let x = (icon_center.x - popup_size.width / 2.0).clamp(min_x, max_x);

    let min_y = work_area.top() + margin;
    let max_y = (work_area.bottom() - popup_size.height - margin).max(min_y);
    let y = if icon_center.y > work_area.center().y {
        // The taskbar is at the bottom: put the popup above the icon.
        px(icon_y) - popup_size.height - margin
    } else {
        // The taskbar is at the top: put the popup below the icon.
        px(icon_y + icon_height) + margin
    }
    .clamp(min_y, max_y);

    Bounds::new(point(x, y), popup_size)
}

/// Returns the `HMONITOR` value of the monitor at a physical screen point.
fn monitor_at(x: f64, y: f64) -> u64 {
    monitor_handle(x, y).0 as u64
}

fn monitor_handle(x: f64, y: f64) -> windows::Win32::Graphics::Gdi::HMONITOR {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};

    let point = POINT {
        x: x as i32,
        y: y as i32,
    };
    // SAFETY: MonitorFromPoint only reads the point.
    unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) }
}

/// Returns the scale factor of the monitor at a physical screen point.
fn monitor_scale(x: f64, y: f64) -> f32 {
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    // SAFETY: GetDpiForMonitor only reads the handle and writes the two DPI values.
    let result = unsafe {
        GetDpiForMonitor(
            monitor_handle(x, y),
            MDT_EFFECTIVE_DPI,
            &mut dpi_x,
            &mut dpi_y,
        )
    };
    if result.is_err() {
        return 1.0;
    }
    dpi_x as f32 / 96.0
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn ms(base: Instant, milliseconds: u64) -> Instant {
        base + Duration::from_millis(milliseconds)
    }

    #[test]
    fn fast_click_on_open_popup_does_not_reopen() {
        let base = Instant::now();
        // The press and the close are together. The release is 80 ms later.
        assert!(!should_open(Some(base), Some(ms(base, 5)), ms(base, 80)));
    }

    #[test]
    fn slow_click_on_open_popup_does_not_reopen() {
        let base = Instant::now();
        // The user holds the button for 0.5 s.
        assert!(!should_open(Some(base), Some(ms(base, 5)), ms(base, 500)));
    }

    #[test]
    fn close_just_before_the_press_does_not_reopen() {
        let base = Instant::now();
        // The focus loss comes a moment before the tray event.
        assert!(!should_open(Some(ms(base, 10)), Some(base), ms(base, 600)));
    }

    #[test]
    fn click_after_an_old_close_opens() {
        let base = Instant::now();
        // The popup closed 2 s before the press.
        assert!(should_open(
            Some(ms(base, 2000)),
            Some(base),
            ms(base, 2080)
        ));
    }

    #[test]
    fn click_without_a_recorded_close_opens() {
        let base = Instant::now();
        assert!(should_open(Some(base), None, ms(base, 80)));
        assert!(should_open(None, None, base));
    }

    #[test]
    fn guard_applies_when_no_press_was_seen() {
        let base = Instant::now();
        assert!(!should_open(None, Some(base), ms(base, 100)));
        assert!(should_open(None, Some(base), ms(base, 2000)));
    }
}
