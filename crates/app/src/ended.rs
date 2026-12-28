use std::sync::Arc;
use std::time::Duration;

use call::Reason;
use gpui::{Bounds, Div, Image, ImageFormat, Pixels, Point, Rgba, Size, Window, canvas, div, fill, img, point, prelude::*, px, rgb, size};

use crate::Theme;

/// The size of the picture, and of the larger tile in its corner.
const WHOLE: Size<Pixels> = size(px(296.), px(204.));
const TILE: Size<Pixels> = size(px(237.), px(160.));

/// Where that tile is on the first screen, which has `room` under its header.
pub fn tile(room: Size<Pixels>, spaces: usize, theme: &Theme) -> Bounds<Pixels> {
    let fit = fit(size(room.width, room.height + px(theme.header)), spaces);
    let whole = WHOLE.map(|side| side * fit.picture);
    let left = (room.width + px((WORDS + GAP) * fit.words) - whole.width) / 2.;
    Bounds::new(point(left, (room.height - px(theme.header) - whole.height) / 2.), TILE.map(|side| side * fit.picture))
}

/// How much larger than in a small window things are.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub words: f32,
    pub picture: f32,
}

/// The words grow a little with the `window`, less if many `spaces` are listed, and the
/// picture takes what they leave.
pub fn fit(window: Size<Pixels>, spaces: usize) -> Fit {
    let (width, height) = (window.width.as_f32(), window.height.as_f32());
    let tall = (510. + 52. * spaces as f32).max(715.);
    let words = (width / 1144.).min(height / tall).clamp(1., 1.6);
    let left = width * 0.8 - (WORDS + GAP) * words;
    let picture = (left / WHOLE.width.as_f32()).min(height * 0.55 / WHOLE.height.as_f32()).max(1.);
    Fit { words, picture }
}

/// How wide the words beside the picture are on the first screen, and how far apart the two are.
pub const WORDS: f32 = 330.;
pub const GAP: f32 = 72.;

/// A call between two blocks of aerogel, and what became of ours, if it's over: gone, unless we
/// were cut off. The site draws the same, web/src/lib/Picture.svelte. Before a call it has no eyes: `eyes` go on top.
pub fn picture(reason: Option<&Reason>, theme: &Theme, grown: f32) -> Div {
    let (big, small) = (hex(theme.accent), hex(theme.tints[0]));
    let still = |color| if reason.is_some() { ahead(color) } else { String::new() };
    let turn = match reason {
        None => "",
        _ => r#"transform="rotate(7 536 343) translate(18 14)""#,
    };
    let (ours, gap) = match reason {
        Some(Reason::Removed | Reason::HungUp) => (String::new(), String::new()),
        _ => {
            let block = figure(theme.accent, &still(theme.accent));
            let ours = format!(
                r##"<g {turn} clip-path="url(#small)"><rect x="378" y="220" width="316" height="246" fill="{small}"/><svg x="378" y="220" width="316" height="246" viewBox="-40 340 930 704">{block}</svg></g>"##
            );
            (ours, format!(r#"<rect {turn} x="368" y="210" width="336" height="266" rx="18"/>"#))
        }
    };
    let theirs = block("#fff", "#eaf3fb", &hex(shade(theme.accent)), &still(WHITE));
    // Few sizes, as each stays in memory.
    let drawn = [1., 1.5, 2.25].into_iter().find(|&drawn| grown <= drawn).unwrap_or(3.4);
    let (width, height) = (WHOLE.width.as_f32() * drawn, WHOLE.height.as_f32() * drawn);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 740 510"><clipPath id="big"><rect width="592" height="400" rx="10"/></clipPath><clipPath id="small"><rect x="378" y="220" width="316" height="246" rx="10"/></clipPath><mask id="gap" maskUnits="userSpaceOnUse" width="740" height="510"><rect width="740" height="510" fill="#fff"/>{gap}</mask><g mask="url(#gap)"><g clip-path="url(#big)"><rect width="592" height="400" fill="{big}"/><svg width="592" height="400" viewBox="70 190 1214 820">{theirs}{HAT}</svg></g></g>{ours}</svg>"##
    );
    div()
        .debug_selector(|| "picture".into())
        .relative()
        .flex_none()
        .w(WHOLE.width * grown)
        .h(WHOLE.height * grown)
        .child(img(Arc::new(Image::from_bytes(ImageFormat::SVG, svg.into_bytes()))).size_full())
}

const HAT: &str = r##"<g fill="#121820"><ellipse cx="515" cy="528" rx="215" ry="58"/><path d="M369 253 382 519A133 36 0 0 0 648 519L661 253Z" fill="#f08a72"/><path d="M369 253 379 464A136 36 0 0 0 651 464L661 253Z"/><ellipse cx="515" cy="253" rx="146" ry="36" fill="#2b3846"/></g>"##;

/// The front of the block that isn't ours in `picture`.
const WHITE: Rgba = Rgba { r: 1., g: 1., b: 1., a: 1. };

/// Whether a color is so dark that what is on it has to be light, as people's are in a light theme.
fn deep(color: Rgba) -> bool {
    0.21 * color.r * color.r + 0.72 * color.g * color.g + 0.07 * color.b * color.b < 0.2
}

/// Of the eyes on a block.
fn eye(block: Rgba) -> Rgba {
    if deep(block) { rgb(0xfbfcfe) } else { rgb(0x121820) }
}

/// Eyes that look ahead, on a block of `color`.
fn ahead(color: Rgba) -> String {
    format!(
        r##"<g fill="{}"><rect x="416" y="664" width="72" height="142" rx="36"/><rect x="572" y="664" width="72" height="142" rx="36"/></g>"##,
        hex(eye(color))
    )
}

/// Both blocks' eyes, on `gaze`, a place in the window. Without one they look `ahead`.
pub fn eyes(gaze: Option<Point<Pixels>>, theme: &Theme) -> impl IntoElement {
    let colors = [WHITE, WHITE, theme.accent, theme.accent];
    canvas(
        |_, _, _| {},
        move |picture, _, window, _| {
            looking(picture, gaze).into_iter().zip(colors).for_each(|(eye, on)| paint(eye, on, window));
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn paint(place: Bounds<Pixels>, block: Rgba, window: &mut Window) {
    window.paint_quad(fill(place, eye(block)).corner_radii(place.size.width / 2.));
}

/// Someone with their camera off: a block of `color`, `height` high without the hat that whoever
/// started the call has on. The eyes go `toward` something, each way from -1 to 1. The site draws
/// the same, web/src/lib/Block.svelte.
pub fn person(color: Rgba, hat: bool, height: f32, toward: Point<f32>) -> Div {
    let unit = height / 730.;
    let top = if hat { 200. } else { 470. };
    let (tall, hat) = (1200. - top, if hat { HAT } else { "" });
    let block = figure(color, "");
    let drawn = drawn(height) / 730.;
    let (across, down) = (680. * drawn, tall * drawn);
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{across}" height="{down}" viewBox="180 {top} 680 {tall}">{block}{hat}</svg>"##);
    let eyes = canvas(
        |_, _, _| {},
        move |place, _, window, _| {
            let face = place.origin + point(px(270. * unit), px((735. - top) * unit));
            pair(face, unit, toward).into_iter().for_each(|eye| paint(eye, color, window));
        },
    );
    div()
        .relative()
        .flex_none()
        .w(px(680. * unit))
        .h(px(tall * unit))
        .child(img(Arc::new(Image::from_bytes(ImageFormat::SVG, svg.into_bytes()))).size_full())
        .child(eyes.absolute().top_0().left_0().size_full())
}

/// How high a block is drawn to be shown `height` high. Each size stays in memory, and a new one
/// takes a moment to appear, so there are few: beside words, in a window, and filling a large screen.
fn drawn(height: f32) -> f32 {
    [32., 384.].into_iter().find(|&drawn| height <= drawn).unwrap_or(730.)
}

/// Which way to look at something `away`, and how far: less when it's close.
pub fn toward(away: Point<Pixels>) -> Point<f32> {
    let far = f32::from(away.x).hypot(away.y.into()) + 80.;
    point(f32::from(away.x) / far, f32::from(away.y) / far)
}

/// The eyes of a face with its middle at `face`.
fn pair(face: Point<Pixels>, unit: f32, toward: Point<f32>) -> [Bounds<Pixels>; 2] {
    [-78., 78.].map(|side| {
        let middle = face + point(px((toward.x * 90. + side) * unit), px(toward.y * 45. * unit));
        Bounds::centered_at(middle, size(px(72. * unit), px(142. * unit)))
    })
}

fn looking(picture: Bounds<Pixels>, gaze: Option<Point<Pixels>>) -> [Bounds<Pixels>; 4] {
    // The middle of each face, and the size of its block's units in the picture.
    let faces = [(point(px(74.1), px(106.3)), 0.195), (point(px(217.8), px(143.)), 0.136)];
    let grown = picture.size.width / WHOLE.width;
    let pairs = faces.map(|(face, unit)| {
        let (face, unit) = (picture.origin + face * grown, unit * grown);
        pair(face, unit, gaze.map_or(point(80. / 90., 0.), |gaze| toward(gaze - face)))
    });
    let [[a, b], [c, d]] = pairs;
    [a, b, c, d]
}

/// A block of `color`.
fn figure(color: Rgba, eyes: &str) -> String {
    let light = Rgba { r: (color.r + 1.) / 2., g: (color.g + 1.) / 2., b: (color.b + 1.) / 2., a: 1. };
    block(&hex(light), &hex(color), &hex(shade(color)), eyes)
}

/// Its side, which gets less light but keeps its hue.
fn shade(color: Rgba) -> Rgba {
    // A deep one would come out black.
    let least = if deep(color) { 0.75 } else { 0. };
    let less = |part: f32| 0.8 * part * part.max(least);
    Rgba { r: less(color.r), g: less(color.g), b: less(color.b), a: 1. }
}

pub fn hex(color: Rgba) -> String {
    format!("#{:06x}", u32::from(color) >> 8)
}

/// The faces reach under each other, or a line would show between them.
fn block(top: &str, front: &str, side: &str, eyes: &str) -> String {
    format!(
        r##"<path d="M180 620V590L320 470H860V480L720 620Z" fill="{top}"/><path d="M700 590H720L860 470V1200H700Z" fill="{side}"/><path d="M180 590H720V1200H180Z" fill="{front}"/>{eyes}"##
    )
}

/// A length of time as people say it, to the second, minute or hour.
pub fn spoken(time: Duration) -> String {
    let count = |n: u64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    match time.as_secs() {
        s @ 0..60 => count(s, "second"),
        s @ 60..3600 => count(s / 60, "minute"),
        s if s % 3600 < 60 => count(s / 3600, "hour"),
        s => format!("{} {}", count(s / 3600, "hour"), count(s % 3600 / 60, "minute")),
    }
}

/// Who the call was with, and who showed a screen in it, if anyone.
pub fn after(company: &[String], showed: &[String]) -> (String, Option<String>) {
    let with = match company {
        [] => "nobody else came.".into(),
        _ => format!("with {}.", crate::recent::names(company)),
    };
    let shared = match showed {
        [] => None,
        [you] if you == "you" => Some("you shared your screen.".into()),
        [one] => Some(format!("{one} shared a screen.")),
        _ => Some(format!("{} shared screens.", crate::recent::names(showed))),
    };
    (with, shared)
}

#[test]
fn a_call_is_summed_up_without_what_was_shown() {
    let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
    assert_eq!(after(&[], &[]), ("nobody else came.".into(), None));
    assert_eq!(after(&names(&["Ana"]), &names(&["you"])), ("with Ana.".into(), Some("you shared your screen.".into())));
    let (with, shared) = after(&names(&["Ana", "Ben", "Priya", "Kai"]), &names(&["you", "Ben"]));
    assert_eq!((with.as_str(), shared.as_deref()), ("with Ana, Ben and 2 others.", Some("you and Ben shared screens.")));
    assert_eq!(after(&names(&["Ana"]), &names(&["Ana"])).1.as_deref(), Some("Ana shared a screen."));
}

#[test]
fn eyes_follow_and_stay_on_the_face() {
    let picture = Bounds::new(point(px(150.), px(150.)), size(px(296.), px(204.)));
    // From the front of each block, below the hat.
    let faces = [(171.5, 276.8, 228.), (331., 404.6, 273.)];
    let at = |x: f32, y: f32| looking(picture, Some(point(px(x), px(y))));
    for (x, y) in [(0., 0.), (960., 0.), (0., 600.), (960., 600.), (224., 256.), (368., 293.)] {
        for (i, eye) in at(x, y).into_iter().enumerate() {
            let (left, right, top) = faces[i / 2];
            assert!(eye.left() > px(left) && eye.right() < px(right) && eye.top() > px(top), "{i} {eye:?}");
        }
    }
    for i in 0..4 {
        assert!(at(0., 300.)[i].left() < at(960., 300.)[i].left());
        assert!(at(300., 0.)[i].top() < at(300., 600.)[i].top());
    }
}

#[test]
fn blocks_are_drawn_no_larger_than_needed() {
    for (shown, want) in [(18., 32.), (22., 32.), (33., 384.), (384., 384.), (385., 730.)] {
        assert_eq!(drawn(shown), want);
    }
}

#[test]
fn speaks_time() {
    for (seconds, want) in [
        (0, "0 seconds"),
        (1, "1 second"),
        (59, "59 seconds"),
        (60, "1 minute"),
        (24 * 60 + 40, "24 minutes"),
        (3600, "1 hour"),
        (2 * 3600 + 61, "2 hours 1 minute"),
    ] {
        assert_eq!(spoken(Duration::from_secs(seconds)), want);
    }
}
