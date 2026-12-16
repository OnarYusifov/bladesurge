//! A text field for one line of text, for the name of an account.
//!
//! GPUI has no text field. This one follows the example `input.rs` of GPUI
//! (Apache-2.0). It has the caret, the selection, the clipboard, the keys and
//! the input methods of Windows. [`Edit`] holds the text and the selection and
//! has no window code. [`TextField`] draws it and gets the keys.
//!
//! The caret moves by one `char`. A sign that has more than one `char`, such as
//! some emoji, thus needs more than one key.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, FocusHandle, GlobalElementId, InspectorElementId, KeyDownEvent,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    Render, ShapedLine, SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle,
    Window, div, fill, point, prelude::*, px, relative, rgb, size,
};

use crate::theme;

// --------------------------------------------------------------- the text

/// The text and the selection. Each offset is a byte offset at the start of a
/// `char`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Edit {
    text: String,
    /// The fixed end of the selection.
    anchor: usize,
    /// The end of the selection with the caret.
    caret: usize,
    /// The part that an input method of Windows still changes.
    marked: Option<Range<usize>>,
    /// The text has at most this number of `char`.
    max: usize,
}

impl Edit {
    /// A text with all of it selected.
    fn new(text: &str, max: usize) -> Self {
        Self {
            text: text.to_owned(),
            anchor: 0,
            caret: text.len(),
            marked: None,
            max,
        }
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Put `new` in the place of `range`. The text gets no control character
    /// and does not become longer than the limit. Give the range of the new
    /// part.
    fn replace(&mut self, range: Range<usize>, new: &str) -> Range<usize> {
        let kept = self.text.chars().count() - self.text[range.clone()].chars().count();
        let new: String = new
            .chars()
            .filter(|sign| !sign.is_control())
            .take(self.max.saturating_sub(kept))
            .collect();
        self.text.replace_range(range.clone(), &new);
        let end = range.start + new.len();
        self.marked = None;
        self.put_caret(end, false);
        range.start..end
    }

    fn put_caret(&mut self, to: usize, selects: bool) {
        self.caret = to;
        if !selects {
            self.anchor = to;
        }
    }

    fn before(&self, offset: usize) -> usize {
        self.text[..offset]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn after(&self, offset: usize) -> usize {
        self.text[offset..]
            .chars()
            .next()
            .map_or(offset, |sign| offset + sign.len_utf8())
    }

    /// The key "left". Without Shift, a selection becomes a caret at its start.
    fn left(&mut self, selects: bool) {
        let selection = self.selection();
        let to = if selects || selection.is_empty() {
            self.before(self.caret)
        } else {
            selection.start
        };
        self.put_caret(to, selects);
    }

    fn right(&mut self, selects: bool) {
        let selection = self.selection();
        let to = if selects || selection.is_empty() {
            self.after(self.caret)
        } else {
            selection.end
        };
        self.put_caret(to, selects);
    }

    fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    fn backspace(&mut self) {
        let mut range = self.selection();
        if range.is_empty() {
            range.start = self.before(range.start);
        }
        self.replace(range, "");
    }

    fn delete(&mut self) {
        let mut range = self.selection();
        if range.is_empty() {
            range.end = self.after(range.end);
        }
        self.replace(range, "");
    }

    // Windows counts in UTF-16.

    fn offset_of_utf16(&self, offset: usize) -> usize {
        let mut units = 0;
        for (index, sign) in self.text.char_indices() {
            if units >= offset {
                return index;
            }
            units += sign.len_utf16();
        }
        self.text.len()
    }

    fn to_utf16(&self, offset: usize) -> usize {
        self.text[..offset].encode_utf16().count()
    }

    fn range_of_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.offset_of_utf16(range.start);
        start..self.offset_of_utf16(range.end).max(start)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    /// The part that new text of Windows replaces.
    fn target(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|range| self.range_of_utf16(&range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection())
    }
}

/// The new offset of the view, so that the caret is in sight. The text does
/// not move more than necessary, and no space stays free after its end.
fn scroll_to(old: Pixels, caret: Pixels, text: Pixels, width: Pixels) -> Pixels {
    let last = (text - width).max(px(0.0));
    let offset = old.min(caret).max(caret - width);
    offset.min(last).max(px(0.0))
}

// --------------------------------------------------------------- the field

/// The text field. It tells each change of its text to its observers.
pub struct TextField {
    focus: FocusHandle,
    edit: Edit,
    line: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    /// The part of the text that is out of sight at the left.
    scroll: Pixels,
    /// The pointer selects a part of the text.
    is_selecting: bool,
}

impl TextField {
    /// Make a field with a text of at most `max` characters. The text is
    /// selected, so that the first key replaces it.
    pub fn new(text: &str, max: usize, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            edit: Edit::new(text, max),
            line: None,
            bounds: None,
            scroll: px(0.0),
            is_selecting: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.edit.text
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Tell Windows and the observers about a change of the text.
    fn changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let selected = self.edit.selected();
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
        }
    }

    /// Use the keys that change the text or the caret. All other keys go to
    /// the popup, and the letters come through the input handler.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        let selects = modifiers.shift;
        let key = event.keystroke.key.as_str();
        // AltGr is Control and Alt together. It makes letters.
        let has_control = modifiers.control && !modifiers.alt;
        if has_control && matches!(key, "a" | "c" | "x" | "v") {
            match key {
                "a" => self.edit.select_all(),
                "c" => self.copy(cx),
                "x" => {
                    self.copy(cx);
                    let range = self.edit.selection();
                    self.edit.replace(range, "");
                }
                "v" => {
                    let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                    if let Some(text) = pasted {
                        let line = text.trim().replace(char::is_control, " ");
                        let range = self.edit.selection();
                        self.edit.replace(range, &line);
                    }
                }
                _ => {}
            }
        } else {
            // With Control, these keys do the same. They must not reach the
            // popup, because it moves its focus with the arrow keys.
            match key {
                "left" => self.edit.left(selects),
                "right" => self.edit.right(selects),
                "home" => self.edit.put_caret(0, selects),
                "end" => self.edit.put_caret(self.edit.text.len(), selects),
                "backspace" => self.edit.backspace(),
                "delete" => self.edit.delete(),
                _ => return,
            }
        }
        cx.stop_propagation();
        self.changed(window, cx);
    }

    /// The offset of the text at a place of the pointer.
    fn offset_at(&self, place: Point<Pixels>) -> usize {
        match (&self.bounds, &self.line) {
            (Some(bounds), Some(line)) if line.text.as_ref() == self.edit.text => {
                line.closest_index_for_x(place.x - bounds.left() + self.scroll)
            }
            _ => self.edit.caret,
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.click_count > 1 {
            self.edit.select_all();
        } else {
            self.is_selecting = true;
            let to = self.offset_at(event.position);
            self.edit.put_caret(to, event.modifiers.shift);
        }
        self.changed(window, cx);
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            let to = self.offset_at(event.position);
            self.edit.put_caret(to, true);
            self.changed(window, cx);
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }
}

/// The calls of Windows: the letters, and the input methods.
impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.edit.range_of_utf16(&range);
        actual.replace(self.edit.range_to_utf16(&range));
        Some(self.edit.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.edit.range_to_utf16(&self.edit.selection()),
            reversed: self.edit.caret < self.edit.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.edit.range_of_utf16(&range);
        self.edit.anchor = range.start;
        self.edit.caret = range.end;
        self.changed(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.edit.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.edit.marked.as_ref()?;
        Some(self.edit.range_to_utf16(marked))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit.marked = None;
        self.changed(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.edit.target(range);
        self.edit.replace(range, text);
        self.changed(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.edit.target(range);
        let new = self.edit.replace(range, text);
        if let Some(selected) = selected {
            // The selection counts from the start of the new part.
            let start = self.edit.to_utf16(new.start);
            let selected = start + selected.start..start + selected.end;
            let selected = self.edit.range_of_utf16(&selected);
            self.edit.anchor = selected.start.min(new.end);
            self.edit.caret = selected.end.min(new.end);
        }
        self.edit.marked = (!new.is_empty()).then_some(new);
        self.changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.line.as_ref()?;
        if line.text.as_ref() != self.edit.text {
            return None;
        }
        let range = self.edit.range_of_utf16(&range);
        let x = |offset| bounds.left() + line.x_for_index(offset) - self.scroll;
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        place: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.edit.to_utf16(self.offset_at(place)))
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("text-field")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .child(Line { field: cx.entity() })
    }
}

/// The element that draws the text, the selection and the caret.
struct Line {
    field: Entity<TextField>,
}

/// The parts of the line at their places.
struct Parts {
    line: ShapedLine,
    caret: Option<PaintQuad>,
    selection: Option<PaintQuad>,
    scroll: Pixels,
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Parts;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Parts {
        let field = self.field.read(cx);
        let edit = &field.edit;
        let style = window.text_style();
        let run = |length, is_marked: bool| TextRun {
            len: length,
            font: style.font(),
            color: style.color,
            background_color: None,
            underline: is_marked.then(|| UnderlineStyle {
                color: Some(style.color),
                thickness: px(1.0),
                wavy: false,
            }),
            strikethrough: None,
        };
        let marked = edit.marked.clone().unwrap_or(0..0);
        let runs: Vec<TextRun> = [
            run(marked.start, false),
            run(marked.len(), true),
            run(edit.text.len() - marked.end, false),
        ]
        .into_iter()
        .filter(|run| run.len > 0)
        .collect();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let text = SharedString::from(edit.text.clone());
        let line = window
            .text_system()
            .shape_line(text, font_size, &runs, None);

        let caret = line.x_for_index(edit.caret);
        // The caret has its own width, also at the end of the text.
        let width = bounds.size.width - px(theme::CARET_WIDTH);
        let scroll = scroll_to(field.scroll, caret, line.width(), width);
        let x = |offset| bounds.left() + line.x_for_index(offset) - scroll;
        let selection = edit.selection();
        let has_focus = field.focus.is_focused(window);
        let middle = bounds.center().y;
        let half = px(theme::ICON / 2.0);
        Parts {
            caret: (has_focus && selection.is_empty()).then(|| {
                let place = point(x(edit.caret), middle - half);
                let caret = size(px(theme::CARET_WIDTH), half * 2.0);
                fill(Bounds::new(place, caret), rgb(theme::TEXT_PRIMARY))
            }),
            selection: (has_focus && !selection.is_empty()).then(|| {
                fill(
                    Bounds::from_corners(
                        point(x(selection.start), bounds.top()),
                        point(x(selection.end), bounds.bottom()),
                    ),
                    rgb(theme::BORDER_STRONG),
                )
            }),
            line,
            scroll,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        parts: &mut Parts,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.field.read(cx).focus.clone();
        let handler = ElementInputHandler::new(bounds, self.field.clone());
        window.handle_input(&focus, handler, cx);
        if let Some(selection) = parts.selection.take() {
            window.paint_quad(selection);
        }
        let origin = point(bounds.left() - parts.scroll, bounds.top());
        // A text that does not draw is no reason to stop the app.
        let _ = parts.line.paint(
            origin,
            window.line_height(),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        if let Some(caret) = parts.caret.take() {
            window.paint_quad(caret);
        }
        let (line, scroll) = (parts.line.clone(), parts.scroll);
        self.field.update(cx, |field, _| {
            field.line = Some(line);
            field.bounds = Some(bounds);
            field.scroll = scroll;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str) -> Edit {
        let mut edit = Edit::new(text, 10);
        edit.put_caret(text.len(), false);
        edit
    }

    fn insert(edit: &mut Edit, text: &str) {
        let range = edit.target(None);
        edit.replace(range, text);
    }

    #[test]
    fn the_first_letter_replaces_the_old_name() {
        let mut edit = Edit::new("Main", 10);
        assert_eq!(edit.selected(), "Main");
        insert(&mut edit, "A");
        insert(&mut edit, "b");
        assert_eq!(edit.text, "Ab");
        assert_eq!(edit.selection(), 2..2);
    }

    #[test]
    fn the_caret_stays_between_two_characters() {
        let mut edit = edit("aş😀");
        for expected in [3, 1, 0, 0] {
            edit.left(false);
            assert_eq!(edit.caret, expected);
        }
        for expected in [1, 3, 7, 7] {
            edit.right(false);
            assert_eq!(edit.caret, expected);
        }
        edit.backspace();
        assert_eq!(edit.text, "aş");
        edit.backspace();
        edit.backspace();
        edit.backspace();
        assert_eq!(edit.text, "");
    }

    #[test]
    fn shift_selects_and_an_arrow_key_ends_the_selection() {
        let mut edit = edit("Main");
        edit.left(true);
        edit.left(true);
        assert_eq!(edit.selected(), "in");
        edit.left(false);
        assert_eq!(edit.selection(), 2..2);
        edit.right(true);
        edit.right(false);
        assert_eq!(edit.selection(), 3..3);
        edit.put_caret(0, true);
        edit.delete();
        assert_eq!(edit.text, "n");
        edit.delete();
        assert_eq!(edit.text, "");
        edit.delete();
        assert_eq!(edit.text, "");
    }

    #[test]
    fn the_text_has_a_limit_and_no_control_character() {
        let mut edit = edit("12345678");
        insert(&mut edit, "a\u{8}\nb😀c");
        assert_eq!(edit.text, "12345678ab");
        insert(&mut edit, "x");
        assert_eq!(edit.text, "12345678ab");
        edit.select_all();
        insert(&mut edit, "ş😀34567890ab");
        assert_eq!(edit.text.chars().count(), 10);
    }

    #[test]
    fn windows_counts_in_utf16() {
        let edit = edit("a😀b");
        assert_eq!(edit.range_to_utf16(&(1..5)), 1..3);
        assert_eq!(edit.range_of_utf16(&(1..3)), 1..5);
        assert_eq!(edit.range_of_utf16(&(0..99)), 0..6);
        // An offset in the middle of a pair goes to the end of the pair.
        assert_eq!(edit.offset_of_utf16(2), 5);
    }

    #[test]
    fn an_input_method_replaces_its_own_part() {
        let mut edit = edit("ab");
        let new = edit.replace(1..1, "かn");
        edit.marked = Some(new);
        insert(&mut edit, "漢");
        assert_eq!(edit.text, "a漢b");
        assert_eq!(edit.marked, None);
    }

    #[test]
    fn a_long_text_moves_only_to_show_the_caret() {
        let at = |old: f32, caret: f32, text: f32| {
            f32::from(scroll_to(px(old), px(caret), px(text), px(100.0)))
        };
        assert_eq!(at(0.0, 50.0, 60.0), 0.0);
        assert_eq!(at(0.0, 150.0, 150.0), 50.0);
        assert_eq!(at(50.0, 100.0, 150.0), 50.0, "the caret is in sight");
        assert_eq!(at(50.0, 20.0, 150.0), 20.0);
        assert_eq!(at(50.0, 110.0, 110.0), 10.0, "no free space at the end");
    }
}
