//! The link to this call, and who may come in with it.
use gpui::{Anchor, Context, Div, FontWeight, IntoElement, Rgba, SharedString, Stateful, Window, anchored, deferred, div, prelude::*, px};

use crate::theme::{CORNER, Edge};
use crate::tools::tip;
use crate::{Look, Stage, icon};

impl Stage {
    /// The button that opens it. None if we came in with only a token.
    pub fn invite_button(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.invite.as_ref()?;
        let theme = &self.theme;
        let (svg, word) = match self.shut {
            true => (icon::LOCK, "locked"),
            false => (icon::INVITE, "invite"),
        };
        let look = if self.inviting || self.shut { Look::Open } else { Look::Plain };
        let button = self.short("invite", svg, word, look, window).on_click(cx.listener(|this, _, _, cx| {
            this.inviting = true;
            cx.notify();
        }));
        let panel = self.inviting.then(|| {
            // Before a call the button is under our picture, wherever the bar is.
            let up = !self.in_call() || theme.bar_at == Edge::Bottom;
            let (spot, corner) = match up {
                true => (div().top(px(-6.)), Anchor::BottomLeft),
                false => (div().bottom(px(-6.)), Anchor::TopLeft),
            };
            let panel = anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(self.invitation(window, cx));
            spot.absolute()
                .left_0()
                .child(deferred(self.backdrop(window, cx)))
                .child(deferred(panel).priority(1))
        });
        Some(div().relative().child(button).children(panel))
    }

    /// Our link, copied with a click.
    pub fn link_box(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id("link")
            .debug_selector(|| "link".into())
            .flex()
            .items_center()
            .gap(theme.px(8.))
            .pl(theme.px(10.))
            .pr(theme.px(4.))
            .py(theme.px(4.))
            .rounded(theme.px(CORNER))
            .border_1()
            .border_color(Rgba { a: 0.4, ..theme.ink })
            .cursor_pointer()
            .hover(|link| link.bg(Rgba { a: 0.06, ..theme.ink })).active(|link| link.bg(Rgba { a: 0.16, ..theme.ink }))
            .tooltip(tip("copy link", theme))
            .child(div().flex_1().min_w_0().truncate().child(self.address()))
            .child(div().flex_none().p(theme.px(6.)).rounded(theme.px(CORNER)).bg(theme.ink).child(self.copy_icon(theme.dark)))
            .on_click(cx.listener(|this, _, _, cx| this.copy_invite(cx)))
    }

    fn invitation(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let line = Rgba { a: 0.14, ..theme.ink };
        let who = match (self.shut, self.holds) {
            (true, _) => "the call is locked, so nobody new can join.",
            (_, true) if self.leads() => "people with the link wait until you let them in.",
            (_, true) => "people with the link wait until the host lets them in.",
            _ => "anyone with the link can join, from a browser too.",
        };
        let link = self.link_box(cx).mt(theme.px(10.));
        let renews = !self.in_call() && self.at_ours();
        let rows = div()
            .mt(theme.px(12.))
            .pt(theme.px(6.))
            .border_t_1()
            .border_color(line)
            .child({
                let words = div().child("add to calendar").child(div().text_color(theme.quiet).child(if self.holds { "whoever sees the event can ask to join" } else { "whoever sees the event can join" }));
                self.row("calendar", icon::CALENDAR, words).on_click(cx.listener(|this, _, _, cx| this.add_to_calendar(cx)))
            })
            .when(self.hosting(), |rows| {
                let (svg, word) = match self.shut {
                    true => (icon::UNLOCK, "let new people in"),
                    false => (icon::LOCK, "lock the call"),
                };
                rows.child(self.row("lock", svg, word).on_click(cx.listener(|this, _, _, cx| {
                    this.failed = None;
                    this.call.lock(!this.shut);
                    cx.notify();
                })))
                .child(self.check("hold", self.holds, "people wait until you let them in", |this, on, _, _| {
                    this.failed = None;
                    this.call.hold(on);
                }, cx))
                .children(self.shares.first().map(|share| self.stop_row(share, cx)))
                .child(self.show_rows(cx))
            })
            .when(self.helps, |rows| rows.children(self.shares.first().filter(|share| !self.hosts(&share.id)).map(|share| self.stop_row(share, cx))))
            .when(renews, |rows| {
                rows.child(self.row("renew", icon::RENEW, "get a new link").on_click(cx.listener(|this, _, window, cx| {
                    this.inviting = false;
                    this.renew(window, cx);
                })))
            });
        let room = window.viewport_size().height - px(theme.header + theme.bar + 16.);
        self.panel()
            .id("invitation")
            .max_h(room)
            .overflow_y_scroll()
            .w(theme.px(300.))
            .px(theme.px(14.))
            .pt(theme.px(12.))
            .pb(theme.px(8.))
            .children((!self.queue.is_empty()).then(|| self.queue_box(cx).mb(px(12.)).pb(theme.px(12.)).border_b_1().border_color(line)))
            .child(div().text_size(px(theme.head())).font_weight(FontWeight(600.)).child("invite people"))
            .child(div().mt(theme.px(2.)).text_color(theme.quiet).child(who))
            .children(self.helps.then(|| div().mt(theme.px(6.)).child("you're a co-host. you can also stop someone's sharing.")))
            .child(link)
            .child(rows)
    }

    fn hosts(&self, id: &str) -> bool {
        self.tiles.iter().any(|tile| tile.id == id && tile.host)
    }

    /// Takes down what someone shows.
    pub fn stop_row(&self, share: &crate::Tile, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, words) = (share.id.clone(), format!("stop {}'s sharing", share.name));
        self.tinted("stop share", icon::SHARE, self.theme.leave, div().min_w_0().truncate().child(words)).on_click(cx.listener(move |this, _, _, cx| {
            this.failed = None;
            this.asked = None;
            this.call.stop_share(id.clone());
            cx.notify();
        }))
    }

    /// Who can show their screen, and once that is clicked, who else could.
    fn show_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let picked = self.tiles.iter().find(|tile| tile.id == self.show);
        let now = match picked {
            Some(tile) => format!("only you and {} can share", tile.name),
            None if self.show == "anyone" => "anyone can share".into(),
            None if self.tiles.iter().any(|tile| tile.helps) => "only you and co-hosts can share".into(),
            None => "only you can share".into(),
        };
        let words = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(6.))
            .child(div().min_w_0().truncate().child(now))
            .child(icon(if self.picking_show { icon::CARET } else { icon::DOWN }, theme.icon_small(), theme.ink));
        let head = self.row("show", icon::SHARE, words).on_click(cx.listener(|this, _, _, cx| {
            this.picking_show = !this.picking_show;
            cx.notify();
        }));
        let people = self.tiles.iter().map(|tile| (tile.id.clone(), format!("you and {}", tile.name)));
        let all = [("anyone".into(), "anyone".into()), ("hosts".into(), "only you".into())].into_iter().chain(people);
        let rows = all.enumerate().map(|(i, (who, words)): (usize, (String, String))| {
            let on = who == self.show || i == 1 && self.show != "anyone" && picked.is_none();
            let dot = div()
                .flex_none()
                .size(px(theme.icon()))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(if on { theme.accent } else { Rgba { a: 0.5, ..theme.ink } })
                .when(on, |dot| dot.bg(theme.accent).child(div().size(px(6.)).rounded_full().bg(theme.dark)));
            self.choice(("show", i))
                .debug_selector(move || format!("show {i}"))
                .ml(px(18.))
                .child(dot)
                .child(div().min_w_0().truncate().child(words))
                .on_click(cx.listener(move |this, _, _, _| {
                    this.failed = None;
                    this.call.let_share(who.clone());
                }))
        });
        div().child(head).children(self.picking_show.then(|| div().children(rows)))
    }

    /// Who waits to be let in, first come first.
    fn queue_box(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let people = self.queue.iter().enumerate().map(|(i, (id, name))| {
            let (yes, no) = (id.clone(), id.clone());
            div()
                .id(("guest", i))
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                .child(self.act("deny", "no", true).debug_selector(move || format!("deny {i}")).on_click(cx.listener(move |this, _, _, _| {
                    this.failed = None;
                    this.call.deny(no.clone());
                })))
                .child(self.main_act("admit", "let in").debug_selector(move || format!("admit {i}")).on_click(cx.listener(move |this, _, _, _| {
                    this.failed = None;
                    this.call.admit(yes.clone());
                })))
        });
        let title = match self.queue.len() {
            1 => "someone is waiting".into(),
            n => format!("{n} people are waiting"),
        };
        div()
            .child(div().text_size(px(theme.head())).font_weight(FontWeight(600.)).child(title))
            .child(div().id("queue").mt(px(6.)).max_h(px(160.)).overflow_y_scroll().flex().flex_col().gap(px(2.)).children(people))
            .when(self.queue.len() > 1, |all| {
                all.child(div().mt(px(8.)).flex().child(self.act("admit all", "let everyone in", true).debug_selector(|| "admit all".into()).on_click(cx.listener(|this, _, _, _| {
                    this.failed = None;
                    this.call.admit("all".into());
                }))))
            })
    }

    /// In a few words, for wherever there is little room.
    pub fn queue_words(&self) -> Option<String> {
        match &self.queue[..] {
            [] => None,
            [(_, name)] => Some(format!("{name} is waiting")),
            more => Some(format!("{} people are waiting", more.len())),
        }
    }

    /// Without its key: anyone who sees our screen could come in with that.
    fn address(&self) -> SharedString {
        self.invite.as_ref().map_or_else(String::new, |link| format!("{}/r/{}…", link.host(), &link.room[..8.min(link.room.len())])).into()
    }

    fn row(&self, id: &'static str, svg: &[u8], words: impl IntoElement) -> Stateful<Div> {
        self.tinted(id, svg, self.theme.ink, words)
    }

    fn tinted(&self, id: &'static str, svg: &[u8], color: Rgba, words: impl IntoElement) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .mx(theme.px(-8.))
            .px(theme.px(8.))
            .py(theme.px(6.))
            .flex()
            .items_center()
            .gap(theme.px(8.))
            .rounded(theme.px(CORNER))
            .cursor_pointer()
            .hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink })).active(|row| row.bg(Rgba { a: 0.16, ..theme.ink }))
            .text_color(color)
            .child(icon(svg, theme.icon_large(), color))
            .child(words)
    }
}
