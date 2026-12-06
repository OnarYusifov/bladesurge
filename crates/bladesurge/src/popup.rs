//! The popup window: its view, its place and its open and close logic.

use std::time::Instant;

use gpui::{
    App, AsyncApp, Bounds, Context, Global, Pixels, Render, Window, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, div, point, prelude::*, px, rgb, size,
};
use tray_icon::TrayIcon;

use bladesurge_core::APP_NAME;

use crate::config::{POPUP_HEIGHT, POPUP_WIDTH, REOPEN_GUARD, SCREEN_MARGIN};
use crate::log::log;

/// The global state of the app: the tray icon and the popup.
pub struct AppState {
    /// The tray icon. The app drops it at the quit, so that no ghost icon stays.
    pub tray: Option<TrayIcon>,
    popup: Option<WindowHandle<Popup>>,
    closed_at: Option<Instant>,
}

impl AppState {
    pub fn new(tray: TrayIcon) -> Self {
        Self {
            tray: Some(tray),
            popup: None,
            closed_at: None,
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

/// Opens the popup, or closes it when it is open. Called on a click of the user.
pub fn toggle(rect: tray_icon::Rect, cx: &mut App) {
    let state = cx.global::<AppState>();
    if state.popup.is_some() {
        close(cx);
        return;
    }
    if state
        .closed_at
        .is_some_and(|closed_at| closed_at.elapsed() < REOPEN_GUARD)
    {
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
    let bounds = popup_bounds(rect, cx);
    let display_id = cx
        .displays()
        .into_iter()
        .find(|display| display.bounds().contains(&bounds.center()))
        .map(|display| display.id());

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

/// Converts the physical rect of the tray icon to GPUI logical pixels and puts
/// the popup next to the icon, inside the work area of the display.
fn popup_bounds(rect: tray_icon::Rect, cx: &App) -> Bounds<Pixels> {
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

    let work_area = cx
        .displays()
        .into_iter()
        .find(|display| display.bounds().contains(&icon_center))
        .or_else(|| cx.primary_display())
        .map(|display| display.visible_bounds());
    let Some(work_area) = work_area else {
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

/// Returns the scale factor of the monitor at a physical screen point.
fn monitor_scale(x: f64, y: f64) -> f32 {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    let point = POINT {
        x: x as i32,
        y: y as i32,
    };
    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    // SAFETY: MonitorFromPoint and GetDpiForMonitor only read the arguments
    // and write the two DPI values.
    let result = unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
    };
    if result.is_err() {
        return 1.0;
    }
    dpi_x as f32 / 96.0
}
