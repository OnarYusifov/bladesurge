//! The popup window: its place, its open and close logic, and the actions of
//! its controls. The look is in `popup_view.rs`, the state is in
//! `popup_model.rs`.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bladesurge_core::riot::api::Puuid;
use bladesurge_core::riot::launch::ManualStep;
use bladesurge_core::riot::prompts::SwitchPrompts;
use bladesurge_core::riot::switch::{SwitchObserver, SwitchOutcome};
use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{
    App, AsyncApp, Bounds, Global, Pixels, PlatformDisplay, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, point, prelude::*, px, size,
};

use crate::assets::GameIcons;
use crate::config::{PRESS_MARGIN, REOPEN_GUARD, SCREEN_MARGIN, SIGN_IN_SETTINGS_URL};
use crate::log::log;
use crate::popup_model::{Accounts, Action, Focus, Move, PopupModel, Screen, SwitchEvent, Target};
use crate::popup_view::PopupView;
use crate::preferences::Store;
use crate::setup::{self, Page};
use crate::switch_parts::RunError;
use crate::switch_task::{self, QuitGate, SwitchTask};
use crate::theme;
use crate::tray::Tray;
use crate::ui_text::Message;
use crate::windows_look;
use crate::work::{Work, WorkError, WorkResult, WorkStep};

/// The function that runs a switch. It blocks.
pub type RunSwitch =
    fn(&Target, &dyn SwitchPrompts, &dyn SwitchObserver) -> Result<SwitchOutcome, RunError>;

/// The function that tells if the main session file names an account. The
/// switch uses it to answer the dead-session question by itself.
pub type NamesAccount = fn(&Puuid) -> bool;

/// The function that changes the account list. It blocks.
pub type RunWork = fn(&Work, &dyn Fn(WorkStep), &dyn Fn() -> bool) -> Result<WorkResult, WorkError>;

/// The work behind the popup. The preview has a synthetic one.
#[derive(Clone, Copy)]
pub struct Backend {
    /// Read the names of the accounts. It shows no prompt.
    pub accounts: fn() -> Accounts,
    /// Run a switch.
    pub switch: RunSwitch,
    /// Tell if the main session file names an account.
    pub names_account: NamesAccount,
    /// Add, rename or remove an account.
    pub work: RunWork,
}

/// The global state of the app: the tray icon, the popup and the switch.
pub struct AppState {
    /// The tray icon. The app drops it at the quit, so that no ghost icon stays.
    tray: Option<Tray>,
    backend: Backend,
    icons: GameIcons,
    model: PopupModel,
    store: Option<Store>,
    task: Option<SwitchTask>,
    cancel_work: Arc<AtomicBool>,
    gate: Arc<QuitGate>,
    popup: Option<WindowHandle<PopupView>>,
    /// GPUI makes the window now, and no handle exists.
    is_opening: bool,
    /// The popup is below the icon, so its top edge stays in place.
    is_below: bool,
    closed_at: Option<Instant>,
    pressed_at: Option<Instant>,
    /// The place of the icon at the last event.
    icon_rect: Option<tray_icon::Rect>,
    /// The number of the last good result. An old timer closes nothing.
    results: u64,
    manual_log: ManualLog,
}

/// Decides which events go into the log. The wait for a sign-in sends one
/// event each second, so only a new kind of that step is logged.
#[derive(Debug, Default)]
struct ManualLog(Option<std::mem::Discriminant<ManualStep>>);

impl ManualLog {
    fn should_log(&mut self, event: &SwitchEvent) -> bool {
        let SwitchEvent::WorkStep(WorkStep::Manual(step)) = event else {
            self.0 = None;
            return true;
        };
        let kind = std::mem::discriminant(step);
        self.0.replace(kind) != Some(kind)
    }
}

impl AppState {
    pub fn new(tray: Option<Tray>, backend: Backend, icons: GameIcons) -> Self {
        Self {
            tray,
            backend,
            icons,
            model: PopupModel::default(),
            store: None,
            task: None,
            cancel_work: Arc::default(),
            gate: Arc::default(),
            popup: None,
            is_opening: false,
            is_below: false,
            closed_at: None,
            pressed_at: None,
            icon_rect: None,
            results: 0,
            manual_log: ManualLog::default(),
        }
    }

    pub fn model(&self) -> &PopupModel {
        &self.model
    }

    pub fn model_mut(&mut self) -> &mut PopupModel {
        &mut self.model
    }

    pub fn icons(&self) -> &GameIcons {
        &self.icons
    }
}

impl Global for AppState {}

// ------------------------------------------------------------------ actions

/// Do the action of a control: a click, or Enter on the focus.
pub fn activate(focus: Focus, cx: &mut App) {
    match focus {
        Focus::Close => close(cx),
        Focus::Quit => quit(cx),
        Focus::Settings => cx.global_mut::<AppState>().model.open_settings(),
        Focus::Game(row, game) => {
            let state = cx.global_mut::<AppState>();
            let Accounts::Names(names) = state.model.accounts() else {
                return;
            };
            let Some(name) = names.get(row).cloned() else {
                return;
            };
            if let Some(target) = state.model.start(&name, game) {
                run(target, cx);
            }
        }
        Focus::Menu(row) => {
            let model = &mut cx.global_mut::<AppState>().model;
            let has_keys = model.focus() == Some(focus);
            model.open_menu(row);
            if has_keys {
                model.move_focus(Move::Next);
            }
        }
        Focus::Item(item) => cx.global_mut::<AppState>().model.choose(item),
        Focus::Add => act(Action::AddAccount, cx),
        // Enter in the text field is the same as its button.
        Focus::Name => act(Action::UseName, cx),
        Focus::Action(index) => {
            let actions = cx.global::<AppState>().model.actions();
            if let Some(button) = actions.get(index) {
                act(button.action, cx);
            }
        }
    }
}

/// Close the account menu, and nothing more.
pub fn close_menu(cx: &mut App) {
    cx.global_mut::<AppState>().model.close_menu();
}

/// The key Esc: it closes the account menu, or ends a rename. In all other
/// cases it closes the popup.
pub fn escape(cx: &mut App) {
    let model = &mut cx.global_mut::<AppState>().model;
    if model.close_menu() || model.back() {
        return;
    }
    if matches!(model.screen(), Screen::Renaming { .. }) {
        act(Action::Cancel, cx);
    } else {
        close(cx);
    }
}

/// Do the action of a button of a form that Onar clicked. A form that is gone
/// has no button.
pub fn press_form(index: usize, cx: &mut App) {
    if cx.global::<AppState>().model.name().is_some() {
        activate(Focus::Action(index), cx);
    }
}

/// Do the action of a button that Onar clicked. `shown` is the message that the
/// button belongs to. The screen can change before the click arrives, and the
/// click must not answer a new question.
pub fn press(index: usize, shown: &Message, cx: &mut App) {
    if cx.global::<AppState>().model.message().as_ref() == Some(shown) {
        activate(Focus::Action(index), cx);
    } else {
        log("click ignored: the screen changed");
    }
}

fn act(action: Action, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    match action {
        Action::Confirm => {
            if state.model.confirm()
                && let Some(task) = &state.task
            {
                task.confirm();
            }
            refresh_tray(cx);
        }
        Action::Cancel => {
            if state.model.can_cancel_recovery() {
                state.cancel_work.store(true, Ordering::SeqCst);
                state.model.cancel_recovery();
            } else if state.model.cancel()
                && let Some(task) = &state.task
            {
                task.cancel();
            }
            refresh_tray(cx);
        }
        Action::TryAgain => {
            if let Some(target) = state.model.try_again() {
                run(target, cx);
            } else if let Some(work) = state.model.try_work_again() {
                run_work(work, cx);
            }
        }
        Action::AddAccount => {
            state.model.open_form();
            refresh_tray(cx);
        }
        Action::UseName | Action::Remove => {
            if let Some(work) = state.model.submit() {
                run_work(work, cx);
            }
        }
        Action::OpenSettings => {
            let setup = matches!(state.model.screen(), Screen::Setup(_));
            if state.tray.is_some() {
                cx.open_url(SIGN_IN_SETTINGS_URL);
            }
            if !setup {
                close(cx);
            }
        }
        Action::Continue | Action::OpenList | Action::ReviewSettings => {
            state.model.advance();
            if state.model.can_start() {
                state.model.set_accounts((state.backend.accounts)());
            }
        }
        Action::CheckSetup => check_setup(false, cx),
        Action::Back => {
            state.model.back();
        }
        Action::Finish | Action::SkipOptions => save_setup(action == Action::SkipOptions, cx),
        Action::Close => close(cx),
    }
}

/// Run the checks away from the UI thread. Previews never use the real store.
pub fn check_setup(first: bool, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.tray.is_none() {
        state.model.checks.hello = true;
        state.model.show_page(Page::Ready);
        return;
    }
    state.model.show_page(Page::Checking);
    let load = cx.background_spawn(async move {
        let result = setup::load();
        let show = first && setup::can_open();
        (result, show)
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        let (result, show) = load.await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            match result {
                Ok((store, checks)) => {
                    state
                        .model
                        .loaded(store.values, checks, store.restored, store.existing_vault);
                    state.store = Some(store);
                    if state.popup.is_some() && state.model.preferences.setup_complete {
                        state.model.set_accounts((state.backend.accounts)());
                    }
                }
                Err(error) => state.model.show_page(Page::LoadFailed(error)),
            }
            if show && state.closed_at.is_none() && matches!(state.model.screen(), Screen::Setup(_))
            {
                open_from_menu(cx);
            }
        });
    })
    .detach();
}

fn save_setup(skip: bool, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let Some(values) = state.model.finish(skip) else {
        return;
    };
    let Some(mut store) = state.store.take() else {
        state.model.saved(state.tray.is_none().then_some(values));
        return;
    };
    let write = cx.background_spawn(async move {
        let saved = store.save(values).is_ok().then_some(values);
        (store, saved)
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        let (store, saved) = write.await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            state.store = Some(store);
            state.model.saved(saved);
        });
    })
    .detach();
}

/// A click of the pointer: the ring of the keyboard focus goes away.
pub fn pointer_used(cx: &mut App) {
    let model = &cx.global::<AppState>().model;
    if model.focus().is_some() {
        cx.global_mut::<AppState>().model.clear_focus();
    }
}

/// Start the thread of a switch and use its events.
fn run(target: Target, cx: &mut App) {
    let (sender, events) = mpsc::unbounded();
    let state = cx.global_mut::<AppState>();
    let gate = Arc::clone(&state.gate);
    let switch = state.backend.switch;
    let names_account = state.backend.names_account;
    let dead_owner = state.model.dead_owner(&target.account);
    state.task = Some(switch_task::start(
        target,
        dead_owner,
        names_account,
        gate,
        sender,
        switch,
    ));
    use_events(events, cx);
}

/// Start the thread of a change of the account list and use its events.
fn run_work(work: Work, cx: &mut App) {
    let (sender, events) = mpsc::unbounded();
    let state = cx.global_mut::<AppState>();
    let gate = Arc::clone(&state.gate);
    state.cancel_work = Arc::default();
    let cancelled = Arc::clone(&state.cancel_work);
    let run = state.backend.work;
    switch_task::start_work(work, gate, sender, move |work, step| {
        run(work, step, &|| cancelled.load(Ordering::SeqCst))
    });
    use_events(events, cx);
}

fn use_events(mut events: mpsc::UnboundedReceiver<SwitchEvent>, cx: &mut App) {
    refresh_tray(cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Some(event) = events.next().await {
            cx.update(|cx| use_event(event, cx));
        }
    })
    .detach();
}

fn use_event(event: SwitchEvent, cx: &mut App) {
    // The log gets the kind of the event and no account name.
    let state = cx.global_mut::<AppState>();
    if state.manual_log.should_log(&event) {
        log(&format!("switch: {event:?}"));
    }
    let is_work_end = matches!(event, SwitchEvent::WorkEnd(_));
    let is_end = is_work_end || matches!(event, SwitchEvent::End(_));
    let state = cx.global_mut::<AppState>();
    state.model.apply(event);
    if is_end {
        state.task = None;
    }
    if is_end
        && !is_work_end
        && let Some(recovery) = state.model.begin_recovery()
    {
        run_work(recovery, cx);
        return;
    }
    if is_work_end {
        // Read the names again, also after an error: the vault tells what is
        // true now.
        let accounts = (state.backend.accounts)();
        state.model.set_accounts(accounts);
    }
    let popup = state.popup.filter(|_| is_work_end);
    let is_done = is_end && is_result(&state.model);
    if is_done {
        if state.popup.is_none() {
            // Nobody looks at the result, so the list comes back at once.
            state.model.popup_closed();
        } else {
            state.results += 1;
            close_later(state.results, cx);
        }
    }
    refresh_tray(cx);
    if let Some(popup) = popup {
        // The Windows Hello dialog had the focus. Without the focus, a click in
        // another place does not close the list.
        let _ = popup.update(cx, |_, window, _| window.activate_window());
    }
}

/// The screen shows a good result.
fn is_result(model: &PopupModel) -> bool {
    matches!(model.screen(), Screen::Done(_) | Screen::Saved(..))
}

/// Close the popup a short time after a good result.
fn close_later(result: u64, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        cx.background_executor().timer(theme::DONE_CLOSE).await;
        cx.update(|cx| {
            let state = cx.global::<AppState>();
            if state.results == result && is_result(&state.model) {
                close(cx);
            }
        });
    })
    .detach();
}

/// Show the state on the tray icon.
pub fn refresh_tray(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if let Some(tray) = &mut state.tray {
        tray.show(&state.model);
    }
}

/// Stop the app. While the session files change, this does nothing.
pub fn quit(cx: &mut App) {
    if !cx.global::<AppState>().gate.try_quit() {
        log("quit ignored: the session files change");
        return;
    }
    close(cx);
    // Drop the tray icon first, so that no ghost icon stays in the tray.
    cx.global_mut::<AppState>().tray.take();
    log("quit");
    cx.quit();
}

// --------------------------------------------------------- open and close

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
    state.icon_rect = Some(rect);
    let pressed_at = state.pressed_at.take();
    if state.popup.is_some() {
        close(cx);
        return;
    }
    if state.is_opening {
        return;
    }
    if !should_open(pressed_at, state.closed_at, Instant::now()) {
        log("click ignored: the popup closed by focus loss on this click");
        return;
    }
    open(rect, cx);
}

/// Opens the popup after a double click on the icon, if it is not open.
pub fn keep_open(rect: tray_icon::Rect, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    state.icon_rect = Some(rect);
    if state.popup.is_none() && !state.is_opening {
        open(rect, cx);
    }
}

/// Opens the popup from the menu of the tray icon.
pub fn open_from_menu(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.popup.is_some() || state.is_opening {
        return;
    }
    let rect = state
        .tray
        .as_ref()
        .and_then(Tray::rect)
        .or(state.icon_rect)
        .unwrap_or_default();
    open(rect, cx);
}

/// Removes the popup from the state and records the time of the close. A
/// question that is open is then cancelled.
fn forget(cx: &mut App) -> Option<WindowHandle<PopupView>> {
    let state = cx.global_mut::<AppState>();
    let handle = state.popup.take()?;
    state.closed_at = Some(Instant::now());
    if state.model.popup_closed()
        && let Some(task) = &state.task
    {
        task.cancel();
    }
    refresh_tray(cx);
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

/// Opens the popup of the preview at the bottom right. The state stays as it is.
#[cfg(debug_assertions)]
pub fn open_preview(cx: &mut App) {
    let corner = cx.primary_display().map(|display| {
        let area = display.visible_bounds();
        (
            f64::from(f32::from(area.right())),
            f64::from(f32::from(area.bottom())),
        )
    });
    let (x, y) = corner.unwrap_or_default();
    let rect = tray_icon::Rect {
        position: tray_icon::dpi::PhysicalPosition::new(x, y),
        size: tray_icon::dpi::PhysicalSize::new(1, 1),
    };
    show(rect, cx);
}

fn open(rect: tray_icon::Rect, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    // The list does not change under a switch or a problem.
    if state.model.can_start()
        || matches!(state.model.screen(), Screen::Setup(Page::Restored))
            && state.model.preferences.setup_complete
    {
        // A game can be installed after the first start.
        state.model.checks.games = setup::installation().1;
        let accounts = (state.backend.accounts)();
        state.model.set_accounts(accounts);
    }
    show(rect, cx);
}

fn show(rect: tray_icon::Rect, cx: &mut App) {
    cx.set_reduce_motion(!windows_look::animations_are_on());
    let state = cx.global::<AppState>();
    let rows = match state.model.accounts() {
        Accounts::Names(names) => names.len(),
        Accounts::Unreadable(_) => 0,
    };
    // The first height. The view corrects it at its first frame.
    let height = theme::list_height(rows) + 2.0 * theme::BAR_HEIGHT;

    let display = target_display(rect, cx);
    let (bounds, is_below) = popup_bounds(rect, height, display.as_deref());
    let state = cx.global_mut::<AppState>();
    state.is_below = is_below;
    state.is_opening = true;
    let display_id = display.as_ref().map(|display| display.id());

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: WindowBackgroundAppearance::Transparent,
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
        // Keep the handle before the first event of the window. A loss of the
        // focus can come before the task below continues.
        let state = cx.global_mut::<AppState>();
        state.is_opening = false;
        state.popup = window.window_handle().downcast();
        cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, cx| {
                let active = window.is_window_active();
                log(&format!("popup active: {active}"));
                // Windows Hello and Riot Client take the focus during a
                // switch. The popup stays open then.
                if !active && !cx.global::<AppState>().model.stays_open() {
                    // This window is in an update now, so remove it here and
                    // not through its handle.
                    forget(cx);
                    window.remove_window();
                    log("popup closed by focus loss");
                }
            })
            .detach();
            PopupView::new(window, cx)
        })
    });

    cx.spawn(async move |cx: &mut AsyncApp| match task.await {
        Ok(handle) => {
            // This does nothing when the popup is closed again.
            cx.update(|cx| {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            });
            log(&format!("popup opened at {bounds:?}"));
        }
        Err(error) => {
            cx.update(|cx| {
                let state = cx.global_mut::<AppState>();
                state.is_opening = false;
                state.popup = None;
            });
            log(&format!("popup error: {error}"));
        }
    })
    .detach();
}

/// Gives the popup the height of its content. The edge at the tray icon
/// stays in place.
pub fn fit_height(height: Pixels, cx: &mut App) {
    let keep_top = cx.global::<AppState>().is_below;
    // The call sends messages to the window, and GPUI handles them. So it
    // must run after this update of the app.
    cx.spawn(async move |_: &mut AsyncApp| {
        windows_look::set_popup_height(f32::from(height), keep_top);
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
///
/// The second value is true when the popup is below the icon.
fn popup_bounds(
    rect: tray_icon::Rect,
    height: f32,
    display: Option<&dyn PlatformDisplay>,
) -> (Bounds<Pixels>, bool) {
    let scale = monitor_scale(rect.position.x, rect.position.y);
    let icon_x = rect.position.x as f32 / scale;
    let icon_y = rect.position.y as f32 / scale;
    let icon_width = rect.size.width as f32 / scale;
    let icon_height = rect.size.height as f32 / scale;
    let icon_center = point(
        px(icon_x + icon_width / 2.0),
        px(icon_y + icon_height / 2.0),
    );

    let popup_size = size(px(theme::POPUP_WIDTH), px(height));
    let margin = px(SCREEN_MARGIN);

    let Some(work_area) = display.map(|display| display.visible_bounds()) else {
        return (Bounds::new(point(px(0.0), px(0.0)), popup_size), true);
    };

    let min_x = work_area.left() + margin;
    let max_x = (work_area.right() - popup_size.width - margin).max(min_x);
    let x = (icon_center.x - popup_size.width / 2.0).clamp(min_x, max_x);

    let min_y = work_area.top() + margin;
    let max_y = (work_area.bottom() - popup_size.height - margin).max(min_y);
    let is_below = icon_center.y <= work_area.center().y;
    let y = if !is_below {
        // The taskbar is at the bottom: put the popup above the icon.
        px(icon_y) - popup_size.height - margin
    } else {
        // The taskbar is at the top: put the popup below the icon.
        px(icon_y + icon_height) + margin
    }
    .clamp(min_y, max_y);

    (Bounds::new(point(x, y), popup_size), is_below)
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

    #[test]
    fn the_log_gets_a_manual_step_only_when_its_kind_changes() {
        use bladesurge_core::riot::launch::ManualStep;
        let step = |step| SwitchEvent::WorkStep(WorkStep::Manual(step));
        let second = |seconds| Duration::from_secs(seconds);
        let mut log = ManualLog::default();
        assert!(log.should_log(&step(ManualStep::SignIn(second(60)))));
        for left in (50..60).rev() {
            assert!(!log.should_log(&step(ManualStep::SignIn(second(left)))));
        }
        assert!(log.should_log(&step(ManualStep::SecondFactor(second(40)))));
        assert!(!log.should_log(&step(ManualStep::SecondFactor(second(39)))));
        assert!(log.should_log(&step(ManualStep::SignIn(second(38)))));
        assert!(log.should_log(&step(ManualStep::Notice(second(10)))));
        assert!(!log.should_log(&step(ManualStep::Notice(second(9)))));
        // Another event is always logged, and it ends the run of one kind.
        assert!(log.should_log(&SwitchEvent::WorkStep(WorkStep::Unlock)));
        assert!(log.should_log(&step(ManualStep::Notice(second(8)))));
    }
}
