//! The first screen: a new call, or back to an earlier one. The camera is off until one is picked.
use gpui::{AnyElement, Context, IntoElement, Window, div, prelude::*, px};

use crate::link::Link;
use crate::{Look, Stage, ended, host, icon, recent, settings};

impl Stage {
    pub fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // It starts out here.
        if !self.home {
            self.home = true;
            self.clear(cx);
            self.start(None, cx);
        }
        self.invite = Some(Link::mine(&host()));
        self.fresh = true;
        self.trouble = None;
        self.crowd = None;
        self.look();
        window.focus(&self.focus.clone(), cx);
        self.stir(cx);
    }

    /// In the header, whenever there is no call.
    pub fn ways_out(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.in_call() {
            return vec![];
        }
        let settings = self.button("settings", icon::SETTINGS, "settings", Look::Plain).on_click(cx.listener(|_, _, _, cx| {
            let stage = cx.entity();
            cx.defer(move |cx| settings::open(stage, cx));
        }));
        let home = self.live().then(|| {
            let home = self.button("home", icon::HOME, "home", Look::Plain);
            let home = home.on_click(cx.listener(|this, _, window, cx| this.go_home(window, cx)));
            div().absolute().left(px(76.)).child(home).into_any_element()
        });
        home.into_iter().chain([div().absolute().right(px(6.)).child(settings).into_any_element()]).collect()
    }

    pub fn home(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let there = self.crowd.map_or(0, |crowd| crowd.here);
        let call = self.big_button("new call", Some(icon::CAMERA), if there > 0 { "join your call" } else { "new call" }, true);
        let start = div()
            .flex_none()
            .flex()
            .flex_col()
            .items_start()
            .child(ended::picture(None, theme))
            .child(call.mt(px(26.)).text_size(px(theme.text + 2.)).on_click(cx.listener(|this, _, window, cx| {
                this.wait_at(Link::mine(&host()), true, window, cx)
            })))
            .child(div().mt(px(10.)).ml(px(-10.)).child(self.paste_button(cx)))
            .children(self.trouble.map(|trouble| div().mt(px(4.)).text_color(theme.leave).child(trouble)));
        let ours = div()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_color(theme.quiet)
                    .child("your link, the same every time")
                    .when(there > 0, |row| row.child(div().text_color(theme.accent).child(recent::there_now(there)))),
            )
            .child(self.link_box(cx).mt(px(6.)));
        let calls = div().w(px(300.)).flex_none().flex().flex_col().gap(px(24.)).child(ours).child(self.recents(cx));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .pb(px(theme.header / 2.))
            .on_mouse_down(gpui::MouseButton::Left, crate::stay)
            .child(div().flex().items_start().gap(px(64.)).child(start).child(calls))
    }
}
