//! A call cut like a film: whoever talks is large, and the others stand in front of them.
use std::time::{Duration, Instant};

use gpui::{Context, Div, IntoElement, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px};

use crate::motion::Motion;
use crate::notes::Notes;
use crate::{Look, Stage, TALKING, Tile, director, icon, layout, shape};

/// How long a place among the large ones is kept for whoever talks next.
const SPARE: Duration = Duration::from_secs(8);
/// Someone who talked this recently may be large soon, so their video is asked for in full.
pub const SOON: Duration = Duration::from_secs(5);

impl Stage {
    /// With one other person there is nothing to pick, and a shared screen has its own place.
    pub fn filming(&self) -> bool {
        self.film && self.shares.is_empty() && self.tiles.len() > 1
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
        self.watch();
        cx.notify();
    }

    /// Follows who talks and what was said.
    pub fn roll(&mut self, cx: &mut Context<Self>) {
        self.directing = self.in_call().then(|| {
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
        if self.words.tick(now, &self.tiles) | self.tend(now, us) {
            cx.notify();
        }
        if (changed || self.spare && self.director.unchanged() >= SPARE) && self.filming() {
            self.watch();
            cx.notify();
        }
    }

    /// Sends everyone to their place: those of `shot` are large, and the rest are beside them, and
    /// we in our corner. Whoever comes into the picture changes places with someone who leaves it,
    /// so nobody else moves because of who talks.
    pub fn place(&mut self, shot: &[String], shown: usize) {
        let filmed = |tile: &Tile| shot.contains(&tile.id);
        let wide = self.room.0.width > self.room.0.height;
        // An upright picture alone on a wide stage would leave most of it empty.
        let lead = self.tiles[..shown].iter().find(|tile| shot.first() == Some(&tile.id)).or(self.tiles.first());
        let lead = lead.and_then(|tile| tile.frame.as_ref()).map_or(layout::ASPECT, |frame| shape(frame));
        let alone = shot.len() <= 1 && shown > 1 && wide && lead < 1.;
        let large = (shot.len() + alone as usize).clamp(1, shown.max(1));
        // One of two who stops talking keeps their place for a while: the next one takes it, and
        // nobody else moves, where everyone would have moved twice.
        self.spare = large == 1 && self.front == 2 && shown > 2 && self.director.unchanged() < SPARE;
        let large = large + self.spare as usize;
        self.front = large;
        // One alone beside the others would be a strip as high as the window.
        let (large, beside) = match shown.saturating_sub(large) {
            1 if large < 3 => (large + 1, 0),
            1 => (1, 3),
            beside => (large, beside),
        };
        let (large, beside) = layout::cast(large, beside, self.room.0, self.room.1, layout::BESIDE, lead);
        let mine = layout::mine(&large);
        let mut swapped = Vec::new();
        for at in large.len()..shown {
            let free = (0..large.len()).rev().find(|i| !filmed(&self.tiles[*i]));
            if let Some(free) = free.filter(|_| filmed(&self.tiles[at])) {
                self.tiles.swap(at, free);
                swapped.extend([at, free]);
            }
        }
        let wide = std::mem::replace(&mut self.wide, large.len());
        for (i, slot) in large.into_iter().chain(beside).enumerate() {
            let tile = &mut self.tiles[i];
            tile.small = !shot.contains(&tile.id);
            match &mut tile.motion {
                Some(motion) if !swapped.contains(&i) => motion.go(slot),
                // Two who change places would cross everyone between them, and video can't be
                // seen through, so they are just there.
                Some(motion) if tile.frame.is_some() => *motion = Motion::at(slot),
                motion => *motion = Some(Motion::enter(slot)),
            }
        }
        self.me.small = true;
        if !self.unshown {
            // We know when we talk, and the button on it shouldn't jump.
            self.me.motion.get_or_insert_with(|| Motion::enter(mine)).go(mine);
        } else {
            self.me.motion = None;
        }
        if wide != self.wide || !swapped.is_empty() {
            self.watch();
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

    /// Shows the grid, in later calls too, until it is pressed again.
    pub fn everyone_button(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let look = if self.film { Look::Plain } else { Look::Open };
        (self.shares.is_empty() && self.tiles.len() > 1).then(|| {
            self.short("everyone", icon::EVERYONE, "everyone", look, window).on_click(cx.listener(|this, _, _, cx| {
                this.set_film(!this.film, cx);
                this.keep();
            }))
        })
    }
}
