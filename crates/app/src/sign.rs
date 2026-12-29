//! What people show in front of their names: a hand up, or for a moment what they think.
use std::time::{Duration, Instant};

use call::{React, Sign};
use gpui::{Anchor, Animation, AnimationExt, Context, Div, FontWeight, IntoElement, Rgba, Window, anchored, deferred, div, ease_out_quint, prelude::*, px};

use crate::theme::Edge;
use crate::tools::tip;
use crate::{Look, Stage, Tile, director, icon};

/// How long a reaction shows, and how soon after it the same person can show the next.
const SHOWS: Duration = Duration::from_secs(4);
const EVERY: Duration = Duration::from_secs(1);
/// Whoever has talked for this long had their turn, and their hand goes down.
const TURN: Duration = Duration::from_secs(3);
/// How soon the same person is told again that our hand is up.
const AGAIN: Duration = Duration::from_secs(5);

const REACTS: [(React, &str, &str, &[u8]); 3] = [
    (React::Yes, "react yes", "yes", icon::YES),
    (React::Heart, "react heart", "love it", icon::HEART),
    (React::Laugh, "react laugh", "ha", icon::LAUGH),
];

pub fn now_ms() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn react(tile: &mut Tile, react: React, now: Instant) -> bool {
    let free = tile.react.is_none_or(|(_, at)| now.duration_since(at) >= EVERY);
    if free {
        tile.react = Some((react, now));
    }
    free
}

impl Stage {
    pub fn toggle_hand(&mut self) {
        match self.me.hand {
            Some(_) => self.lower(),
            None => {
                let now = now_ms();
                self.me.hand = Some(now);
                self.call.sign(Sign::Up(now), None);
            }
        }
    }

    fn lower(&mut self) {
        self.me.hand = None;
        self.talked = 0;
        self.call.sign(Sign::Down, None);
    }

    /// Finds out whose hand is up. After a break the others may have changed theirs.
    pub fn ask_hands(&mut self, again: bool, cx: &mut Context<Self>) {
        if !again {
            self.asked_hands = Some(cx.background_executor().now());
            self.call.sign(Sign::Ask, None);
            return;
        }
        if let Some(at) = self.me.hand {
            self.call.sign(Sign::Up(at), None);
        }
        // Nobody answers us twice within `AGAIN`, so their hands and lines stay until they would.
        let since = self.asked_hands.map_or(AGAIN, |at| cx.background_executor().now() - at);
        let wait = (AGAIN + Duration::from_millis(500)).saturating_sub(since);
        self.asking_hands = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            // Asked for the lines on a new screen meanwhile.
            while this.update(cx, |this, _| std::mem::take(&mut this.asked_lines)).unwrap_or(false) {
                cx.background_executor().timer(AGAIN + Duration::from_millis(500)).await;
            }
            this.update(cx, |this, cx| {
                this.tiles.iter_mut().for_each(|tile| tile.hand = None);
                this.ask_lines();
                this.asked_hands = Some(cx.background_executor().now());
                this.call.sign(Sign::Ask, None);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Whether we tell someone who asks that our hand is up.
    fn answers(&mut self, id: &str, now: Instant) -> bool {
        let soon = self.told.get(id).is_some_and(|at| now.duration_since(*at) < AGAIN);
        let answers = self.me.hand.is_some() && !soon;
        if answers {
            self.told.insert(id.into(), now);
        }
        answers
    }

    pub fn signed(&mut self, id: String, sign: Sign, now: Instant) {
        if sign == Sign::Ask {
            if self.answers(&id, now) {
                self.call.sign(Sign::Up(self.me.hand.unwrap()), Some(id));
            }
            return;
        }
        let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == id) else { return };
        match sign {
            Sign::Up(at) => {
                // A clock that is ahead pushes nobody back.
                tile.hand = Some(at.min(now_ms()));
                tile.spoke = Some(now);
                self.come_forward(&id);
                self.watch();
            }
            Sign::Down => tile.hand = None,
            Sign::React(what) => drop(react(tile, what, now)),
            Sign::Ask => {}
        }
    }

    /// Takes away reactions that were seen, and our hand once we had our turn. True if either.
    pub fn tend(&mut self, now: Instant, us: bool) -> bool {
        let mut changed = false;
        for tile in self.tiles.iter_mut().chain([&mut self.me]) {
            changed |= tile.react.take_if(|(_, at)| now.duration_since(*at) >= SHOWS).is_some();
        }
        if us && self.me.hand.is_some() {
            self.talked += 1;
            if director::TICK * self.talked >= TURN {
                self.lower();
                changed = true;
            }
        }
        changed
    }

    /// What goes in front of someone's name, and whose turn it is once more than one hand is up.
    pub fn sign_of(&self, tile: &Tile) -> Option<(&'static [u8], Option<usize>)> {
        if let Some((react, _)) = tile.react {
            return Some(match react {
                React::Yes => (icon::YES_SMALL, None),
                React::Heart => (icon::HEART_SMALL, None),
                React::Laugh => (icon::LAUGH_SMALL, None),
            });
        }
        // The same on every screen, also if two went up at once.
        let spot = |tile: &Tile| {
            let id = if tile.id.is_empty() { &self.drawing.us } else { &tile.id };
            tile.hand.map(|at| (at, id.clone()))
        };
        let ours = spot(tile)?;
        let hands: Vec<_> = self.tiles.iter().chain([&self.me]).filter_map(spot).collect();
        let turn = hands.iter().filter(|hand| **hand < ours).count() + 1;
        Some((icon::HAND_SMALL, (hands.len() > 1).then_some(turn)))
    }

    pub fn sign(&self, tile: &Tile, letters: f32, ink: Rgba) -> Option<impl IntoElement + use<>> {
        let (svg, turn) = self.sign_of(tile)?;
        let what = tile.react.map(|(react, _)| react as usize + 1).unwrap_or_default();
        let rise = Animation::new(Duration::from_millis(if self.still { 0 } else { 240 })).with_easing(ease_out_quint());
        let name = format!("sign {}", tile.id);
        let turn = turn.map(|turn| div().text_size(px(letters * 0.8)).font_weight(FontWeight(650.)).child(turn.to_string()));
        let sign = div()
            .debug_selector(|| name.clone())
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(3.))
            .child(icon(svg, (letters * 0.7).max(self.theme.name + 2.), ink))
            .children(turn);
        // It says where to look.
        Some(sign.with_animation((gpui::SharedString::from(name), what), rise, |sign, come| sign.opacity(come).top(px(6. * (1. - come)))))
    }

    /// Whose hands are up besides ours, for where there is only room for a line.
    pub fn hands(&self) -> Vec<&str> {
        self.tiles.iter().filter(|tile| tile.hand.is_some()).map(|tile| tile.name.as_str()).collect()
    }

    pub fn hand_button(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let look = if self.me.hand.is_some() { Look::Open } else { Look::Plain };
        let button = self.short("hand", icon::HAND, "hand", look, window).on_click(cx.listener(|this, _, _, cx| {
            this.toggle_hand();
            cx.notify();
        }));
        let arrow = self.arrow("react").when(!self.reacting, |arrow| arrow.tooltip(tip("react", &self.theme))).on_click(cx.listener(|this, _, _, cx| {
            this.reacting = true;
            cx.notify();
        }));
        let reacts = self.reacting.then(|| {
            let (spot, corner) = match self.theme.bar_at {
                Edge::Bottom => (div().top(px(-6.)), Anchor::BottomLeft),
                Edge::Top => (div().bottom(px(-6.)), Anchor::TopLeft),
            };
            let reacts = REACTS.map(|(what, id, words, svg)| {
                self.tool(id, words, false).child(icon(svg, self.theme.icon_large(), self.theme.ink)).on_click(cx.listener(move |this, _, _, cx| {
                    this.reacting = false;
                    if react(&mut this.me, what, Instant::now()) {
                        this.call.sign(Sign::React(what), None);
                    }
                    cx.notify();
                }))
            });
            let panel = self.panel().flex().gap(px(2.)).children(reacts);
            let list = anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(panel);
            spot.absolute().left_0().child(deferred(self.backdrop(window, cx))).child(deferred(list).priority(1))
        });
        div().relative().flex().items_center().child(button.pr(px(5.))).child(arrow).children(reacts)
    }
}
