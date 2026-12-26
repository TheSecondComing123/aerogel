//! What a button has to say for a moment, on a plate above it.
use std::time::{Duration, Instant};

use gpui::{Anchor, Context, Div, IntoElement, ParentElement, Styled, Window, anchored, deferred, div, px};

use crate::theme::Edge;
use crate::{FADE_IN, FADE_OUT, Stage};

const STAY: Duration = Duration::from_secs(4);

#[derive(Clone, Copy)]
pub struct Note {
    come: Instant,
    /// Until it starts to go.
    until: Instant,
}

impl Note {
    /// One that is there already stays for longer.
    pub fn say(note: &mut Option<Self>, cx: &mut Context<Stage>) {
        let now = Instant::now();
        let come = note.filter(|note| note.shows(now)).map_or(now, |note| note.come);
        *note = Some(Self { come, until: now + STAY });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STAY).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    pub fn shows(&self, now: Instant) -> bool {
        self.strength(now) > 0.
    }

    fn strength(&self, now: Instant) -> f32 {
        let part = |since: Instant, of: Duration| (now.saturating_duration_since(since).as_secs_f32() / of.as_secs_f32()).min(1.);
        (1. - (1. - part(self.come, FADE_IN)).powi(3)) * (1. - part(self.until, FADE_OUT)).powi(3)
    }
}

impl Stage {
    /// Goes into what holds the button.
    pub fn above(&self, note: &Option<Note>, words: Div, now: Instant, window: &Window) -> Option<impl IntoElement + use<>> {
        let strength = note.as_ref()?.strength(now);
        if strength == 0. {
            return None;
        }
        if strength < 1. {
            window.request_animation_frame();
        }
        let (still, off) = (self.still, 6. * (1. - strength));
        let (spot, corner, off) = match self.theme.bar_at {
            Edge::Bottom => (div().top(px(-6.)), Anchor::BottomLeft, off),
            Edge::Top => (div().bottom(px(-6.)), Anchor::TopLeft, -off),
        };
        let plate = self.panel().relative().px(px(10.)).py(px(5.)).max_w(px(340.)).child(words).opacity(strength).top(px(if still { 0. } else { off }));
        Some(spot.absolute().left_0().child(deferred(anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(plate))))
    }
}
