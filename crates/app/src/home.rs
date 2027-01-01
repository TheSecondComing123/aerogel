//! The first screen: a new call, or back to an earlier one. The camera is off until one is picked.
use std::time::Instant;

use gpui::{AnyElement, Bounds, Context, FontWeight, IntoElement, Pixels, Point, Size, Window, div, prelude::*, px};

use crate::link::Link;
use crate::motion::Motion;
use crate::theme::{CORNER_LARGE, SPACE_LARGE, SPACE_MEDIUM, SPACE_SMALL};
use crate::{Look, Stage, ended, host, icon, recent, settings};

impl Stage {
    pub fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // It starts out here.
        if !self.home {
            self.home = true;
            self.clear(cx);
            self.start(None, cx);
        }
        self.use_personal_link(Link::mine(&host()));
        self.fresh = true;
        (self.space, self.naming, self.form) = (None, None, None);
        self.crowd = None;
        self.look();
        window.focus(&self.focus.clone(), cx);
        self.stir(cx);
    }

    pub(super) fn use_personal_link(&mut self, mine: std::io::Result<Link>) {
        if let Err(e) = &mine { eprintln!("personal link: {e}"); }
        self.trouble = mine.is_err().then_some("couldn't read or save your link; your saved link was not replaced.");
        self.invite = mine.ok();
    }

    /// In the header: the settings, and the way home whenever there is no call.
    pub fn ways_out(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = self.button("settings", icon::SETTINGS, "settings", Look::Plain).on_click(cx.listener(|_, _, _, cx| {
            let stage = cx.entity();
            cx.defer(move |cx| settings::open(stage, cx));
        }));
        let home = (self.live() && !self.in_call() || self.space.is_some()).then(|| {
            let home = self.button("home", icon::HOME, "home", Look::Plain);
            let home = home.on_click(cx.listener(|this, _, window, cx| this.go_home(window, cx)));
            div().absolute().left(px(76.)).child(home).into_any_element()
        });
        home.into_iter().chain([div().absolute().right(px(6.)).child(settings).into_any_element()]).collect()
    }

    /// The blocks' eyes go after the mouse. Returns whether they are still on their way.
    pub fn follow(&mut self, mouse: Point<Pixels>, reduce_motion: bool) -> bool {
        if reduce_motion {
            self.gaze = None;
            return false;
        }
        let mouse = Bounds::new(mouse, Size::default());
        let gaze = self.gaze.get_or_insert_with(|| Motion::at(mouse));
        gaze.go(mouse);
        // Time spent at rest doesn't count.
        gaze.step(self.gazed.map_or(0., |at| at.elapsed().as_secs_f32()));
        let moving = !gaze.settled();
        self.gazed = moving.then(Instant::now);
        moving
    }

    pub fn home(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let there = self.crowd.map_or(0, |crowd| crowd.here);
        let start = self.big_button("new call", Some(icon::CAMERA), "new call", true).on_click(cx.listener(|this, _, window, cx| {
            this.wait_at(Link::fresh(&host()), true, window, cx)
        }));
        let paste = self.big_button("paste", Some(icon::LINK), "paste a link", false).on_click(cx.listener(|this, _, window, cx| this.paste(window, cx)));
        let open = self.big_button("yours", None, if there > 0 { "join" } else { "start" }, false).on_click(cx.listener(|this, _, window, cx| {
            if let Some(link) = this.invite.clone() {
                this.wait_at(link, true, window, cx);
            }
        }));
        let ours = div()
            .debug_selector(|| "personal link".into())
            .rounded(theme.px(CORNER_LARGE))
            .border_1()
            .border_color(gpui::Rgba { a: 0.18, ..theme.ink })
            .bg(gpui::Rgba { a: 0.04, ..theme.ink })
            .p(theme.px(10.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_color(theme.quiet)
                    .child(if there > 0 { "your link" } else { "your link, the same every time" })
                    .when(there > 0, |row| row.child(div().text_color(theme.accent).child(recent::there_now(there)))),
            )
            .child(div().mt(theme.px(6.)).flex().gap(theme.px(SPACE_SMALL)).child(self.link_box(cx).flex_1().min_w_0()).child(open));
        let words = div()
            .w(theme.px(ended::WORDS))
            .text_size(px(theme.text))
            .flex_none()
            .max_h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .debug_selector(|| "home title".into())
                    .text_size(px(theme.title()))
                    .line_height(px(theme.title() * 1.2))
                    .font_weight(FontWeight(theme.light))
                    .child("call someone"),
            )
            .child(div().mt(theme.px(4.)).text_color(theme.quiet).child("start fresh or join with a link"))
            .child(div().debug_selector(|| "home actions".into()).mt(theme.px(SPACE_MEDIUM)).flex().gap(theme.px(SPACE_SMALL)).text_size(px(theme.head())).child(start).child(paste))
            .children(self.trouble.map(|trouble| div().mt(theme.px(8.)).text_color(theme.leave).child(trouble)))
            .children(self.cut_note(cx))
            .children(self.invite.is_some().then(|| ours.mt(theme.px(SPACE_LARGE))))
            .child(
                div()
                    .id("lists")
                    .mt(theme.px(SPACE_MEDIUM))
                    // Room for the rows, which reach out to both sides.
                    .mx(theme.px(-8.))
                    .px(theme.px(8.))
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.space_list(window, cx))
                    // Without any there is nothing to say about them.
                    .children((!self.recent.is_empty()).then(|| div().mt(theme.px(16.)).child(self.recents(cx)))),
            );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.px(ended::GAP))
            .pb(px(theme.header))
            .on_mouse_down(gpui::MouseButton::Left, crate::stay)
            .child(words)
            .child(ended::picture(None, theme, ended::fit(window.viewport_size(), self.spaces.len()).picture).child(ended::eyes(self.gaze.map(|gaze| gaze.bounds().origin), theme)))
    }
}
