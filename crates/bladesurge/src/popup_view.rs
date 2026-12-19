//! The look of the popup. The view draws the [`PopupModel`] of the app and
//! sends each click and each key to [`popup`].

use std::cell::Cell;
use std::rc::Rc;

use bladesurge_core::APP_NAME;
use bladesurge_core::riot::config::RiotConfig;
use bladesurge_core::riot::launch::Game;
use gpui::{
    AnyElement, App, BoxShadow, Context, Div, ElementId, Entity, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, Pixels, Render, ScrollHandle, SharedString, Stateful, Svg,
    TimedTransformation, Transformation, Window, canvas, div, img, percentage, point, prelude::*,
    px, rgb, rgba, svg,
};

use crate::assets::{
    ICON_ALERT, ICON_CHECK, ICON_CLOSE, ICON_ELLIPSIS, ICON_MARK, ICON_PENCIL, ICON_PLUS,
    ICON_SETTINGS, ICON_SPINNER, ICON_TRASH,
};
use crate::popup::{self, AppState};
use crate::popup_model::{
    Accounts, Action, Focus, Header, MENU, MenuItem, Move, PopupModel, Screen, Target,
};
use crate::setup::Page;
use crate::text_field::TextField;
use crate::theme;
use crate::ui_text::{self, Button, Message};
use crate::work::{Work, WorkStep};
use bladesurge_core::riot::launch::ManualStep;

/// The form that a text field belongs to: the row of a rename, or a new
/// account.
type FormKey = Option<usize>;

/// The view of the popup.
pub struct PopupView {
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The game button under the pointer. Its icon has colour.
    hovered: Option<(usize, Game)>,
    /// The row under the pointer. It shows the button of the account menu.
    hovered_row: Option<usize>,
    /// The text field of the form that is open.
    field: Option<(FormKey, Entity<TextField>)>,
    /// The height of the content at the last look.
    height: Rc<Cell<Pixels>>,
}

impl PopupView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<AppState>(window, |view, window, cx| {
            view.follow_focus(window, cx);
            cx.notify();
        })
        .detach();
        let mut view = Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            hovered: None,
            hovered_row: None,
            field: None,
            height: Rc::new(Cell::new(px(0.0))),
        };
        view.follow_focus(window, cx);
        view
    }

    /// Make or drop the text field, and give the keys to the part that has the
    /// focus in the model.
    fn follow_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = cx.global::<AppState>().model();
        let form: Option<FormKey> = match model.screen() {
            Screen::Adding(_) => Some(None),
            Screen::Renaming { row, .. } => Some(Some(*row)),
            _ => None,
        };
        let in_field = model.focus() == Some(Focus::Name);
        if self.field.as_ref().map(|(key, _)| *key) != form {
            let text = model.name().unwrap_or_default().to_owned();
            self.field = form.map(|key| {
                let max = RiotConfig::default().name_max_len;
                let field = cx.new(|cx| TextField::new(&text, max, cx));
                cx.observe(&field, |_, field, cx| {
                    let text = field.read(cx).text().to_owned();
                    if cx.global::<AppState>().model().name() != Some(text.as_str()) {
                        cx.global_mut::<AppState>().model_mut().set_name(&text);
                    }
                })
                .detach();
                (key, field)
            });
        }
        let focus = match &self.field {
            Some((_, field)) if in_field => field.read(cx).focus_handle().clone(),
            _ => self.focus.clone(),
        };
        window.focus(&focus, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let shift = event.keystroke.modifiers.shift;
        let direction = match event.keystroke.key.as_str() {
            "up" => Move::Up,
            "down" => Move::Down,
            "left" => Move::Left,
            "right" => Move::Right,
            "tab" if shift => Move::Previous,
            "tab" => Move::Next,
            "escape" => {
                cx.defer(popup::escape);
                return;
            }
            key @ ("enter" | "space") => {
                // A space in the text field is a letter.
                if !event.is_held
                    && let Some(focus) = cx.global::<AppState>().model().focus()
                    && (key == "enter" || focus != Focus::Name)
                {
                    cx.defer(move |cx| popup::activate(focus, cx));
                }
                return;
            }
            _ => return,
        };
        let state = cx.global_mut::<AppState>();
        state.model_mut().move_focus(direction);
        if let Some(Focus::Game(row, _) | Focus::Menu(row)) = state.model().focus() {
            self.scroll.scroll_to_item(row);
        }
    }

    // ------------------------------------------------------------- the list

    fn rows(&self, names: &[String], model: &PopupModel, cx: &Context<Self>) -> AnyElement {
        let list = div()
            .id("accounts")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .h(px(theme::list_height(names.len())))
            .p(px(theme::SPACE_LIST))
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_ROW))
            .children(
                names
                    .iter()
                    .enumerate()
                    .map(|(row, name)| self.row(row, name, model, cx)),
            );
        div()
            .relative()
            .child(list)
            .children(self.scroll_bar(names.len()))
            .into_any_element()
    }

    /// A thin bar that shows the place in a long list.
    fn scroll_bar(&self, rows: usize) -> Option<Div> {
        if rows <= theme::MAX_ROWS {
            return None;
        }
        let shown = theme::list_height(rows);
        let rows = rows as f32;
        let all = rows * (theme::ROW_HEIGHT + theme::SPACE_ROW) + 2.0 * theme::SPACE_LIST;
        let offset = -f32::from(self.scroll.offset().y);
        Some(
            div()
                .absolute()
                .right(px(theme::SPACE_ROW))
                .top(px(offset * shown / all + theme::SPACE_ROW))
                .w(px(theme::SPACE_ROW))
                .h(px(shown * shown / all - 2.0 * theme::SPACE_ROW))
                .rounded_full()
                .bg(rgb(theme::BORDER_STRONG)),
        )
    }

    fn row(&self, row: usize, name: &str, model: &PopupModel, cx: &Context<Self>) -> Stateful<Div> {
        if let (Screen::Renaming { row: now, .. }, Some((_, field))) = (model.screen(), &self.field)
            && *now == row
        {
            return rename_row(row, field, model);
        }
        let running = match model.screen() {
            Screen::Running(target, _) => Some(target),
            _ => None,
        };
        let dead = model.dead_game(name);
        let is_target = model.busy_account() == Some(name);
        let is_dim = !model.can_start() && !is_target;
        let has_focus = matches!(
            model.focus(),
            Some(Focus::Game(now, _) | Focus::Menu(now)) if now == row
        );
        let has_menu = model.menu() == Some(row);
        let is_active = has_focus || has_menu;
        let shows_button = is_active || self.hovered_row == Some(row);
        div()
            .id(("row", row))
            .flex_none()
            .h(px(theme::ROW_HEIGHT))
            .pl(px(theme::SPACE))
            .pr(px(theme::SPACE_CONTROL))
            .flex()
            .items_center()
            .gap(px(theme::SPACE_CONTROL))
            .rounded(px(theme::RADIUS_CONTROL))
            .when(is_target || is_active, |row| row.bg(rgb(theme::BG_HOVER)))
            .when(model.can_start(), |item| {
                item.hover(|row| row.bg(rgb(theme::BG_HOVER)))
                    .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                        if *hovered {
                            view.hovered_row = Some(row);
                        } else if view.hovered_row == Some(row) {
                            view.hovered_row = None;
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                        cx.defer(move |cx| popup::activate(Focus::Menu(row), cx));
                    })
            })
            .when(is_dim, |row| row.opacity(theme::OPACITY_DIM_ROW))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(name.to_owned())),
            )
            .when(model.can_start() && shows_button, |item| {
                item.child(menu_button(row, has_menu, model))
            })
            .map(|item| {
                if let Some(game) = dead {
                    let focus = Focus::Game(row, game);
                    let on = model.can_start() && model.checks.games.available(game);
                    item.child(
                        small_text(ui_text::DEAD)
                            .text_color(rgb(theme::TEXT_ALERT))
                            .mr(px(theme::SPACE)),
                    )
                    .child(
                        button(
                            ("sign-in", row),
                            ui_text::SIGN_IN,
                            Kind::Secondary,
                            model.focus() == Some(focus),
                            on,
                        )
                        .px(px(theme::SPACE_BAR))
                        .when(on, |button| {
                            button.on_click(move |_, _, cx| {
                                cx.defer(move |cx| popup::activate(focus, cx))
                            })
                        }),
                    )
                } else {
                    item.children([Game::Lol, Game::Valorant].map(|game| {
                        self.game_button(row, game, running.filter(|_| is_target), model, cx)
                    }))
                }
            })
    }

    fn game_button(
        &self,
        row: usize,
        game: Game,
        target: Option<&Target>,
        model: &PopupModel,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let here = (row, game);
        let has_focus = model.focus() == Some(Focus::Game(row, game));
        let available = model.checks.games.available(game);
        let can_start = model.can_start() && available;
        let is_busy = matches!(model.accounts(), Accounts::Names(names)
            if names.get(row).map(String::as_str) == model.busy_account());
        let in_colour = can_start && (has_focus || self.hovered == Some(here));
        let content = if target.is_some_and(|target| target.game == game) {
            spinner()
        } else {
            let icon = game_icon(game, in_colour, cx);
            // In the row of a switch or of a change, the buttons are off. The
            // other rows are dim as a whole.
            let is_off = !available || target.is_some() || is_busy;
            div()
                .when(is_off, |icon| icon.opacity(theme::OPACITY_DISABLED_ICON))
                .child(icon)
                .into_any_element()
        };
        let id = match game {
            Game::Lol => ("lol", row),
            Game::Valorant => ("valorant", row),
        };
        div()
            .id(id)
            .relative()
            .flex_none()
            .size(px(theme::CONTROL_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::RADIUS_CONTROL))
            .bg(rgb(if has_focus {
                theme::BG_CONTROL_HOVER
            } else {
                theme::BG_CONTROL
            }))
            .role(gpui::Role::Button)
            .aria_label(ui_text::game_name(game))
            .when(has_focus, |button| button.aria_active_descendant())
            .when(!available, |button| {
                button
                    .aria_description(ui_text::missing_game(game))
                    .tooltip(move |_, cx| cx.new(|_| Hint(ui_text::missing_game(game))).into())
            })
            .when(can_start, |button| {
                button
                    .cursor_pointer()
                    .hover(|button| button.bg(rgb(theme::BG_CONTROL_HOVER)))
                    .active(|button| button.bg(rgb(theme::BG_CONTROL_PRESSED)))
                    .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                        if *hovered {
                            view.hovered = Some(here);
                        } else if view.hovered == Some(here) {
                            view.hovered = None;
                        }
                        cx.notify();
                    }))
                    .on_click(move |_, _, cx| {
                        cx.defer(move |cx| popup::activate(Focus::Game(row, game), cx));
                    })
            })
            .child(content)
            .when(has_focus, |button| button.child(focus_ring(0.0)))
    }
}

/// The button of a row that opens the account menu.
fn menu_button(row: usize, is_open: bool, model: &PopupModel) -> Stateful<Div> {
    icon_button(("menu", row), ICON_ELLIPSIS)
        .when(is_open, |button| button.bg(rgb(theme::BG_CONTROL_HOVER)))
        .hover(|button| button.bg(rgb(theme::BG_CONTROL_HOVER)))
        .on_click(move |_, _, cx| {
            cx.defer(move |cx| popup::activate(Focus::Menu(row), cx));
        })
        .when(model.focus() == Some(Focus::Menu(row)), |button| {
            button.child(focus_ring(0.0))
        })
}

/// The row of an account that gets a new name.
fn rename_row(row: usize, field: &Entity<TextField>, model: &PopupModel) -> Stateful<Div> {
    div()
        .id(("row", row))
        .flex_none()
        .h(px(theme::ROW_HEIGHT))
        .pl(px(theme::SPACE))
        .pr(px(theme::SPACE_CONTROL))
        .flex()
        .items_center()
        .gap(px(theme::SPACE_CONTROL))
        .child(
            field_box(field_border(model))
                .h(px(theme::CONTROL_HEIGHT))
                .flex_1()
                .min_w_0()
                .child(field.clone()),
        )
        .child(form_button(0, ui_text::SAVE, model).px(px(theme::SPACE_BAR)))
}

/// The line around the text field.
fn field_border(model: &PopupModel) -> u32 {
    if model.name_in_use() {
        theme::BORDER_ALERT
    } else if model.focus() == Some(Focus::Name) {
        theme::BORDER_FOCUS
    } else {
        theme::BORDER_STRONG
    }
}

fn field_box(border: u32) -> Div {
    div()
        .px(px(theme::SPACE))
        .flex()
        .items_center()
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(rgb(theme::BG_CANVAS))
        .border_1()
        .border_color(rgb(border))
}

/// A button of a form. It is off while the app cannot use the name.
fn form_button(index: usize, now: Button, model: &PopupModel) -> Stateful<Div> {
    let is_on = now.action != Action::UseName || model.can_use_name();
    let kind = if now.action == Action::UseName {
        Kind::Main
    } else {
        Kind::Secondary
    };
    let has_focus = model.focus() == Some(Focus::Action(index));
    button(("action", index), now.label, kind, has_focus, is_on).when(is_on, |button| {
        button.on_click(move |event, _, cx| {
            if event.click_count() <= 1 {
                cx.defer(move |cx| popup::press_form(index, cx));
            }
        })
    })
}

/// The form of a new account. While the save runs, it shows only the name.
fn form(content: AnyElement, border: u32, model: &PopupModel) -> Div {
    let is_open = matches!(model.screen(), Screen::Adding(_));
    let help = if model.name_in_use() {
        small_text(ui_text::NAME_IN_USE).text_color(rgb(theme::TEXT_ALERT))
    } else {
        small_text(ui_text::NAME_HELP)
    };
    let field = div()
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_LIST))
        .when(!is_open, |field| field.opacity(theme::OPACITY_DISABLED))
        .child(small_text(ui_text::NAME_LABEL).text_color(rgb(theme::TEXT_SECONDARY)))
        .child(field_box(border).h(px(theme::FIELD_HEIGHT)).child(content))
        .child(help);
    let form = div()
        .p(px(theme::SPACE_MESSAGE))
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_MESSAGE))
        .child(field);
    if !is_open {
        return form;
    }
    let actions = ui_text::FORM_ACTIONS.into_iter().enumerate();
    form.child(
        div()
            .text_color(rgb(theme::TEXT_SECONDARY))
            .child(ui_text::FORM_TEXT),
    )
    .child(
        div()
            .flex()
            .gap(px(theme::SPACE))
            .children(actions.map(|(index, now)| form_button(index, now, model).flex_1())),
    )
}

/// The top edge of the account menu in the popup. The menu is below its row.
/// When there is no space, it is above the row, or as low as possible.
/// `scroll` is the offset of the list. It is zero or negative.
fn menu_top(row: usize, rows: usize, scroll: f32) -> f32 {
    let row_top = theme::BAR_HEIGHT
        + theme::SPACE_LIST
        + row as f32 * (theme::ROW_HEIGHT + theme::SPACE_ROW)
        + scroll;
    let below = row_top + theme::ROW_HEIGHT;
    let above = row_top - theme::MENU_HEIGHT;
    let popup = theme::list_height(rows) + 2.0 * theme::BAR_HEIGHT;
    let last = popup - theme::MENU_HEIGHT - theme::SPACE_CONTROL;
    if below <= last {
        below
    } else if above >= theme::SPACE_CONTROL {
        above
    } else {
        last
    }
}

/// The account menu. The part around it catches each click, and a click there
/// closes only the menu.
fn account_menu(top: f32, model: &PopupModel) -> Div {
    let items = MENU.map(|item| {
        let (id, path, colour) = match item {
            MenuItem::Rename => ("rename", ICON_PENCIL, theme::TEXT_PRIMARY),
            MenuItem::Remove => ("remove", ICON_TRASH, theme::TEXT_ALERT),
        };
        let has_focus = model.focus() == Some(Focus::Item(item));
        div()
            .id(id)
            .h(px(theme::CONTROL_HEIGHT))
            .px(px(theme::SPACE))
            .flex()
            .items_center()
            .gap(px(theme::SPACE))
            .rounded(px(theme::RADIUS_CONTROL))
            .text_color(rgb(colour))
            .cursor_pointer()
            .when(has_focus, |item| item.bg(rgb(theme::BG_CONTROL_HOVER)))
            .hover(|item| item.bg(rgb(theme::BG_CONTROL_HOVER)))
            .active(|item| item.bg(rgb(theme::BG_CONTROL_PRESSED)))
            .on_click(move |_, _, cx| {
                cx.defer(move |cx| popup::activate(Focus::Item(item), cx));
            })
            .child(icon(path, colour))
            .child(ui_text::menu_item(item))
    });
    let shadow = |y: f32, blur: f32, colour: u32| BoxShadow {
        color: rgba(colour).into(),
        offset: point(px(0.0), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: false,
    };
    let menu = div()
        .absolute()
        .top(px(top))
        .right(px(theme::MENU_RIGHT))
        .w(px(theme::MENU_WIDTH))
        .p(px(theme::SPACE_CONTROL))
        .flex()
        .flex_col()
        .rounded(px(theme::RADIUS_POPUP))
        .bg(rgb(theme::BG_CONTROL))
        .border_1()
        .border_color(rgb(theme::BORDER_STRONG))
        .shadow(vec![
            shadow(12.0, 32.0, 0x0000_0073),
            shadow(2.0, 6.0, 0x0000_004D),
        ])
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(items);
    div()
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.defer(popup::close_menu))
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.defer(popup::close_menu))
        .child(menu)
}

/// The picture of a game, or its short name when the picture is missing.
fn game_icon(game: Game, in_colour: bool, cx: &App) -> AnyElement {
    match cx.global::<AppState>().icons().get(game) {
        Some(icon) => img(icon)
            .size(px(theme::GAME_ICON))
            .grayscale(!in_colour)
            .into_any_element(),
        None => small_text(ui_text::game_short_name(game))
            .text_color(rgb(if in_colour {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            }))
            .into_any_element(),
    }
}

fn icon(path: &'static str, colour: u32) -> Svg {
    svg()
        .path(path)
        .flex_none()
        .size(px(theme::ICON))
        .text_color(rgb(colour))
}

/// The progress ring. It does not turn when Windows has no animations.
fn spinner() -> AnyElement {
    icon(ICON_SPINNER, theme::TEXT_SECONDARY)
        .with_timed_transformation(
            TimedTransformation::new(theme::SPINNER_TURN)
                .from(Transformation::rotate(percentage(0.0)))
                .to(Transformation::rotate(percentage(1.0))),
        )
        .into_any_element()
}

fn small_text(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(theme::SMALL_LINE))
        .text_color(rgb(theme::TEXT_MUTED))
        .child(text.into())
}

/// The ring of the keyboard focus, with a space to the control.
fn focus_ring(gap: f32) -> Div {
    let out = px(-gap - if gap > 0.0 { theme::FOCUS_RING } else { 0.0 });
    div()
        .absolute()
        .top(out)
        .bottom(out)
        .left(out)
        .right(out)
        .rounded(px(theme::RADIUS_CONTROL + gap))
        .border(px(theme::FOCUS_RING))
        .border_color(rgb(theme::BORDER_FOCUS))
}

/// The look of a button.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Main,
    Secondary,
    /// The button erases something.
    Alert,
}

/// A button with a text.
fn button(
    id: impl Into<ElementId>,
    label: &'static str,
    kind: Kind,
    has_focus: bool,
    is_on: bool,
) -> Stateful<Div> {
    let (bg, hover, pressed, text) = match kind {
        Kind::Main => (
            theme::BG_PRIMARY,
            theme::BG_PRIMARY_HOVER,
            theme::BG_PRIMARY_PRESSED,
            theme::TEXT_ON_PRIMARY,
        ),
        Kind::Secondary => (
            theme::BG_CONTROL,
            theme::BG_CONTROL_HOVER,
            theme::BG_CONTROL_PRESSED,
            theme::TEXT_PRIMARY,
        ),
        Kind::Alert => (
            theme::BG_ALERT,
            theme::BG_ALERT_HOVER,
            theme::BG_ALERT,
            theme::TEXT_ALERT,
        ),
    };
    div()
        .id(id)
        .relative()
        .h(px(theme::CONTROL_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(rgb(bg))
        .text_color(rgb(text))
        .font_weight(FontWeight::MEDIUM)
        .when(is_on, |button| {
            button
                .cursor_pointer()
                .hover(move |button| button.bg(rgb(hover)))
                .active(move |button| button.bg(rgb(pressed)))
        })
        .when(!is_on, |button| button.opacity(theme::OPACITY_DISABLED))
        .child(label)
        .when(has_focus, |button| {
            // A white ring on a white button needs a space.
            let gap = if kind == Kind::Main {
                theme::FOCUS_GAP
            } else {
                0.0
            };
            button.child(focus_ring(gap))
        })
}

/// A button with only an icon.
fn icon_button(id: impl Into<ElementId>, path: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(theme::CLOSE_WIDTH))
        .h(px(theme::CONTROL_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_CONTROL))
        .cursor_pointer()
        .active(|button| button.bg(rgb(theme::BG_CONTROL_PRESSED)))
        .child(icon(path, theme::TEXT_SECONDARY))
}

fn close_button(model: &PopupModel) -> Stateful<Div> {
    icon_button("close", ICON_CLOSE)
        .hover(|button| button.bg(rgb(theme::BG_CONTROL)))
        .on_click(|_, _, cx| cx.defer(popup::close))
        .when(model.focus() == Some(Focus::Close), |button| {
            button.child(focus_ring(0.0))
        })
}

/// The header: the app, the account and the game of a message, or a title.
fn header(model: &PopupModel, cx: &App) -> Div {
    let title = |text: SharedString| {
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    };
    let bar = div()
        .h(px(theme::BAR_HEIGHT))
        .flex_none()
        .pl(px(theme::SPACE_BAR))
        .pr(px(theme::SPACE))
        .flex()
        .items_center()
        .gap(px(theme::SPACE))
        .border_b_1()
        .border_color(rgb(theme::BORDER_DEFAULT));
    let bar = match model.header() {
        Header::Title(text) => bar.pl(px(theme::SPACE_MESSAGE)).child(title(text.into())),
        Header::Target(target) => bar
            .child(game_icon(target.game, true, cx))
            .child(title(target.account.clone().into()))
            .child(small_text(ui_text::game_name(target.game))),
        Header::App => bar
            .child(icon(ICON_MARK, theme::TEXT_PRIMARY))
            .child(title(APP_NAME.into())),
    };
    bar.child(close_button(model))
}

struct Hint(String);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        small_text(self.0.clone())
            .text_color(rgb(theme::TEXT_PRIMARY))
            .bg(rgb(theme::BG_CONTROL))
            .p(px(theme::SPACE))
            .rounded(px(theme::RADIUS_CONTROL))
    }
}

/// Show saved values as unavailable until each feature can apply its choice.
fn choices(model: &PopupModel, settings: bool) -> Div {
    let rows = ui_text::choices(model.preferences)
        .into_iter()
        .enumerate()
        .map(|(index, (label, on))| {
            let track = div()
                .w(px(theme::SWITCH_WIDTH))
                .h(px(theme::SWITCH_HEIGHT))
                .rounded_full()
                .flex()
                .items_center()
                .px(px(theme::SPACE_CONTROL))
                .bg(rgb(if on {
                    theme::BG_PRIMARY
                } else {
                    theme::BG_CONTROL
                }))
                .when(on, |track| track.justify_end())
                .when(!on, |track| {
                    track.border_1().border_color(rgb(theme::BORDER_STRONG))
                })
                .child(
                    div()
                        .size(px(theme::SWITCH_THUMB))
                        .rounded_full()
                        .bg(rgb(if on {
                            theme::BG_PANEL
                        } else {
                            theme::TEXT_MUTED
                        })),
                );
            div()
                .id(("choice", index))
                .role(gpui::Role::Label)
                .aria_label(format!(
                    "{} {}",
                    label,
                    if on { ui_text::ON } else { ui_text::OFF }
                ))
                .aria_description(ui_text::UNAVAILABLE)
                .tooltip(|_, cx| cx.new(|_| Hint(ui_text::UNAVAILABLE.into())).into())
                .h(px(theme::ROW_HEIGHT))
                .flex()
                .items_center()
                .justify_between()
                .px(px(theme::SPACE))
                .text_color(rgb(theme::TEXT_SECONDARY))
                .child(label)
                .child(track.opacity(theme::OPACITY_DISABLED))
        });
    div()
        .child(div().p(px(theme::SPACE_LIST)).children(rows))
        .when(settings, |body| {
            body.child(
                div()
                    .flex()
                    .items_center()
                    .h(px(theme::CONTROL_HEIGHT + 2.0 * theme::SPACE))
                    .px(px(theme::SPACE_MESSAGE))
                    .child(small_text(ui_text::UNAVAILABLE)),
            )
        })
}

/// A question, a wait or a problem.
fn message(message: &Message, model: &PopupModel, max_height: f32) -> Div {
    let heading = div()
        .flex()
        .items_start()
        .gap(px(theme::SPACE))
        .when(message.is_problem, |heading| {
            heading.child(
                div()
                    .pt(px(theme::SPACE_ROW))
                    .child(icon(ICON_ALERT, theme::TEXT_ALERT)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::SEMIBOLD)
                .child(message.title.clone()),
        );
    let text = div()
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_CONTROL))
        .child(heading)
        .child(
            div()
                .text_color(rgb(theme::TEXT_SECONDARY))
                .child(message.text.clone()),
        );
    let wait = match model.screen() {
        Screen::Working(_, step) => {
            let left = match step {
                Some(WorkStep::Manual(
                    ManualStep::Notice(left)
                    | ManualStep::SignIn(left)
                    | ManualStep::SecondFactor(left),
                )) => Some(*left),
                _ => None,
            };
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::SPACE))
                    .child(spinner())
                    .child(div().flex_1().child(ui_text::work_step(*step)))
                    .children(left.map(|time| small_text(ui_text::time_left(time)))),
            )
        }
        Screen::Setup(Page::Checking | Page::Saving) => Some(
            div()
                .flex()
                .items_center()
                .gap(px(theme::SPACE))
                .child(spinner())
                .child(ui_text::WAIT),
        ),
        Screen::Waiting(_, left) => Some(
            div()
                .flex()
                .items_center()
                .gap(px(theme::SPACE))
                .child(spinner())
                .child(div().flex_1().child(ui_text::WAITS))
                .child(small_text(ui_text::time_left(*left))),
        ),
        _ => None,
    };
    let actions = message.actions.iter().enumerate().map(|(index, action)| {
        let kind = match action.action {
            Action::Remove => Kind::Alert,
            Action::Cancel => Kind::Secondary,
            Action::Close if matches!(model.screen(), Screen::Working(..)) => Kind::Secondary,
            _ if index == 0 => Kind::Main,
            _ => Kind::Secondary,
        };
        let has_focus = model.focus() == Some(Focus::Action(index));
        let shown = message.clone();
        button(("action", index), action.label, kind, has_focus, true)
            .on_click(move |event, _, cx| {
                // The second click of a double click is not an answer to the
                // question that comes after the first one.
                if event.click_count() <= 1 {
                    let shown = shown.clone();
                    cx.defer(move |cx| popup::press(index, &shown, cx));
                }
            })
            .flex_1()
    });
    let actions = div().flex().gap(px(theme::SPACE)).children(actions);
    let container = div().flex().flex_col();
    let scroll = |height: f32| {
        div()
            .id("message-body")
            .max_h(px((max_height - height).max(theme::TEXT_LINE)))
            .overflow_y_scroll()
    };
    let padding = theme::SPACE_MESSAGE;
    let action_height = theme::CONTROL_HEIGHT + padding;
    match model.screen() {
        Screen::Setup(Page::Options | Page::Settings) => {
            let settings = matches!(model.screen(), Screen::Setup(Page::Settings));
            let height = theme::CONTROL_HEIGHT + 2.0 * theme::SPACE + 1.0;
            let footer = div()
                .flex()
                .items_center()
                .justify_between()
                .p(px(theme::SPACE))
                .border_t_1()
                .border_color(rgb(theme::BORDER_DEFAULT));
            let footer = if settings {
                footer
                    .child(footer_button(Focus::Action(0), None, model))
                    .child(
                        small_text(format!("{} {}", APP_NAME, env!("CARGO_PKG_VERSION")))
                            .pr(px(theme::SPACE)),
                    )
            } else {
                footer.child(actions.flex_1())
            };
            container
                .child(scroll(height).child(choices(model, settings)))
                .child(footer)
        }
        Screen::Setup(Page::Hello | Page::Ready) => {
            let checks = model.checks;
            let passed = [
                checks.windows,
                checks.hello,
                checks.client,
                checks.games.lol || checks.games.valorant,
            ];
            let requirements = div()
                .flex()
                .flex_col()
                .p(px(padding))
                .gap(px(theme::SPACE))
                .children(
                    ui_text::REQUIREMENTS
                        .into_iter()
                        .zip(passed)
                        .map(|(label, ok)| {
                            div()
                                .flex()
                                .gap(px(theme::SPACE))
                                .items_center()
                                .child(icon(
                                    if ok { ICON_CHECK } else { ICON_ALERT },
                                    theme::TEXT_SECONDARY,
                                ))
                                .when(!ok, |row| row.text_color(rgb(theme::TEXT_ALERT)))
                                .child(label)
                        }),
                );
            container
                .child(
                    scroll(action_height).child(requirements).child(
                        div()
                            .px(px(padding))
                            .pt(px(padding))
                            .pb(px(theme::SPACE_BAR))
                            .text_color(rgb(theme::TEXT_SECONDARY))
                            .child(message.text.clone()),
                    ),
                )
                .child(actions.px(px(padding)).pb(px(padding)))
        }
        _ => {
            let buttons = !message.actions.is_empty();
            container
                .child(
                    scroll(if buttons { action_height } else { 0.0 }).child(
                        div()
                            .p(px(padding))
                            .flex()
                            .flex_col()
                            .gap(px(padding))
                            .child(text)
                            .children(wait),
                    ),
                )
                .when(buttons, |body| {
                    body.child(actions.px(px(padding)).pb(px(padding)))
                })
        }
    }
}

/// The footer: "Add account" and "Quit", or the steps, or the result.
fn footer(model: &PopupModel) -> Div {
    let (on, status) = match model.screen() {
        Screen::Running(_, step) => (
            ui_text::step_number(*step),
            Some((spinner(), ui_text::step(*step).to_owned())),
        ),
        Screen::Done(target) => (
            ui_text::STEP_COUNT,
            Some((
                icon(ICON_CHECK, theme::TEXT_PRIMARY).into_any_element(),
                ui_text::done(target.game),
            )),
        ),
        Screen::Working(_, step) => (
            ui_text::save_step_number(*step),
            Some((spinner(), ui_text::work_step(*step))),
        ),
        Screen::Saved(name, kind) => (
            ui_text::STEP_COUNT,
            Some((
                icon(ICON_CHECK, theme::TEXT_PRIMARY).into_any_element(),
                ui_text::saved(name, *kind),
            )),
        ),
        _ => (0, None),
    };
    let footer = div()
        .relative()
        .h(px(theme::BAR_HEIGHT))
        .flex_none()
        .flex()
        .items_center();
    let Some((status_icon, text)) = status else {
        return footer
            .border_t_1()
            .border_color(rgb(theme::BORDER_DEFAULT))
            .px(px(theme::SPACE_LIST))
            .justify_between()
            .map(|footer| {
                // A row has no space for a text below its field.
                if model.name_in_use() {
                    footer.child(
                        small_text(ui_text::NAME_IN_USE_SHORT)
                            .px(px(theme::SPACE))
                            .text_color(rgb(theme::TEXT_ALERT)),
                    )
                } else {
                    footer
                        .child(footer_button(Focus::Add, Some(ICON_PLUS), model))
                        .child(
                            div()
                                .flex()
                                .gap(px(theme::SPACE_CONTROL))
                                .child(
                                    icon_button("settings", ICON_SETTINGS)
                                        .role(gpui::Role::Button)
                                        .aria_label(ui_text::SETTINGS)
                                        .tooltip(|_, cx| {
                                            cx.new(|_| Hint(ui_text::SETTINGS.into())).into()
                                        })
                                        .hover(|button| button.bg(rgb(theme::BG_CONTROL)))
                                        .on_click(|_, _, cx| {
                                            cx.defer(|cx| popup::activate(Focus::Settings, cx))
                                        })
                                        .when(model.focus() == Some(Focus::Settings), |button| {
                                            button.aria_active_descendant().child(focus_ring(0.0))
                                        }),
                                )
                                .child(footer_button(Focus::Quit, None, model)),
                        )
                }
            });
    };
    // A bar without a space between the parts: the result, or a change that
    // has only one step.
    let is_whole = matches!(
        model.screen(),
        Screen::Done(_)
            | Screen::Saved(..)
            | Screen::Working(Work::Rename { .. } | Work::Remove(_), _)
    );
    let steps = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(theme::STEP_HEIGHT))
        .flex()
        .when(!is_whole, |steps| steps.gap(px(theme::SPACE_ROW)))
        .children((0..ui_text::STEP_COUNT).map(|step| {
            div().flex_1().h_full().bg(rgb(if step < on {
                theme::TEXT_PRIMARY
            } else {
                theme::BORDER_DEFAULT
            }))
        }));
    footer
        .pt(px(theme::STEP_HEIGHT))
        .pl(px(theme::SPACE_BAR))
        .pr(px(theme::SPACE_MESSAGE))
        .gap(px(theme::SPACE))
        .child(steps)
        .child(status_icon)
        .child(div().flex_1().min_w_0().truncate().child(text))
}

/// A button of the footer: "Add account" or "Quit".
fn footer_button(focus: Focus, path: Option<&'static str>, model: &PopupModel) -> Stateful<Div> {
    let (id, label) = match focus {
        Focus::Add => ("add", ui_text::ADD_ACCOUNT),
        Focus::Action(0) => ("back", ui_text::BACK),
        _ => ("quit", ui_text::QUIT),
    };
    div()
        .id(id)
        .relative()
        .h(px(theme::CONTROL_HEIGHT))
        .px(px(theme::SPACE))
        .flex()
        .items_center()
        .gap(px(theme::SPACE_LIST))
        .rounded(px(theme::RADIUS_CONTROL))
        .text_color(rgb(theme::TEXT_SECONDARY))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|button| button.bg(rgb(theme::BG_CONTROL)))
        .active(|button| button.bg(rgb(theme::BG_CONTROL_PRESSED)))
        .on_click(move |_, _, cx| cx.defer(move |cx| popup::activate(focus, cx)))
        .children(path.map(|path| icon(path, theme::TEXT_SECONDARY)))
        .child(label)
        .when(model.focus() == Some(focus), |button| {
            button.child(focus_ring(0.0))
        })
}

impl Render for PopupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<AppState>().model().clone();
        let now = model.message();
        let body = match (&now, model.accounts()) {
            (Some(now), _) => {
                let max_height = window
                    .display(cx)
                    .map(|d| {
                        f32::from(d.visible_bounds().size.height)
                            - 2.0 * crate::config::SCREEN_MARGIN
                            - theme::BAR_HEIGHT
                    })
                    .unwrap_or(f32::MAX);
                if matches!(model.screen(), Screen::List) && now.actions.is_empty() {
                    div()
                        .child(message(now, &model, max_height - theme::BAR_HEIGHT))
                        .child(footer(&model))
                } else {
                    message(now, &model, max_height)
                }
            }
            _ if matches!(model.screen(), Screen::Adding(_)) => {
                let field = self.field.as_ref().map(|(_, field)| field.clone());
                let content = div().size_full().children(field).into_any_element();
                div().child(form(content, field_border(&model), &model))
            }
            _ if matches!(model.screen(), Screen::Working(Work::Add(_), _)) => {
                let name = model.busy_account().unwrap_or_default().to_owned();
                let content = div().truncate().child(name).into_any_element();
                div()
                    .child(form(content, theme::BORDER_STRONG, &model))
                    .child(footer(&model))
            }
            (None, Accounts::Names(names)) => div()
                .child(self.rows(names, &model, cx))
                .child(footer(&model)),
            (None, Accounts::Unreadable(_)) => div(),
        };

        // The window gets the height of the content. The canvas fills the
        // panel, so its bounds are the bounds of the content.
        let last = Rc::clone(&self.height);
        let measure = canvas(
            move |bounds, _, cx| {
                let height = bounds.size.height;
                if last.replace(height) != height {
                    cx.defer(move |cx| popup::fit_height(height, cx));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let panel = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS_POPUP))
            .overflow_hidden()
            .bg(rgb(theme::BG_PANEL))
            .child(measure)
            .child(header(&model, cx))
            .child(body)
            .children(model.menu().map(|row| {
                let rows = match model.accounts() {
                    Accounts::Names(names) => names.len(),
                    Accounts::Unreadable(_) => 0,
                };
                let scroll = f32::from(self.scroll.offset().y);
                account_menu(menu_top(row, rows, scroll), &model)
            }))
            .child(
                // The line around the popup takes no space from the content.
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(theme::RADIUS_POPUP))
                    .border_1()
                    .border_color(rgb(theme::BORDER_DEFAULT)),
            );

        div()
            .id("popup")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.defer(popup::pointer_used);
            })
            .size_full()
            .font_family(theme::FONT)
            .text_size(px(theme::TEXT_SIZE))
            .line_height(px(theme::TEXT_LINE))
            .text_color(rgb(theme::TEXT_PRIMARY))
            .child(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_stays_in_the_popup() {
        // The drawing has three rows and the menu of the second one.
        assert_eq!(menu_top(1, 3, 0.0), 120.0);
        for rows in 1..=12_usize {
            for row in 0..rows {
                // The list scrolls so far that the row is in sight.
                let hidden = (row + 1).saturating_sub(theme::MAX_ROWS);
                let scroll = -(hidden as f32) * (theme::ROW_HEIGHT + theme::SPACE_ROW);
                let top = menu_top(row, rows, scroll);
                let popup = theme::list_height(rows) + 2.0 * theme::BAR_HEIGHT;
                assert!(top >= theme::SPACE_CONTROL, "{row} of {rows}");
                assert!(top + theme::MENU_HEIGHT <= popup, "{row} of {rows}");
            }
        }
    }
}
