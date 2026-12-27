use std::ops::Range;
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
struct F { text: String, anchor: usize, cursor: usize, most: usize }
impl F {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
    pub fn decorated(&self, marker: &str) -> bool {
        surrounding(&self.text, &self.selection(), marker)
    }
    pub fn bulleted(&self) -> bool {
        self.text[lines_of(&self.text, &self.selection())].split('\n').all(|line| line.starts_with("- "))
    }
    pub fn bullet(&mut self) {
        let on = lines_of(&self.text, &self.selection());
        let (from, back) = (self.selection().start - on.start, self.text.len() - self.selection().end);
        let remove = self.bulleted();
        let changed = self.text[on.clone()].split('\n').map(|line| match line.strip_prefix("- ") {
            Some(rest) if remove => rest.into(),
            Some(_) => line.into(),
            None => format!("- {line}"),
        }).collect::<Vec<String>>().join("\n");
        let mut text = self.text.clone();
        text.replace_range(on.clone(), &changed);
        if text.encode_utf16().count() > self.most { return; }
        let had = self.text[on.start..].starts_with("- ");
        self.text = text;
        let first = if remove { from.saturating_sub(2) } else if had { from } else { from + 2 };
        self.cursor = self.text.len() - back.min(self.text.len() - on.start);
        self.anchor = (on.start + first).min(self.cursor);
    }
}
fn main() {
    // two bullets, selected from the start to the beginning of the second line (shift-down)
    let text = "- a😀\n- b".to_string();
    let sel = text.find('\n').unwrap() + 1;
    let mut f = F { text, anchor: 0, cursor: sel, most: 2000 };
    f.bullet();
    println!("text={:?} anchor={} cursor={} boundary={}", f.text, f.anchor, f.cursor, f.text.is_char_boundary(f.cursor));
    // what drawing the format buttons does next
    println!("{}", f.decorated("**"));
}
