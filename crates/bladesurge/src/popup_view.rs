//! The look of the popup. The view draws the [`PopupModel`] of the app and
//! sends each click and each key to [`popup`].

use std::cell::Cell;
use std::rc::Rc;

use bladesurge_core::APP_NAME;
use bladesurge_core::riot::launch::Game;
use gpui::{
    AnyElement, App, Context, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    Pixels, Render, ScrollHandle, SharedString, Stateful, Svg, TimedTransformation, Transformation,
    Window, canvas, div, img, percentage, prelude::*, px, rgb, svg,
};

use crate::assets::{ICON_ALERT, ICON_CHECK, ICON_CLOSE, ICON_MARK, ICON_SPINNER};
use crate::popup::{self, AppState};
use crate::popup_model::{Accounts, Action, Focus, Move, PopupModel, Screen, Target};
use crate::theme;
use crate::ui_text::{self, Message};

/// The view of the popup.
pub struct PopupView {
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The game button under the pointer. Its icon has colour.
    hovered: Option<(usize, Game)>,
    /// The height of the content at the last look.
    height: Rc<Cell<Pixels>>,
}

impl PopupView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_global::<AppState>(|_, cx| cx.notify()).detach();
        Self {
            focus,
            scroll: ScrollHandle::new(),
            hovered: None,
            height: Rc::new(Cell::new(px(0.0))),
        }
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
                cx.defer(popup::close);
                return;
            }
            "enter" | "space" => {
                if !event.is_held
                    && let Some(focus) = cx.global::<AppState>().model().focus()
                {
                    cx.defer(move |cx| popup::activate(focus, cx));
                }
                return;
            }
            _ => return,
        };
        let state = cx.global_mut::<AppState>();
        state.model_mut().move_focus(direction);
        if let Some(Focus::Game(row, _)) = state.model().focus() {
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
        let running = match model.screen() {
            Screen::Running(target, _) => Some(target),
            _ => None,
        };
        let is_target = running.is_some_and(|target| target.account == name);
        let is_dim = !model.can_start() && !is_target;
        let has_focus = matches!(model.focus(), Some(Focus::Game(now, _)) if now == row);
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
            .when(is_target || has_focus, |row| row.bg(rgb(theme::BG_HOVER)))
            .when(model.can_start(), |row| {
                row.hover(|row| row.bg(rgb(theme::BG_HOVER)))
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
            .children(
                [Game::Lol, Game::Valorant].map(|game| {
                    self.game_button(row, game, running.filter(|_| is_target), model, cx)
                }),
            )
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
        let can_start = model.can_start();
        let in_colour = can_start && (has_focus || self.hovered == Some(here));
        let content = if target.is_some_and(|target| target.game == game) {
            spinner()
        } else {
            let icon = game_icon(game, in_colour, cx);
            // The other button of the row of the switch is off.
            let is_off = target.is_some();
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

/// A button with a text.
fn button(
    id: impl Into<ElementId>,
    label: &'static str,
    is_main: bool,
    has_focus: bool,
) -> Stateful<Div> {
    let (bg, hover, pressed, text) = if is_main {
        (
            theme::BG_PRIMARY,
            theme::BG_PRIMARY_HOVER,
            theme::BG_PRIMARY_PRESSED,
            theme::TEXT_ON_PRIMARY,
        )
    } else {
        (
            theme::BG_CONTROL,
            theme::BG_CONTROL_HOVER,
            theme::BG_CONTROL_PRESSED,
            theme::TEXT_PRIMARY,
        )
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
        .cursor_pointer()
        .hover(move |button| button.bg(rgb(hover)))
        .active(move |button| button.bg(rgb(pressed)))
        .child(label)
        .when(has_focus, |button| {
            button.child(focus_ring(if is_main { theme::FOCUS_GAP } else { 0.0 }))
        })
}

fn close_button(model: &PopupModel) -> Stateful<Div> {
    div()
        .id("close")
        .relative()
        .flex_none()
        .w(px(theme::CLOSE_WIDTH))
        .h(px(theme::CONTROL_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::RADIUS_CONTROL))
        .cursor_pointer()
        .hover(|button| button.bg(rgb(theme::BG_CONTROL)))
        .active(|button| button.bg(rgb(theme::BG_CONTROL_PRESSED)))
        .on_click(|_, _, cx| cx.defer(popup::close))
        .child(icon(ICON_CLOSE, theme::TEXT_SECONDARY))
        .when(model.focus() == Some(Focus::Close), |button| {
            button.child(focus_ring(0.0))
        })
}

/// The header: the app, or the account and the game of a message.
fn header(model: &PopupModel, is_message: bool, cx: &App) -> Div {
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
    let bar = match model.target().filter(|_| is_message) {
        Some(target) => bar
            .child(game_icon(target.game, true, cx))
            .child(title(target.account.clone().into()))
            .child(small_text(ui_text::game_name(target.game))),
        None => bar
            .child(icon(ICON_MARK, theme::TEXT_PRIMARY))
            .child(title(APP_NAME.into())),
    };
    bar.child(close_button(model))
}

/// A question, a wait or a problem.
fn message(message: &Message, model: &PopupModel) -> Div {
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
        let is_main = index == 0 && action.action != Action::Cancel;
        let has_focus = model.focus() == Some(Focus::Action(index));
        let shown = message.clone();
        button(("action", index), action.label, is_main, has_focus)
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
    div()
        .p(px(theme::SPACE_MESSAGE))
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_MESSAGE))
        .child(text)
        .children(wait)
        .child(div().flex().gap(px(theme::SPACE)).children(actions))
}

/// The footer: "Quit", or the steps of a switch, or the result.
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
            .justify_end()
            .child(quit_button(model));
    };
    let is_done = on == ui_text::STEP_COUNT && matches!(model.screen(), Screen::Done(_));
    let steps = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(theme::STEP_HEIGHT))
        .flex()
        .when(!is_done, |steps| steps.gap(px(theme::SPACE_ROW)))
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

fn quit_button(model: &PopupModel) -> Stateful<Div> {
    div()
        .id("quit")
        .relative()
        .h(px(theme::CONTROL_HEIGHT))
        .px(px(theme::SPACE))
        .flex()
        .items_center()
        .rounded(px(theme::RADIUS_CONTROL))
        .text_color(rgb(theme::TEXT_SECONDARY))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|button| button.bg(rgb(theme::BG_CONTROL)))
        .active(|button| button.bg(rgb(theme::BG_CONTROL_PRESSED)))
        .on_click(|_, _, cx| cx.defer(|cx| popup::activate(Focus::Quit, cx)))
        .child(ui_text::QUIT)
        .when(model.focus() == Some(Focus::Quit), |button| {
            button.child(focus_ring(0.0))
        })
}

impl Render for PopupView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<AppState>().model().clone();
        let now = model.message();
        let body = match (&now, model.accounts()) {
            (Some(now), _) => div().child(message(now, &model)),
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
            .child(header(&model, now.is_some(), cx))
            .child(body)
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
