//! Lets you pick up your own picture in a call of two and throw it into another corner.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::{
    Canvas, Context, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, canvas, point, prelude::*, px,
};

use crate::{Stage, layout};

/// How far back a throw's speed is measured. Holding still for this long drops it instead.
const RECENT: Duration = Duration::from_millis(80);

/// How many seconds a throw would carry the picture on, to tell which corner it is meant for.
const CARRY: f32 = 0.2;

pub struct Grab {
    /// From the picture's top left to the mouse.
    offset: Point<Pixels>,
    /// Where the picture has just been.
    trail: VecDeque<(Instant, Point<Pixels>)>,
    /// Moved since, so it isn't just a click.
    dragged: bool,
}

impl Grab {
    /// Pixels a second.
    fn speed(&mut self, now: Instant) -> Point<f32> {
        self.forget(now);
        let (Some((first, from)), Some((last, to))) = (self.trail.front(), self.trail.back()) else {
            return point(0., 0.);
        };
        let seconds = (*last - *first).as_secs_f32();
        // A move or two at the same moment says nothing about speed.
        if seconds < 0.004 {
            return point(0., 0.);
        }
        (*to - *from).map(|side| f32::from(side) / seconds)
    }

    fn forget(&mut self, now: Instant) {
        self.trail.retain(|(at, _)| now.saturating_duration_since(*at) <= RECENT);
    }
}

impl Stage {
    pub fn grab(&mut self, mouse: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(motion) = &self.me.motion {
            let at = motion.bounds().origin;
            self.grab = Some(Grab { offset: mouse - at, trail: [(Instant::now(), at)].into(), dragged: false });
            cx.notify();
        }
    }

    fn drag(&mut self, mouse: Point<Pixels>, cx: &mut Context<Self>) {
        let (Some(grab), Some(motion)) = (&mut self.grab, &mut self.me.motion) else {
            return;
        };
        let room = self.room.0 - motion.bounds().size;
        let to = (mouse - grab.offset).max(&point(px(0.), px(0.))).min(&point(room.width, room.height));
        let now = Instant::now();
        grab.dragged = true;
        grab.forget(now);
        grab.trail.push_back((now, to));
        motion.hold(to);
        cx.notify();
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        let (Some(mut grab), Some(motion)) = (self.grab.take(), &mut self.me.motion) else {
            return;
        };
        if !grab.dragged {
            return cx.notify();
        }
        let speed = grab.speed(Instant::now());
        motion.throw(speed);
        let center = motion.bounds().center() + speed.map(|side| px(side * CARRY));
        self.corner = layout::Corner::nearest(center, self.room.0);
        cx.notify();
    }

    /// Follows the mouse everywhere, as it can leave the picture and even the window.
    pub fn follow_mouse(&self, cx: &mut Context<Self>) -> Canvas<()> {
        let stage = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let this = stage.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        this.update(cx, |this, cx| match event.pressed_button {
                            _ if this.grab.is_none() => {}
                            Some(MouseButton::Left) => this.drag(event.position, cx),
                            // Let go where we couldn't see it.
                            _ => this.release(cx),
                        })
                        .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        stage.update(cx, |this, cx| this.release(cx)).ok();
                    }
                });
            },
        )
        .absolute()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_counts_only_the_last_moment() {
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let at = |x: f32| point(px(x), px(0.));
        let trail = [(ms(0), at(500.)), (ms(100), at(0.)), (ms(150), at(50.))];
        let mut grab = Grab { offset: at(0.), trail: trail.into(), dragged: true };
        assert_eq!(grab.speed(ms(150)).x.round(), 1000.);
        // Held still before letting go.
        assert_eq!(grab.speed(ms(400)).x, 0.);
    }
}
