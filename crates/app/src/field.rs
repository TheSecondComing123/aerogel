//! A one-line text field, cut down from GPUI's `input` example.
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, ElementInputHandler, Entity, EntityInputHandler,
    FocusHandle, GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, ShapedLine, Style, TextAlign, TextRun,
    UTF16Selection, UnderlineStyle, Window, actions, div, fill, point, prelude::*, px, relative,
    size,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    field,
    [
        Backspace, Delete, DeleteWord, DeleteLine, Left, Right, WordLeft, WordRight, Home, End,
        SelectLeft, SelectRight, SelectWordLeft, SelectWordRight, SelectHome, SelectEnd, SelectAll,
        Paste, Cut, Copy, Submit, Bold, Italic, Link
    ]
);

pub fn bind_keys(cx: &mut App) {
    let on = Some("Field");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, on),
        KeyBinding::new("delete", Delete, on),
        KeyBinding::new("alt-backspace", DeleteWord, on),
        KeyBinding::new("cmd-backspace", DeleteLine, on),
        KeyBinding::new("left", Left, on),
        KeyBinding::new("right", Right, on),
        KeyBinding::new("alt-left", WordLeft, on),
        KeyBinding::new("alt-right", WordRight, on),
        KeyBinding::new("cmd-left", Home, on),
        KeyBinding::new("cmd-right", End, on),
        KeyBinding::new("home", Home, on),
        KeyBinding::new("end", End, on),
        KeyBinding::new("shift-left", SelectLeft, on),
        KeyBinding::new("shift-right", SelectRight, on),
        KeyBinding::new("alt-shift-left", SelectWordLeft, on),
        KeyBinding::new("alt-shift-right", SelectWordRight, on),
        KeyBinding::new("cmd-shift-left", SelectHome, on),
        KeyBinding::new("cmd-shift-right", SelectEnd, on),
        KeyBinding::new("cmd-a", SelectAll, on),
        KeyBinding::new("cmd-v", Paste, on),
        KeyBinding::new("cmd-x", Cut, on),
        KeyBinding::new("cmd-c", Copy, on),
        KeyBinding::new("enter", Submit, on),
        KeyBinding::new("cmd-b", Bold, Some("Chat")),
        KeyBinding::new("cmd-i", Italic, Some("Chat")),
        KeyBinding::new("cmd-k", Link, Some("Chat")),
    ]);
}

pub struct Field {
    pub focus: FocusHandle,
    text: String,
    /// The most it takes, in UTF-16 units, as the site counts them.
    most: usize,
    /// Where the selection started, and where the cursor is. The same when nothing is selected.
    anchor: usize,
    cursor: usize,
    /// Text still being composed, such as an accent or kanji.
    marked: Option<Range<usize>>,
    dragging: bool,
    /// As last drawn, with where its first letter was.
    drawn: Option<(ShapedLine, Bounds<Pixels>)>,
}

#[derive(Clone, Copy)]
enum To {
    Start,
    End,
    Letter(isize),
    Word(isize),
}

impl Field {
    pub fn new(text: String, most: usize, cx: &mut Context<Self>) -> Self {
        let end = text.len();
        Self {
            focus: cx.focus_handle(),
            text,
            most,
            anchor: end,
            cursor: end,
            marked: None,
            dragging: false,
            drawn: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Empties it.
    pub fn take(&mut self) -> String {
        (self.anchor, self.cursor, self.marked) = (0, 0, None);
        std::mem::take(&mut self.text)
    }

    /// Wrap a draft selection without cutting the markers in half at the message limit.
    /// Used only by chat; name and scheduling fields retain their original editing behavior.
    pub fn decorate(&mut self, before: &str, after: &str, cursor_after: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked.is_some() { return; }
        let range = self.selection();
        if let Some(selection) = decorate_selection(&mut self.text, range, before, after, cursor_after, self.most) {
            (self.anchor, self.cursor) = (selection.start, selection.end);
            window.notify_text_input_changed(&self.focus);
            window.notify_text_selection_changed(&self.focus);
            cx.notify();
        }
    }

    pub fn decorated(&self, marker: &str) -> bool {
        if marker == "- " { self.text.starts_with(marker) } else { surrounding(&self.text, &self.selection(), marker) }
    }

    pub fn bullet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked.is_some() { return; }
        if self.text.starts_with("- ") {
            self.text.drain(..2);
            self.anchor = self.anchor.saturating_sub(2);
            self.cursor = self.cursor.saturating_sub(2);
        } else if self.text.encode_utf16().count() + 2 <= self.most {
            self.text.insert_str(0, "- ");
            self.anchor += 2;
            self.cursor += 2;
        }
        window.notify_text_input_changed(&self.focus);
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn find(&self, to: To) -> usize {
        let (before, after) = self.text.split_at(self.cursor);
        match to {
            To::Start => 0,
            To::End => self.text.len(),
            To::Letter(..0) => before.grapheme_indices(true).next_back().map_or(0, |(i, _)| i),
            To::Letter(_) => self.cursor + after.graphemes(true).next().map_or(0, str::len),
            To::Word(..0) => before.unicode_word_indices().next_back().map_or(0, |(i, _)| i),
            To::Word(_) => after
                .unicode_word_indices()
                .next()
                .map_or(self.text.len(), |(i, word)| self.cursor + i + word.len()),
        }
    }

    fn go(&mut self, at: usize, select: bool, window: &Window, cx: &mut Context<Self>) {
        self.cursor = at;
        if !select {
            self.anchor = at;
        }
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn step(&mut self, to: To, select: bool, window: &Window, cx: &mut Context<Self>) {
        let selected = self.selection();
        // An arrow first drops the selection, on its own side.
        let at = match to {
            To::Letter(by) if !select && !selected.is_empty() => {
                if by < 0 { selected.start } else { selected.end }
            }
            to => self.find(to),
        };
        self.go(at, select, window, cx);
    }

    fn delete(&mut self, to: To, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection().is_empty() {
            self.cursor = self.find(to);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let selected = self.selection();
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.text[selected].into()));
        }
    }

    fn at(&self, position: Point<Pixels>) -> usize {
        let Some((line, bounds)) = &self.drawn else {
            return 0;
        };
        line.closest_index_for_x(position.x - bounds.left()).min(self.text.len())
    }

    fn from_utf16(&self, offset: usize) -> usize {
        let mut units = 0;
        self.text
            .char_indices()
            .find(|(_, c)| {
                let here = units >= offset;
                units += c.len_utf16();
                here
            })
            .map_or(self.text.len(), |(i, _)| i)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.from_utf16(range.start)..self.from_utf16(range.end)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let to = |at: usize| self.text[..at].encode_utf16().count();
        to(range.start)..to(range.end)
    }

    /// Puts `new` in place of `range`, else of the text being composed, else of the selection.
    /// Returns where it went.
    fn put(&mut self, range: Option<Range<usize>>, new: &str) -> Range<usize> {
        let range = range
            .map(|range| self.range_from_utf16(&range))
            .or(self.marked.take())
            .unwrap_or(self.selection());
        let kept = self.text.encode_utf16().count() - self.text[range.clone()].encode_utf16().count();
        let mut room = self.most.saturating_sub(kept);
        let new: String = new
            .graphemes(true)
            .filter(|letter| !letter.contains(char::is_control))
            .take_while(|letter| {
                let units = letter.encode_utf16().count();
                let fits = units <= room;
                room = room.saturating_sub(units);
                fits
            })
            .collect();
        self.text.replace_range(range.clone(), &new);
        let end = range.start + new.len();
        (self.anchor, self.cursor) = (end, end);
        range.start..end
    }
}

fn surrounding(text: &str, range: &Range<usize>, marker: &str) -> bool {
    let before = &text[..range.start];
    let after = &text[range.end..];
    before.ends_with(marker) && after.starts_with(marker)
        && (marker != "*" || !before.ends_with("**") && !after.starts_with("**"))
}

fn decorate_selection(text: &mut String, range: Range<usize>, before: &str, after: &str, cursor_after: bool, most: usize) -> Option<Range<usize>> {
    if !cursor_after && before == after && surrounding(text, &range, before) {
        text.drain(range.end..range.end + after.len());
        text.drain(range.start - before.len()..range.start);
        return Some(range.start - before.len()..range.end - before.len());
    }
    let label = if cursor_after && range.is_empty() { "link" } else { "" };
    if text.encode_utf16().count() + before.encode_utf16().count() + after.encode_utf16().count() + label.len() > most { return None; }
    text.insert_str(range.end, after);
    text.insert_str(range.start, label);
    text.insert_str(range.start, before);
    if cursor_after {
        let end = range.end + before.len() + label.len() + after.len().saturating_sub(1);
        Some(end..end)
    } else { Some(range.start + before.len()..range.end + before.len()) }
}

#[cfg(test)]
mod chat_format_tests {
    use super::*;

    #[test]
    fn wraps_and_unwraps_unicode_without_truncating() {
        let mut text = "🙂 hi".to_string();
        let selected = decorate_selection(&mut text, 0..4, "**", "**", false, 500).unwrap();
        assert_eq!(&text, "**🙂** hi");
        assert_eq!(selected, 2..6);
        assert!(surrounding(&text, &selected, "**"));
        assert_eq!(decorate_selection(&mut text, selected, "**", "**", false, 500), Some(0..4));
        assert_eq!(&text, "🙂 hi");
        let mut limit = "x".repeat(500);
        assert_eq!(decorate_selection(&mut limit, 0..1, "**", "**", false, 500), None);
        assert_eq!(limit.len(), 500);
    }

    #[test]
    fn link_placeholder_has_a_label() {
        let mut text = String::new();
        let cursor = decorate_selection(&mut text, 0..0, "[", "](https://)", true, 500).unwrap();
        assert_eq!(&text, "[link](https://)");
        assert_eq!(cursor.start, text.len() - 1);
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        actual.replace(self.range_to_utf16(&range));
        Some(self.text[range].into())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selection()),
            reversed: self.cursor < self.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.range_from_utf16(&range);
        self.anchor = range.start;
        self.go(range.end, true, window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.put(range, new);
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let put = self.put(range, new);
        if let Some(selected) = selected {
            let start = self.range_to_utf16(&put).start;
            let within = |at| self.from_utf16(start + at).min(put.end);
            (self.anchor, self.cursor) = (within(selected.start), within(selected.end));
        }
        self.marked = (!put.is_empty()).then_some(put);
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (line, bounds) = self.drawn.as_ref()?;
        let range = self.range_from_utf16(&range);
        Some(Bounds::from_corners(
            point(bounds.left() + line.x_for_index(range.start), bounds.top()),
            point(bounds.left() + line.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx).into_iter().collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.text[..self.at(point)].encode_utf16().count())
    }
}

/// The field itself, without a border or background. `accent` is for the cursor.
pub fn field(field: &Entity<Field>, accent: Rgba, window: &Window, cx: &App) -> impl IntoElement {
    macro_rules! on {
        ($div:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $do:expr),* $(,)?) => {
            $div$(.on_action(window.listener_for(field, |$this: &mut Field, _: &$action, $window, $cx| $do)))*
        };
    }
    let base = div()
        .key_context("Field")
        .track_focus(&field.read(cx).focus)
        .cursor_text()
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            window.listener_for(field, |this, event: &MouseDownEvent, window, cx| {
                let at = this.at(event.position);
                match event.click_count {
                    1 => {
                        this.dragging = true;
                        this.go(at, event.modifiers.shift, window, cx);
                    }
                    // Most names are one word, so a double click takes it all too.
                    _ => {
                        this.go(0, false, window, cx);
                        this.step(To::End, true, window, cx);
                    }
                }
            }),
        )
        .on_mouse_move(window.listener_for(field, |this, event: &MouseMoveEvent, window, cx| {
            if this.dragging {
                this.go(this.at(event.position), true, window, cx);
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            window.listener_for(field, |this, _: &MouseUpEvent, _, _| this.dragging = false),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            window.listener_for(field, |this, _: &MouseUpEvent, _, _| this.dragging = false),
        );
    on!(base,
        Backspace => |this, window, cx| this.delete(To::Letter(-1), window, cx),
        Delete => |this, window, cx| this.delete(To::Letter(1), window, cx),
        DeleteWord => |this, window, cx| this.delete(To::Word(-1), window, cx),
        DeleteLine => |this, window, cx| this.delete(To::Start, window, cx),
        Left => |this, window, cx| this.step(To::Letter(-1), false, window, cx),
        Right => |this, window, cx| this.step(To::Letter(1), false, window, cx),
        WordLeft => |this, window, cx| this.step(To::Word(-1), false, window, cx),
        WordRight => |this, window, cx| this.step(To::Word(1), false, window, cx),
        Home => |this, window, cx| this.step(To::Start, false, window, cx),
        End => |this, window, cx| this.step(To::End, false, window, cx),
        SelectLeft => |this, window, cx| this.step(To::Letter(-1), true, window, cx),
        SelectRight => |this, window, cx| this.step(To::Letter(1), true, window, cx),
        SelectWordLeft => |this, window, cx| this.step(To::Word(-1), true, window, cx),
        SelectWordRight => |this, window, cx| this.step(To::Word(1), true, window, cx),
        SelectHome => |this, window, cx| this.step(To::Start, true, window, cx),
        SelectEnd => |this, window, cx| this.step(To::End, true, window, cx),
        SelectAll => |this, window, cx| {
            this.go(0, false, window, cx);
            this.step(To::End, true, window, cx);
        },
        Copy => |this, _window, cx| this.copy(cx),
        Cut => |this, window, cx| {
            this.copy(cx);
            if !this.selection().is_empty() {
                this.replace_text_in_range(None, "", window, cx);
            }
        },
        Paste => |this, window, cx| {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                this.replace_text_in_range(None, &text, window, cx);
            }
        },
    )
    .child(Line { field: field.clone(), accent })
}

struct Line {
    field: Entity<Field>,
    accent: Rgba,
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Option<(ShapedLine, Bounds<Pixels>)>;

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let field = self.field.read(cx);
        let style = window.text_style();
        let marked = field.marked.clone().unwrap_or(0..0);
        let run = |len, composing: bool| TextRun {
            len,
            font: style.font(),
            color: style.color,
            background_color: None,
            underline: composing.then(|| UnderlineStyle {
                color: Some(style.color),
                thickness: px(1.),
                wavy: false,
            }),
            strikethrough: None,
        };
        let runs = [
            run(marked.start, false),
            run(marked.len(), true),
            run(field.text.len() - marked.end, false),
        ];
        let runs: Vec<_> = runs.into_iter().filter(|run| run.len > 0).collect();
        let size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(field.text.clone().into(), size, &runs, None);
        // A name too long for the field slides left as far as the cursor needs.
        let hidden = (line.x_for_index(field.cursor) + px(2.) - bounds.size.width).max(px(0.));
        Some((line, bounds - point(hidden, px(0.))))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (line, at) = drawn.take().unwrap();
        let field = self.field.read(cx);
        let (focus, selected, cursor) = (field.focus.clone(), field.selection(), field.cursor);
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.field.clone()), cx);
        let x = |index| at.left() + line.x_for_index(index);
        if !selected.is_empty() {
            let from = point(x(selected.start), at.top());
            let to = point(x(selected.end), at.bottom());
            window.paint_quad(fill(Bounds::from_corners(from, to), Rgba { a: 0.35, ..self.accent }));
        }
        line.paint(at.origin, window.line_height(), TextAlign::Left, None, window, cx).ok();
        if focus.is_focused(window) && selected.is_empty() {
            let place = Bounds::new(point(x(cursor), at.top()), size(px(1.5), at.size.height));
            window.paint_quad(fill(place, self.accent));
        }
        self.field.update(cx, |field, _| field.drawn = Some((line, at)));
    }
}
