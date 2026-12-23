//! A call cut like a film: whoever talks is large, and the others stand in front of them.
use std::time::{Duration, Instant};

use gpui::{Context, Div, IntoElement, MouseButton, MouseDownEvent, SharedString, div, prelude::*, px};

use crate::motion::Motion;
use crate::notes::Notes;
use crate::{Look, Stage, TALKING, Tile, director, icon, layout};

/// Someone who talked this recently may be large soon, so their video is asked for in full.
pub const SOON: Duration = Duration::from_secs(5);

impl Stage {
    /// With one other person there is nothing to pick, and a shared screen has its own place.
    pub fn filming(&self) -> bool {
        self.film && !self.everyone && self.shares.is_empty() && self.tiles.len() > 1
    }

    /// Who is large, if not everyone is the same.
    pub fn shot(&self) -> Option<Vec<String>> {
        self.filming().then(|| match &self.held {
            Some(held) => vec![held.clone()],
            None => self.director.shot().to_vec(),
        })
    }

    pub fn set_film(&mut self, on: bool, cx: &mut Context<Self>) {
        self.film = on;
        self.roll(cx);
    }

    pub fn set_noting(&mut self, on: bool, cx: &mut Context<Self>) {
        self.noting = on;
        self.notes = None;
        self.roll(cx);
    }

    /// Follows who talks, while that decides what we see.
    pub fn roll(&mut self, cx: &mut Context<Self>) {
        self.directing = ((self.film || self.noting) && self.in_call()).then(|| {
            cx.spawn(async move |this, cx| {
                while this.update(cx, |this, cx| this.direct(Instant::now(), cx)).is_ok() {
                    cx.background_executor().timer(director::TICK).await;
                }
            })
        });
    }

    pub fn direct(&mut self, now: Instant, cx: &mut Context<Self>) {
        let talks = |tile: &Tile| !tile.mic_off && tile.voice >= TALKING;
        let us = self.mic == crate::Device::On && self.me.voice >= TALKING;
        let others = self.tiles.iter().map(|tile| (tile.id.as_str(), talks(tile)));
        let here: Vec<_> = [("", us)].into_iter().chain(others).collect();
        let sharing = !self.shares.is_empty();
        let changed = self.director.tick(now, &here, sharing);
        if self.noting {
            self.notes.get_or_insert_with(|| Notes::new(now)).tick(now, &here, sharing, self.director.shot());
        }
        if self.words.tick(now, &self.tiles) {
            cx.notify();
        }
        if changed && self.filming() {
            self.watch();
            cx.notify();
        }
    }

    /// Sends everyone to their place: `shot` to the large ones, the rest in front.
    pub fn place(&mut self, shot: &[String], shown: usize) {
        let large = layout::large(shot.len(), self.room.0, self.room.1);
        let first = |tile: &Tile| shot.iter().position(|id| *id == tile.id);
        // Nobody stays, so it is a cut, and nobody travels.
        let cut = !self.tiles[..shown].iter().any(|tile| first(tile).is_some() && !tile.small);
        let mut standing = 0;
        for tile in &mut self.tiles[..shown] {
            let (slot, small) = match first(tile) {
                Some(i) => (large[i], false),
                None => {
                    standing += 1;
                    let up = !tile.mic_off && tile.voice >= TALKING || self.director.raised(&tile.id);
                    (layout::small(Some(standing - 1), up, self.room.0), true)
                }
            };
            let changed = std::mem::replace(&mut tile.small, small) != small;
            match &mut tile.motion {
                Some(motion) if !(cut && changed) => motion.go(slot),
                // Video can't be seen through, so it is just there.
                Some(motion) if !small && tile.frame.is_some() => *motion = Motion::at(slot),
                motion => *motion = Some(Motion::enter(slot)),
            }
        }
        self.me.small = true;
        if !self.unshown {
            // We know when we talk, and the button on it shouldn't jump.
            let slot = layout::small(None, false, self.room.0);
            self.me.motion.get_or_insert_with(|| Motion::enter(slot)).go(slot);
        }
    }

    /// Clicking someone keeps them large, and clicking them again lets go.
    pub fn film_cell(&self, cell: Div, tile: &Tile, cx: &mut Context<Self>) -> Div {
        if tile.id.is_empty() {
            let away = self.close_button("hide me", "hide me").debug_selector(|| "hide me".into()).p(px(2.)).bg(self.theme.label);
            return cell.occlude().group("me").child(
                div().absolute().top(px(2.)).right(px(2.)).invisible().group_hover("me", |away| away.visible()).child(
                    away.on_click(cx.listener(|this, _, _, cx| {
                        this.unshown = true;
                        if let Some(mut motion) = this.me.motion.take() {
                            motion.leave();
                            this.leaving.push(Tile { motion: Some(motion), ..this.me.clone() });
                        }
                        cx.notify();
                    })),
                ),
            );
        }
        let id = tile.id.clone();
        let name = SharedString::from(format!("tile {id}"));
        cell.when(tile.small, |cell| cell.occlude()).debug_selector(|| name.to_string()).cursor_pointer().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.held = (this.held.as_ref() != Some(&id)).then(|| id.clone());
                this.watch();
                cx.notify();
            }),
        )
    }

    pub fn show_me(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("show me")
            .debug_selector(|| "show me".into())
            .cursor_pointer()
            .hover(|word| word.text_color(self.theme.ink))
            .child("show me")
            .on_click(cx.listener(|this, _, _, cx| {
                this.unshown = false;
                cx.notify();
            }))
    }

    /// Shows the grid until it is pressed again.
    pub fn everyone_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let look = if self.everyone { Look::Open } else { Look::Plain };
        (self.film && self.shares.is_empty() && self.tiles.len() > 1).then(|| {
            self.button("everyone", icon::EVERYONE, "everyone", look).on_click(cx.listener(|this, _, _, cx| {
                this.everyone = !this.everyone;
                this.watch();
                cx.notify();
            }))
        })
    }
}
