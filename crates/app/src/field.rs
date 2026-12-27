//! A text field, cut down from GPUI's `input` example. One line, or for the chat a few.
use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, ElementInputHandler, Entity, EntityInputHandler,
    FocusHandle, GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, SharedString, Style, TextAlign, TextRun,
    UTF16Selection, UnderlineStyle, Window, WrapAffinity, WrappedLine, actions, div, fill, point, prelude::*, px, relative,
    size,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    field,
    [
        Backspace, Delete, DeleteWord, DeleteLine, Left, Right, WordLeft, WordRight, Home, End,
        SelectLeft, SelectRight, SelectWordLeft, SelectWordRight, SelectHome, SelectEnd, SelectAll,
        Paste, Cut, Copy, Submit, Bold, Italic, Link, Up, Down, SelectUp, SelectDown, Top, Bottom,
        SelectTop, SelectBottom, NewLine
    ]
);

pub fn bind_keys(cx: &mut App) {
    let on = Some("Field");
    let tall = Some("Tall");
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
        KeyBinding::new("up", Up, tall),
        KeyBinding::new("down", Down, tall),
        KeyBinding::new("shift-up", SelectUp, tall),
        KeyBinding::new("shift-down", SelectDown, tall),
        KeyBinding::new("cmd-up", Top, tall),
        KeyBinding::new("cmd-down", Bottom, tall),
        KeyBinding::new("cmd-shift-up", SelectTop, tall),
        KeyBinding::new("cmd-shift-down", SelectBottom, tall),
        KeyBinding::new("shift-enter", NewLine, tall),
        KeyBinding::new("alt-enter", NewLine, tall),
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
    /// The most rows it shows at once. With one, it takes no line breaks.
    rows: usize,
    /// How far down it is scrolled, with more rows than that.
    scroll: Pixels,
    /// Where up and down are headed, past shorter rows.
    column: Option<Pixels>,
    drawn: Option<Drawn>,
}

/// The text as last drawn: each of its lines, wrapped, with where in the text it starts and how
/// far down it is.
struct Drawn {
    lines: Vec<(usize, Pixels, WrappedLine)>,
    /// Where its first letter is.
    at: Point<Pixels>,
    row: Pixels,
}

impl Drawn {
    fn new(text: SharedString, size: Pixels, row: Pixels, runs: &[TextRun], wrap: Option<Pixels>, window: &Window) -> Self {
        let (mut start, mut down) = (0, px(0.));
        let lines = window.text_system().shape_text(text, size, runs, wrap, None).unwrap_or_default();
        let lines = lines.into_iter().map(|line| {
            let place = (start, down);
            start += line.len() + 1;
            down += row * line.row_count() as f32;
            (place.0, place.1, line)
        }).collect();
        Self { lines, at: Point::default(), row }
    }

    fn height(&self) -> Pixels {
        self.lines.last().map_or(self.row, |(_, down, line)| *down + self.row * line.row_count() as f32)
    }

    /// The top of the cursor in front of this letter. `side` says on which row, where a line wraps.
    fn place(&self, index: usize, side: WrapAffinity) -> Point<Pixels> {
        let i = self.lines.partition_point(|(start, ..)| *start <= index).saturating_sub(1);
        let Some((start, down, line)) = self.lines.get(i) else { return self.at };
        let within = line.placed(self.row, TextAlign::Left, line.width()).position_for_index(index - start, side);
        self.at + point(px(0.), *down) + within.unwrap_or_default()
    }

    fn index(&self, position: Point<Pixels>) -> usize {
        let position = position - self.at;
        let i = self.lines.partition_point(|(_, down, _)| *down <= position.y).saturating_sub(1);
        let Some((start, down, line)) = self.lines.get(i) else { return 0 };
        let within = line.closest_index_for_position(position - point(px(0.), *down), self.row);
        start + within.unwrap_or_else(|edge| edge)
    }

    /// What to color for a selection, row by row.
    fn boxes(&self, selected: &Range<usize>) -> Vec<Bounds<Pixels>> {
        let mut boxes = Vec::new();
        for (start, down, line) in &self.lines {
            let end = start + line.len();
            if selected.end < *start || selected.start > end { continue }
            let from = self.place(selected.start.max(*start), WrapAffinity::Downstream);
            let to = self.place(selected.end.min(end), WrapAffinity::Upstream);
            for (i, row) in line.rows().enumerate() {
                let y = self.at.y + *down + self.row * i as f32;
                if y < from.y || y > to.y { continue }
                let left = if y == from.y { from.x } else { self.at.x };
                let mut right = if y == to.y { to.x } else { self.at.x + row.width() };
                // The line break is selected too.
                if y == to.y && selected.end > end { right += px(4.) }
                boxes.push(Bounds::from_corners(point(left, y), point(right, y + self.row)));
            }
        }
        boxes
    }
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
            rows: 1,
            scroll: px(0.),
            column: None,
            drawn: None,
        }
    }

    /// Takes line breaks, and grows up to this many rows.
    pub fn tall(mut self, rows: usize) -> Self {
        self.rows = rows;
        self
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
        surrounding(&self.text, &self.selection(), marker)
    }

    /// Whether every line of the selection is part of a list.
    pub fn bulleted(&self) -> bool {
        self.text[lines_of(&self.text, &self.selection())].split('\n').all(|line| line.starts_with("- "))
    }

    pub fn bullet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked.is_some() { return; }
        let (text, selection) = listed(&self.text, &self.selection());
        if text.encode_utf16().count() > self.most { return; }
        self.text = text;
        (self.anchor, self.cursor) = (selection.start, selection.end);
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
            To::Start => self.edge(px(-1.)),
            To::End => self.edge(Pixels::MAX),
            To::Letter(..0) => before.grapheme_indices(true).next_back().map_or(0, |(i, _)| i),
            To::Letter(_) => self.cursor + after.graphemes(true).next().map_or(0, str::len),
            To::Word(..0) => before.unicode_word_indices().next_back().map_or(0, |(i, _)| i),
            To::Word(_) => after
                .unicode_word_indices()
                .next()
                .map_or(self.text.len(), |(i, word)| self.cursor + i + word.len()),
        }
    }

    /// The first or last letter of the row the cursor is on.
    fn edge(&self, x: Pixels) -> usize {
        match &self.drawn {
            Some(drawn) if self.rows > 1 => {
                let here = drawn.place(self.cursor, WrapAffinity::Downstream);
                self.at(point(if x < px(0.) { drawn.at.x - px(1.) } else { x }, here.y + drawn.row / 2.))
            }
            _ if x < px(0.) => 0,
            _ => self.text.len(),
        }
    }

    fn rows(&mut self, by: f32, select: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(drawn) = &self.drawn else { return };
        let here = drawn.place(self.cursor, WrapAffinity::Downstream);
        let x = self.column.unwrap_or(here.x);
        let at = self.at(point(x, here.y + drawn.row * (by + 0.5)));
        self.go(at, select, window, cx);
        self.column = Some(x);
    }

    fn all(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.go(0, false, window, cx);
        self.go(self.text.len(), true, window, cx);
    }

    fn go(&mut self, at: usize, select: bool, window: &Window, cx: &mut Context<Self>) {
        self.cursor = at;
        self.column = None;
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
        let Some(drawn) = &self.drawn else {
            return 0;
        };
        // One line is all there is, however far above or below it the mouse is.
        let y = if self.rows == 1 { drawn.at.y } else { position.y };
        let at = drawn.index(point(position.x, y)).min(self.text.len());
        // The end of a row that wraps is the start of the next. Stay on this one.
        if at > 0 && drawn.place(at, WrapAffinity::Downstream).y > y {
            return self.text[..at].grapheme_indices(true).next_back().map_or(0, |(i, _)| i);
        }
        at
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
            .replace("\r\n", "\n")
            .graphemes(true)
            .filter(|letter| self.rows > 1 && *letter == "\n" || !letter.contains(char::is_control))
            .take_while(|letter| {
                let units = letter.encode_utf16().count();
                let fits = units <= room;
                room = room.saturating_sub(units);
                fits
            })
            .collect();
        self.text.replace_range(range.clone(), &new);
        let end = range.start + new.len();
        (self.anchor, self.cursor, self.column) = (end, end, None);
        range.start..end
    }
}

/// Makes the lines of a selection a list, or no longer one, and says where the selection is then.
fn listed(text: &str, selection: &Range<usize>) -> (String, Range<usize>) {
    let on = lines_of(text, selection);
    let lines: Vec<&str> = text[on.clone()].split('\n').collect();
    let remove = lines.iter().all(|line| line.starts_with("- "));
    let mut selected = selection.clone();
    let mut start = on.start;
    let changed: Vec<String> = lines.iter().map(|line| {
        let move_to = |end: &mut usize, was: usize| match line.starts_with("- ") {
            true if remove => *end -= was.saturating_sub(start).min(2),
            false if was >= start => *end += 2,
            _ => {}
        };
        move_to(&mut selected.start, selection.start);
        move_to(&mut selected.end, selection.end);
        start += line.len() + 1;
        match line.strip_prefix("- ") {
            Some(rest) if remove => rest.into(),
            Some(_) => line.to_string(),
            None => format!("- {line}"),
        }
    }).collect();
    (format!("{}{}{}", &text[..on.start], changed.join("\n"), &text[on.end..]), selected)
}

/// The whole lines a selection touches.
fn lines_of(text: &str, range: &Range<usize>) -> Range<usize> {
    let start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
    start..text[range.end..].find('\n').map_or(text.len(), |i| range.end + i)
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
        let drawn = self.drawn.as_ref()?;
        let range = self.range_from_utf16(&range);
        let from = drawn.place(range.start, WrapAffinity::Downstream);
        let to = drawn.place(range.end, WrapAffinity::Upstream);
        let right = if to.y == from.y { to.x } else { from.x };
        Some(Bounds::from_corners(from, point(right, from.y + drawn.row)))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        if range.is_empty() {
            return self.bounds_for_range(range, bounds, window, cx).into_iter().collect();
        }
        let range = self.range_from_utf16(&range);
        self.drawn.as_ref().map_or_else(Vec::new, |drawn| drawn.boxes(&range))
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
        .key_context(if field.read(cx).rows > 1 { "Field Tall" } else { "Field" })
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
                    2 if this.rows > 1 => {
                        let word = this.text.split_word_bound_indices().find(|(i, word)| (*i..i + word.len()).contains(&at));
                        if let Some((start, len)) = word.map(|(i, word)| (i, word.len())) {
                            this.go(start, false, window, cx);
                            this.go(start + len, true, window, cx);
                        }
                    }
                    // Most names are one word, so a double click takes it all too.
                    _ => this.all(window, cx),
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
        SelectAll => |this, window, cx| this.all(window, cx),
        Up => |this, window, cx| this.rows(-1., false, window, cx),
        Down => |this, window, cx| this.rows(1., false, window, cx),
        SelectUp => |this, window, cx| this.rows(-1., true, window, cx),
        SelectDown => |this, window, cx| this.rows(1., true, window, cx),
        Top => |this, window, cx| this.go(0, false, window, cx),
        Bottom => |this, window, cx| this.go(this.text.len(), false, window, cx),
        SelectTop => |this, window, cx| this.go(0, true, window, cx),
        SelectBottom => |this, window, cx| this.go(this.text.len(), true, window, cx),
        NewLine => |this, window, cx| this.replace_text_in_range(None, "\n", window, cx),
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

impl Line {
    fn runs(&self, window: &Window, cx: &App) -> (SharedString, Pixels, Vec<TextRun>) {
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
        let runs = runs.into_iter().filter(|run| run.len > 0).collect();
        (field.text.clone().into(), style.font_size.to_pixels(window.rem_size()), runs)
    }
}

/// Room for the cursor behind the last letter.
const CURSOR: Pixels = px(2.);

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Option<Drawn>;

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
        let row = window.line_height();
        let rows = self.field.read(cx).rows;
        if rows == 1 {
            style.size.height = row.into();
            return (window.request_layout(style, [], cx), ());
        }
        let (text, font, runs) = self.runs(window, cx);
        let id = window.request_measured_layout(style, move |known, room, window, _| {
            let width = known.width.unwrap_or(match room.width {
                AvailableSpace::Definite(width) => width,
                _ => px(0.),
            });
            let drawn = Drawn::new(text.clone(), font, row, &runs, Some(width - CURSOR), window);
            size(width, drawn.height().min(row * rows as f32))
        });
        (id, ())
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
        let (text, font, runs) = self.runs(window, cx);
        let field = self.field.read(cx);
        let wrap = (field.rows > 1).then(|| bounds.size.width - CURSOR);
        let mut drawn = Drawn::new(text, font, window.line_height(), &runs, wrap, window);
        let cursor = drawn.place(field.cursor, WrapAffinity::Downstream);
        // What is too long for the field moves as far as the cursor needs.
        let hidden = if wrap.is_some() {
            let most = (drawn.height() - bounds.size.height).max(px(0.));
            let down = field.scroll.min(cursor.y).max(cursor.y + drawn.row - bounds.size.height).clamp(px(0.), most);
            self.field.update(cx, |field, _| field.scroll = down);
            point(px(0.), down)
        } else {
            point((cursor.x + CURSOR - bounds.size.width).max(px(0.)), px(0.))
        };
        drawn.at = bounds.origin - hidden;
        Some(drawn)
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
        let drawn = drawn.take().unwrap();
        let field = self.field.read(cx);
        let (focus, selected, cursor) = (field.focus.clone(), field.selection(), field.cursor);
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.field.clone()), cx);
        if !selected.is_empty() {
            for place in drawn.boxes(&selected) {
                window.paint_quad(fill(place, Rgba { a: 0.35, ..self.accent }));
            }
        }
        for (_, down, line) in &drawn.lines {
            line.paint(drawn.at + point(px(0.), *down), drawn.row, TextAlign::Left, None, window, cx).ok();
        }
        if focus.is_focused(window) && selected.is_empty() {
            let place = Bounds::new(drawn.place(cursor, WrapAffinity::Downstream), size(px(1.5), drawn.row));
            window.paint_quad(fill(place, self.accent));
        }
        self.field.update(cx, |field, _| field.drawn = Some(drawn));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_keeps_the_selection_on_its_letters() {
        let on = |text: &str, from: usize, to: usize| {
            let (text, at) = listed(text, &(from..to));
            assert!(text.is_char_boundary(at.start) && text.is_char_boundary(at.end));
            (text.clone(), text[at].to_string())
        };
        // Up to the start of the last line, before its mark.
        assert_eq!(on("- a😀\n- b", 0, 8), ("a😀\nb".into(), "a😀\n".into()));
        assert_eq!(on("- a\n- b", 2, 7), ("a\nb".into(), "a\nb".into()));
        assert_eq!(on("a\nb", 0, 3), ("- a\n- b".into(), "a\n- b".into()));
        assert_eq!(on("- a\nb", 2, 5), ("- a\n- b".into(), "a\n- b".into()));
        assert_eq!(on("x\n- a\ny", 3, 3), ("x\na\ny".into(), "".into()));
        assert_eq!(on("", 0, 0), ("- ".into(), "".into()));
    }
}
