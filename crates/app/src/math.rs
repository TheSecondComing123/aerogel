//! LaTeX in the chat, between `$` or `\(` in a line and between `$$` or `\[` on its own.
use std::sync::Arc;

use gpui::{App, Div, Font, Pixels, RenderImage, Rgba, SharedString, Size, Window, div, font, img, prelude::*, px, size};
use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_svg::{SvgColorSyntax, SvgOptions, render_to_svg_with_color_syntax};
use ratex_types::{color::Color, math_style::MathStyle};

use crate::Theme;

/// KaTeX's own, in the browser too: its letters are small for their size.
const SCALE: f32 = 1.21;
/// The most one message's formulas may cover together, in square ems, whoever sends them.
const MOST: f32 = 200.;
/// The tallest one formula may be, in ems: a thin line covers next to nothing.
const TALLEST: f32 = 40.;
/// Longer words are broken anywhere.
const WORD: usize = 24;
/// Around a formula, for the strokes that reach past its box.
const EDGE: Pixels = px(1.);

#[derive(Debug, PartialEq)]
enum Piece<'a> {
    Text(&'a str),
    /// Without its delimiters, and whether it gets a line to itself.
    Math(&'a str, bool),
}

/// Prices stay prices: the `$` that opens has no space after it, and the one that closes no space
/// before it and no digit after it. `web/src/lib/math.ts` does the same.
fn read(text: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let (mut from, mut at) = (0, 0);
    while let Some(next) = text[at..].chars().next() {
        let rest = &text[at..];
        let found = [("$$", "$$", true), ("\\[", "\\]", true), ("\\(", "\\)", false), ("$", "$", false)]
            .into_iter()
            .find_map(|(open, close, display)| {
                let inside = rest.strip_prefix(open)?;
                let end = closing(inside, close)?;
                let (math, after) = (&inside[..end], &inside[end + close.len()..]);
                let price = open == "$"
                    && (math.starts_with(char::is_whitespace)
                        || math.ends_with(char::is_whitespace)
                        || after.starts_with(|c: char| c.is_ascii_digit())
                        || shell(math, after));
                (!math.trim().is_empty() && !price).then_some((math, display, text.len() - after.len()))
            });
        let Some((math, display, end)) = found else {
            at += next.len_utf8();
            // "\$" is a dollar sign.
            if next == '\\' && text[at..].starts_with('$') {
                at += 1;
            }
            continue;
        };
        if from < at {
            pieces.push(Piece::Text(&text[from..at]));
        }
        pieces.push(Piece::Math(math, display));
        (from, at) = (end, end);
    }
    if from < text.len() {
        pieces.push(Piece::Text(&text[from..]));
    }
    pieces
}

/// "$HOME/$USER": what looks like it closes starts another name.
fn shell(math: &str, after: &str) -> bool {
    let letter = |c: char| c.is_ascii_alphabetic() || c == '_';
    let named = math.chars().take(2).filter(|&c| letter(c)).count() == 2;
    after.starts_with(|c| letter(c) || c == '{') && (named || math.ends_with(['/', ':', '=', '.', ',', '"', '\'', '@', '+', '-']))
}

/// Where `close` is, past anything escaped.
fn closing(text: &str, close: &str) -> Option<usize> {
    let mut at = 0;
    while !text[at..].starts_with(close) {
        let mut letters = text[at..].chars();
        let letter = letters.next()?;
        at += letter.len_utf8();
        if letter == '\\' {
            at += letters.next()?.len_utf8();
        }
    }
    Some(at)
}

#[derive(Clone)]
struct Formula {
    picture: Arc<RenderImage>,
    size: Size<Pixels>,
    /// How much of the height is above the line the letters stand on.
    above: Pixels,
    display: bool,
}

enum Part {
    Text(SharedString),
    Math(Formula),
    Space,
    /// A line may end here.
    Break,
}

/// A message with formulas in it, ready to draw.
pub struct Typeset(Vec<Part>);

/// None if there are no formulas, or one we can't read: then the message is shown as written.
pub fn typeset(text: &str, theme: &Theme, cx: &App) -> Option<Typeset> {
    let pieces = read(text);
    if !pieces.iter().any(|piece| matches!(piece, Piece::Math(..))) {
        return None;
    }
    let mut left = MOST;
    let mut parts = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Math(math, display) => parts.push(Part::Math(draw(math, display, &mut left, theme, cx)?)),
            Piece::Text(text) => {
                for (i, word) in text.replace("\\$", "$").split(char::is_whitespace).enumerate() {
                    if i > 0 {
                        parts.push(Part::Space);
                    }
                    let letters: Vec<_> = word.chars().collect();
                    for (i, some) in letters.chunks(WORD).enumerate() {
                        if i > 0 {
                            parts.push(Part::Break);
                        }
                        parts.push(Part::Text(some.iter().collect::<String>().into()));
                    }
                }
            }
        }
    }
    Some(Typeset(parts))
}

fn draw(math: &str, display: bool, left: &mut f32, theme: &Theme, cx: &App) -> Option<Formula> {
    let list = lay_out(math, display, theme.ink)?;
    let (width, height) = (list.width as f32, (list.height + list.depth) as f32);
    *left -= width * height;
    if *left < 0. || !fits(&list) {
        return None;
    }
    let em = theme.text * SCALE;
    let options = SvgOptions {
        font_size: em.into(),
        padding: f32::from(EDGE).into(),
        embed_glyphs: true,
        ..Default::default()
    };
    let svg = render_to_svg_with_color_syntax(&list, &options, SvgColorSyntax::Rgb);
    // It gives its size in points, and we count in pixels.
    let picture = cx.svg_renderer().render_single_frame(svg.as_bytes(), 0.75).ok()?;
    Some(Formula { picture, size: size(px(width * em), px(height * em)), above: px(list.height as f32 * em), display })
}

/// Not a number doesn't.
fn fits(list: &ratex_types::DisplayList) -> bool {
    let (width, height) = (list.width as f32, (list.height + list.depth) as f32);
    0. < width && width <= MOST && 0. < height && height <= TALLEST
}

fn lay_out(math: &str, display: bool, ink: Rgba) -> Option<ratex_types::DisplayList> {
    let nodes = ratex_parser::parse(math).ok()?;
    let options = LayoutOptions {
        style: if display { MathStyle::Display } else { MathStyle::Text },
        color: Color { r: ink.r, g: ink.g, b: ink.b, a: ink.a },
        ..Default::default()
    };
    let laid = layout(&nodes, &options);
    validate_layout(&laid).ok()?;
    Some(to_display_list(&laid))
}

impl Typeset {
    /// Frees the pictures.
    pub fn drop(self, cx: &mut App) {
        for part in self.0 {
            if let Part::Math(formula) = part {
                cx.drop_image(formula.picture, None);
            }
        }
    }

    /// The message in lines no wider than `room`. `id` is the message's.
    pub fn show(&self, id: usize, room: Pixels, theme: &Theme, window: &Window) -> Div {
        let family: Font = font(theme.font.clone());
        let system = window.text_system();
        // As GPUI sets text on its own.
        let line = px((theme.text * std::f32::consts::GOLDEN_RATIO).round());
        let face = system.resolve_font(&family);
        // The font counts its descent as negative.
        let (up, down) = (system.ascent(face, px(theme.text)), system.descent(face, px(theme.text)).abs());
        let above = (line - up - down) / 2. + up;
        let mut lines = div().w_full().line_height(line).flex().flex_wrap().items_baseline();
        // What has no space in it stays together.
        let mut word: Option<Div> = None;
        for (i, part) in self.0.iter().enumerate() {
            let piece = match part {
                Part::Space => {
                    lines = lines.children(word.take().map(|word| word.mr(px(theme.text * 0.27))));
                    continue;
                }
                Part::Break => {
                    lines = lines.children(word.take());
                    continue;
                }
                Part::Text(text) => stand(above, line - above).child(div().self_start().child(text.clone())),
                Part::Math(formula) if formula.display || formula.size.width > room => {
                    lines = lines.children(word.take()).child(
                        div()
                            .id(("formula", id * 1000 + i))
                            .w_full()
                            .my(px(4.))
                            .overflow_x_scroll()
                            .restrict_scroll_to_axis()
                            .child(
                                div()
                                    .flex()
                                    .min_w_full()
                                    .w(formula.size.width)
                                    .when(formula.size.width < room, |line| line.justify_center())
                                    .child(formula.show()),
                            ),
                    );
                    continue;
                }
                Part::Math(formula) => formula.show(),
            };
            word = Some(word.unwrap_or_else(|| div().flex().flex_none().items_baseline().child(strut(above))).child(piece));
        }
        lines.children(word)
    }
}

impl Formula {
    fn show(&self) -> Div {
        stand(self.above, self.size.height - self.above).w(self.size.width).child(
            img(self.picture.clone())
                .absolute()
                .left(-EDGE)
                .top(-EDGE)
                .w(self.size.width + EDGE * 2.)
                .h(self.size.height + EDGE * 2.),
        )
    }
}

/// A box that lines up with others on a line `above` below its top.
fn stand(above: Pixels, below: Pixels) -> Div {
    // Taffy only finds the baseline of a row that has two things on it.
    div().relative().flex().flex_none().items_baseline().h(above + below).child(strut(above)).child(strut(above))
}

fn strut(above: Pixels) -> Div {
    div().flex_none().w_0().h(above)
}

#[cfg(test)]
mod tests {
    use super::{Piece::*, *};

    #[test]
    fn finds_formulas() {
        for (text, want) in [
            ("so $x^2$, right", vec![Text("so "), Math("x^2", false), Text(", right")]),
            ("$$\\int x$$", vec![Math("\\int x", true)]),
            ("\\(a\\) \\[b\\]", vec![Math("a", false), Text(" "), Math("b", true)]),
            ("$$ $$ $$x$$", vec![Text("$$ $$ "), Math("x", true)]),
            ("$n$th", vec![Math("n", false), Text("th")]),
            ("$\\text{\\$5}$", vec![Math("\\text{\\$5}", false)]),
            ("é $é$ é", vec![Text("é "), Math("é", false), Text(" é")]),
        ] {
            assert_eq!(read(text), want, "{text}");
        }
    }

    #[test]
    fn leaves_the_rest_alone() {
        for text in ["it's $5 and $10", "$5-$10", "$5 (not $3)", "\\$x$", "$", "$$", "$$$$", "$ x $", "$x", "\\(x", "\\", "é", "cp $HOME/$USER .", "$A:$B", "PATH=$PATH:${HOME}/bin", "\"${A}\" \"${B}\"", "$FOO$BAR"] {
            assert_eq!(read(text), [Text(text)], "{text}");
        }
    }

    #[test]
    fn lays_out_what_it_can_read() {
        let ink = Rgba { r: 1., g: 1., b: 1., a: 1. };
        for math in ["\\frac{-b\\pm\\sqrt{b^2-4ac}}{2a}", "\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}", "\\ce{2H2 + O2 -> 2H2O}"] {
            assert!(lay_out(math, true, ink).is_some_and(|list| list.width > 1. && fits(&list)), "{math}");
        }
        for math in ["\\rule{0.0001em}{2000000em}", "\\rule{0.01em}{15000em}", "\\rule{100000em}{0.001em}"] {
            assert!(!lay_out(math, true, ink).is_some_and(|list| fits(&list)), "{math}");
        }
        for math in ["\\frac{1", "\\nope", "\\def\\a{\\a\\a}\\a", &"{".repeat(500)] {
            assert!(lay_out(math, true, ink).is_none(), "{math}");
        }
    }
}
