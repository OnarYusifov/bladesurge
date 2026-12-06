//! Spike for issue #4: a tray icon and a GPUI popup window on Windows.
//!
//! The program shows a tray icon. A left click on the icon opens a small popup
//! next to the icon. The popup closes when it loses the focus. A right click on
//! the icon shows a native menu with "Quit". The program has no taskbar button,
//! and it continues to run when no window is open.
//!
//! The argument `--demo-cycle` opens the popup at the start and closes it after
//! 2 seconds. In these 2 seconds, a focus loss does not close the popup, because
//! a program that starts from a terminal often does not keep the foreground.
//! Use it to measure the memory after one open and close cycle.
//!
//! The spike has no visual design. The design is issue #11.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::time::{Duration, Instant};

use futures::{StreamExt, channel::mpsc};
use gpui::{
    App, AsyncApp, Bounds, Context, Global, Pixels, QuitMode, Render, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, point, prelude::*, px, rgb, size,
};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

/// Synthetic account names. The spike never touches Riot.
const ACCOUNTS: [&str; 3] = ["Main#EUW", "Smurf#TR", "Alt#EUW"];

const POPUP_WIDTH: f32 = 240.0;
const ROW_HEIGHT: f32 = 36.0;
const POPUP_PADDING: f32 = 8.0;
/// The space between the popup and the work area edge or the icon.
const SCREEN_MARGIN: f32 = 8.0;
/// A click on the icon closes the popup by focus loss first. A click that
/// comes in this time after a close does not open the popup again.
const REOPEN_GUARD: Duration = Duration::from_millis(400);
const DEMO_OPEN_TIME: Duration = Duration::from_secs(2);

/// Events from the tray thread callbacks to the GPUI foreground task.
enum SpikeEvent {
    TrayLeftClick(tray_icon::Rect),
    Quit,
}

struct SpikeState {
    tray: Option<TrayIcon>,
    popup: Option<WindowHandle<Popup>>,
    closed_at: Option<Instant>,
    /// In demo mode, a focus loss before this time does not close the popup.
    demo_until: Option<Instant>,
}

impl Global for SpikeState {}

struct Popup;

impl Render for Popup {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(POPUP_PADDING))
            .bg(rgb(0xffffff))
            .text_color(rgb(0x000000))
            .children(ACCOUNTS.iter().map(|name| {
                div()
                    .h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .px_2()
                    .child(*name)
            }))
    }
}

fn log(message: &str) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed().as_millis();
    eprintln!("[gpui-tray-spike {elapsed:>6} ms] {message}");
}

fn main() {
    let demo_cycle = std::env::args().any(|arg| arg == "--demo-cycle");
    log("start");

    gpui_platform::application()
        // Windows default: quit when the last window closes. A tray app must not do that.
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let (sender, receiver) = mpsc::unbounded::<SpikeEvent>();

            // The tray-icon callbacks run on this thread, in the message loop of GPUI.
            // They must be Send + Sync, so they only push events into the channel.
            let tray_sender = sender.clone();
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    rect,
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    let _ = tray_sender.unbounded_send(SpikeEvent::TrayLeftClick(rect));
                }
            }));

            let menu = Menu::new();
            let quit_item = MenuItem::new("Quit", true, None);
            if let Err(error) = menu.append(&quit_item) {
                log(&format!("menu error: {error}"));
            }
            let quit_id = quit_item.id().clone();
            let menu_sender = sender.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
                if event.id == quit_id {
                    let _ = menu_sender.unbounded_send(SpikeEvent::Quit);
                }
            })));

            let tray = TrayIconBuilder::new()
                .with_tooltip("Bladesurge spike")
                .with_icon(make_icon())
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build();
            let tray = match tray {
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
            let demo_rect = tray.rect();

            cx.set_global(SpikeState {
                tray: Some(tray),
                popup: None,
                closed_at: None,
                demo_until: demo_cycle.then(|| Instant::now() + DEMO_OPEN_TIME),
            });

            cx.spawn(async move |cx: &mut AsyncApp| {
                run_event_loop(receiver, cx).await;
            })
            .detach();

            if demo_cycle {
                match demo_rect {
                    Some(rect) => {
                        let _ = sender.unbounded_send(SpikeEvent::TrayLeftClick(rect));
                        cx.spawn(async move |cx: &mut AsyncApp| {
                            cx.background_executor().timer(DEMO_OPEN_TIME).await;
                            cx.update(close_popup);
                            log("demo cycle done, the popup is closed");
                        })
                        .detach();
                    }
                    None => log("demo cycle: the tray icon has no rect"),
                }
            }
        });
}

async fn run_event_loop(mut receiver: mpsc::UnboundedReceiver<SpikeEvent>, cx: &mut AsyncApp) {
    while let Some(event) = receiver.next().await {
        match event {
            SpikeEvent::TrayLeftClick(rect) => cx.update(|cx| toggle_popup(rect, cx)),
            SpikeEvent::Quit => {
                cx.update(|cx| {
                    close_popup(cx);
                    // Drop the tray icon first, so that no ghost icon stays in the tray.
                    cx.global_mut::<SpikeState>().tray.take();
                    log("quit");
                    cx.quit();
                });
                break;
            }
        }
    }
}

fn toggle_popup(rect: tray_icon::Rect, cx: &mut App) {
    let state = cx.global::<SpikeState>();
    if state.popup.is_some() {
        close_popup(cx);
        return;
    }
    if state
        .closed_at
        .is_some_and(|closed_at| closed_at.elapsed() < REOPEN_GUARD)
    {
        log("click ignored: the popup closed by focus loss on this click");
        return;
    }
    open_popup(rect, cx);
}

/// Removes the popup from the state and records the time of the close.
fn forget_popup(cx: &mut App) -> Option<WindowHandle<Popup>> {
    let state = cx.global_mut::<SpikeState>();
    let handle = state.popup.take()?;
    state.closed_at = Some(Instant::now());
    Some(handle)
}

fn close_popup(cx: &mut App) {
    let Some(handle) = forget_popup(cx) else {
        return;
    };
    let _ = handle.update(cx, |_, window, _| window.remove_window());
    log("popup closed");
}

fn open_popup(rect: tray_icon::Rect, cx: &mut App) {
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
                let in_demo = cx
                    .global::<SpikeState>()
                    .demo_until
                    .is_some_and(|until| Instant::now() < until);
                if !active && in_demo {
                    log("focus loss ignored: demo mode");
                } else if !active {
                    // This window is in an update now, so remove it here and
                    // not through its handle.
                    forget_popup(cx);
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
                cx.global_mut::<SpikeState>().popup = Some(handle);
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

    let popup_size = size(
        px(POPUP_WIDTH),
        px(ROW_HEIGHT * ACCOUNTS.len() as f32 + POPUP_PADDING * 2.0),
    );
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

/// A 32 x 32 icon: a blue square with a white border. No asset file.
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
