//! Moves a tile to its place in the grid, and fades it in and out.
use std::time::{Duration, Instant};

use gpui::{Bounds, Pixels, Point, SpringConfig, SpringState, point, px, size};

/// Critically damped, so nothing bounces; within 5% of its place after about 240 ms.
const SPRING: SpringConfig = SpringConfig::new(400., 40., 1.);
/// Softer, for a picture thrown across the stage or out of the call; within 5% after about 340 ms.
const LONG: SpringConfig = SpringConfig::new(196., 28., 1.);
/// Tiles come and go at this share of their size.
const SMALL: f32 = 0.95;

#[derive(Clone, Copy)]
pub struct Motion {
    /// x, y, width, height, and how visible it is from 0 to 1.
    now: [SpringState; 5],
    to: [f32; 5],
    spring: SpringConfig,
}

impl Motion {
    /// Appears at `slot`.
    pub fn enter(slot: Bounds<Pixels>) -> Self {
        Self {
            now: values(small(slot), 0.).map(at_rest),
            to: values(slot, 1.),
            spring: SPRING,
        }
    }

    /// Already in view at `slot`.
    pub fn at(slot: Bounds<Pixels>) -> Self {
        let to = values(slot, 1.);
        Self { now: to.map(at_rest), to, spring: SPRING }
    }

    pub fn leave(&mut self) {
        let [x, y, w, h, _] = self.to.map(px);
        self.to = values(small(Bounds::new(point(x, y), size(w, h))), 0.);
    }

    /// Heads for `slot` and is gone when it gets there.
    pub fn leave_to(&mut self, slot: Bounds<Pixels>) {
        self.to = values(slot, 0.);
        self.spring = LONG;
    }

    /// Stays put at `origin` while it is held.
    pub fn hold(&mut self, origin: Point<Pixels>) {
        self.to[0] = origin.x.into();
        self.to[1] = origin.y.into();
        self.now[0] = at_rest(self.to[0]);
        self.now[1] = at_rest(self.to[1]);
    }

    /// Lets go of it at `speed`, in pixels a second.
    pub fn throw(&mut self, speed: Point<f32>) {
        self.now[0].velocity = speed.x;
        self.now[1].velocity = speed.y;
        self.spring = LONG;
    }

    /// Heads for `slot`, keeping its speed.
    pub fn go(&mut self, slot: Bounds<Pixels>) {
        self.to = values(slot, 1.);
    }

    /// Jumps to where it is heading; a fade goes on.
    pub fn jump(&mut self) {
        for i in 0..4 {
            self.now[i] = at_rest(self.to[i]);
        }
    }

    /// Moves on by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        for i in 0..5 {
            // Under half a pixel, or half a percent of the fade, can't be seen.
            let close = if i < 4 { 0.5 } else { 0.005 };
            let next = self.spring.step(self.now[i], self.to[i], dt);
            self.now[i] = match self.spring.is_settled(next, self.to[i], close) {
                true => at_rest(self.to[i]),
                false => next,
            };
        }
        if self.settled() {
            self.spring = SPRING;
        }
    }

    pub fn settled(&self) -> bool {
        self.now == self.to.map(at_rest)
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        let [x, y, w, h, _] = self.now.map(|s| px(s.position));
        Bounds::new(point(x, y), size(w, h))
    }

    /// Where it is heading.
    pub fn goal(&self) -> Bounds<Pixels> {
        let [x, y, w, h, _] = self.to.map(px);
        Bounds::new(point(x, y), size(w, h))
    }

    pub fn opacity(&self) -> f32 {
        self.now[4].position
    }
}

fn at_rest(position: f32) -> SpringState {
    SpringState {
        position,
        velocity: 0.,
    }
}

fn values(slot: Bounds<Pixels>, opacity: f32) -> [f32; 5] {
    let (at, size) = (slot.origin, slot.size);
    [at.x.into(), at.y.into(), size.width.into(), size.height.into(), opacity]
}

fn small(slot: Bounds<Pixels>) -> Bounds<Pixels> {
    let margin = (1. - SMALL) / 2.;
    Bounds::new(
        slot.origin + point(slot.size.width * margin, slot.size.height * margin),
        slot.size.map(|side| side * SMALL),
    )
}

/// An opacity on its way from one value to another.
#[derive(Clone, Copy)]
pub struct Fade {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}

impl Fade {
    pub fn still(at: f32) -> Self {
        Self { from: at, to: at, start: Instant::now(), duration: Duration::ZERO }
    }

    pub fn go(&mut self, to: f32, duration: Duration, now: Instant) {
        if to != self.to {
            *self = Self { from: self.at(now), to, start: now, duration };
        }
    }

    pub fn at(&self, now: Instant) -> f32 {
        if self.settled(now) {
            return self.to;
        }
        let left: f32 = 1. - (now - self.start).as_secs_f32() / self.duration.as_secs_f32();
        self.to + (self.from - self.to) * left.powi(3)
    }

    pub fn settled(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(x: f32, w: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(0.)), size(px(w), px(100.)))
    }

    fn run(motion: &mut Motion, frames: usize) {
        (0..frames).for_each(|_| motion.step(1. / 60.));
    }

    #[test]
    fn slides_without_overshoot_and_settles() {
        let mut motion = Motion::enter(slot(0., 200.));
        run(&mut motion, 60);
        assert!(motion.settled());
        assert_eq!((motion.bounds(), motion.opacity()), (slot(0., 200.), 1.));
        motion.go(slot(300., 100.));
        let mut last = motion.bounds();
        for _ in 0..30 {
            motion.step(1. / 60.);
            let now = motion.bounds();
            assert!(now.origin.x >= last.origin.x && now.origin.x <= px(300.));
            assert!(now.size.width <= last.size.width && now.size.width >= px(100.));
            last = now;
        }
        assert!(motion.settled());
    }

    #[test]
    fn a_new_place_mid_move_keeps_its_speed() {
        let mut motion = Motion::enter(slot(0., 100.));
        run(&mut motion, 60);
        motion.go(slot(300., 100.));
        run(&mut motion, 5);
        let (at, speed) = (motion.bounds(), motion.now[0].velocity);
        motion.go(slot(600., 100.));
        assert_eq!(motion.bounds(), at);
        assert_eq!(motion.now[0].velocity, speed);
        assert!(speed > 0.);
    }

    #[test]
    fn a_jump_moves_at_once_but_still_fades() {
        let mut motion = Motion::enter(slot(0., 100.));
        motion.jump();
        assert_eq!((motion.bounds(), motion.opacity()), (slot(0., 100.), 0.));
        assert!(!motion.settled());
    }

    #[test]
    fn a_throw_carries_on_and_lands() {
        let mut motion = Motion::at(slot(700., 160.));
        motion.hold(point(px(600.), px(0.)));
        motion.throw(point(-2000., 0.));
        motion.go(slot(12., 160.));
        motion.step(1. / 60.);
        assert!(motion.bounds().origin.x < px(575.));
        run(&mut motion, 60);
        assert!(motion.settled());
        assert_eq!(motion.bounds(), slot(12., 160.));
    }

    #[test]
    fn leaving_ends_invisible() {
        let mut motion = Motion::enter(slot(0., 100.));
        run(&mut motion, 60);
        motion.leave();
        run(&mut motion, 60);
        assert!(motion.settled());
        assert_eq!(motion.opacity(), 0.);
        assert_eq!(motion.bounds().size.width, px(95.));
    }

    #[test]
    fn a_fade_turned_back_starts_where_it_is() {
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let mut fade = Fade::still(1.);
        fade.go(0.35, Duration::from_millis(600), start);
        let halfway = fade.at(ms(100));
        assert!(0.35 < halfway && halfway < 1.);
        fade.go(1., Duration::from_millis(160), ms(100));
        assert_eq!(fade.at(ms(100)), halfway);
        assert!(!fade.settled(ms(200)));
        assert_eq!(fade.at(ms(260)), 1.);
    }
}
