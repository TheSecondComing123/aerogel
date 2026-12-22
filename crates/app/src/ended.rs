use std::sync::Arc;
use std::time::Duration;

use call::Reason;
use gpui::{Div, Image, ImageFormat, div, img, prelude::*, px};

use crate::Theme;

/// A call between two blocks of aerogel, and what became of ours, if it's over. The site draws the same,
/// web/src/lib/Picture.svelte.
pub fn picture(reason: Option<&Reason>, theme: &Theme) -> Div {
    let left = matches!(reason, Some(Reason::HungUp));
    let ours = match reason {
        Some(Reason::Removed) => String::new(),
        _ => {
            let block = if left { "" } else { &block("#c8e2f7", "#8cc4f0") };
            let turn = if left || reason.is_none() { "" } else { r#"transform="rotate(7 536 343) translate(18 14)""# };
            let base = theme.base;
            let base = format!("rgb({},{},{})", (base.r * 255.) as u8, (base.g * 255.) as u8, (base.b * 255.) as u8);
            format!(
                r##"<g {turn}><rect x="368" y="210" width="336" height="266" rx="18" fill="{base}"/><g clip-path="url(#small)"><rect x="378" y="220" width="316" height="246" fill="#1d384b"/><svg x="378" y="220" width="316" height="246" viewBox="-40 340 930 704">{block}</svg></g></g>"##
            )
        }
    };
    let theirs = block("#fff", "#eaf3fb");
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 740 510"><clipPath id="big"><rect width="592" height="400" rx="10"/></clipPath><clipPath id="small"><rect x="378" y="220" width="316" height="246" rx="10"/></clipPath><g clip-path="url(#big)"><rect width="592" height="400" fill="#8cc4f0"/><svg width="592" height="400" viewBox="70 190 1214 820">{theirs}<g fill="#121820"><ellipse cx="515" cy="528" rx="215" ry="58"/><path d="M369 253 382 519A133 36 0 0 0 648 519L661 253Z" fill="#f08a72"/><path d="M369 253 379 464A136 36 0 0 0 651 464L661 253Z"/><ellipse cx="515" cy="253" rx="146" ry="36" fill="#2b3846"/></g></svg></g>{ours}</svg>"##
    );
    let (width, height) = (296., 204.);
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .child(img(Arc::new(Image::from_bytes(ImageFormat::SVG, svg.into_bytes()))).size_full())
        .when(left, |picture| {
            picture.child(
                div()
                    .absolute()
                    .left(px(width * 0.51 + 5.))
                    .bottom(px(height * 0.086 + 5.))
                    .px(px(5.))
                    .rounded(px(3.))
                    .bg(theme.label)
                    .text_size(px(theme.text - 2.))
                    .child("you"),
            )
        })
}

fn block(top: &str, front: &str) -> String {
    format!(
        r##"<path d="M180 590 320 470H860L720 590Z" fill="{top}"/><path d="M720 590 860 470V1200H720Z" fill="#3d7fb8"/><path d="M180 590H720V1200H180Z" fill="{front}"/><g fill="#121820"><rect x="416" y="664" width="72" height="142" rx="36"/><rect x="572" y="664" width="72" height="142" rx="36"/></g>"##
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
