//! The screen before a call: how we look, which devices, and under what name.
use std::time::{Duration, Instant};

use gpui::{Context, Div, FontWeight, IntoElement, PromptButton, Rgba, Window, div, prelude::*, px, size};

use crate::field::{self, field};
use crate::theme::{CORNER, HIGH_LARGE, SPACE_MEDIUM};
use crate::link::Link;
use crate::motion::{Fade, Motion};
use crate::picker::Kind;
use crate::space::Space;
use crate::{Device, Look, Stage, ended, host, icon, layout};

/// As many letters as the site takes.
pub const LONGEST_NAME: usize = 40;

impl Stage {
    /// Gets ready for `link`, whatever we were doing. `fresh` if it's a call of our own.
    pub fn wait_at(&mut self, link: Link, fresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.home || self.state != call::State::Waiting {
            let from_home = std::mem::take(&mut self.home);
            (self.space, self.naming, self.form) = (None, None, None);
            if self.muted {
                self.mic = Device::Off;
            }
            if self.unseen {
                self.camera = Device::Off;
            }
            self.clear(cx);
            self.start(None, cx);
            if from_home && !cx.reduce_motion() {
                // The picture there becomes ours.
                let window = window.viewport_size();
                self.me.motion = Some(Motion::at(ended::tile(size(window.width, window.height - px(self.theme.header)), self.spaces.len(), &self.theme)));
                self.around = Fade::still(0.);
                self.around.go(1., Duration::from_millis(240), Instant::now());
            }
        }
        #[cfg(feature = "shot")]
        eprintln!("invite {}", link.web());
        self.invite = Some(link);
        self.fresh = fresh;
        self.trouble = None;
        self.nameless = false;
        self.crowd = None;
        self.look();
        window.focus(&self.name.read(cx).focus.clone(), cx);
        self.stir(cx);
    }

    /// Makes our own link another one, for when the old one got around.
    pub fn renew(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_call() {
            return;
        }
        let answer = window.prompt(
            gpui::PromptLevel::Info,
            "Get a new link?",
            Some("The one you've shared won't lead to you anymore."),
            &[PromptButton::new("Get a New Link"), PromptButton::cancel("Cancel")],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                this.update_in(cx, |this, window, cx| {
                    if !this.in_call() {
                        let ours = this.at_ours();
                        let link = match Link::renew(&host()) {
                            Ok(link) => link,
                            Err(e) => {
                                eprintln!("personal link: {e}");
                                this.trouble = Some("couldn't save a new link. your old link was not replaced.");
                                cx.notify();
                                return;
                            }
                        };
                        if this.home && this.space.is_none() {
                            this.invite = Some(link);
                            cx.notify();
                        } else if ours {
                            this.wait_at(link, true, window, cx);
                        }
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    /// At the link that stays the same, and not a new call's.
    pub fn at_ours(&self) -> bool {
        self.invite.as_ref().is_some_and(|link| Link::current_mine(&host()).is_some_and(|mine| link.same(&mine)))
    }

    /// Sees who is in the call already. Ours too: anyone with the link can be there before us.
    pub fn look(&self) {
        if let Some(link) = self.invite.as_ref().filter(|_| self.home || self.at_door()) {
            self.call.look(link.site(), link.room.clone(), link.secret.clone());
            if !self.home {
                self.call.list_devices();
            }
            self.look_at_recents();
            self.look_at_spaces();
        }
    }

    /// Said before they try, too.
    fn locked_out(&self) -> Option<&'static str> {
        let ours = self.invite.as_ref().is_some_and(|link| link.secret.is_some());
        self.crowd.filter(|crowd| crowd.locked && !ours).map(|_| "this call is locked. ask whoever started it to unlock it.")
    }

    /// The host has to let us in.
    fn asks(&self) -> bool {
        self.crowd.is_some_and(|crowd| crowd.waits) && self.invite.as_ref().is_some_and(|link| link.secret.is_none())
    }

    fn behind(&self) -> Option<String> {
        // Nobody says how many are in there.
        if self.asks() || self.state == call::State::Knocking {
            return None;
        }
        self.crowd.filter(|crowd| (crowd.here > 0 || crowd.waiting > 0 || !self.fresh) && self.locked_out().is_none()).map(crowd_words)
    }

    /// Someone opened or pasted this. In a call, it asks before leaving that one.
    pub fn visit(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        let Some(link) = Link::read(text) else {
            if self.in_call() {
                let detail = Some("Copy the whole link and open it again.");
                let level = gpui::PromptLevel::Info;
                drop(window.prompt(level, "That isn't a whole call link", detail, &["OK"], cx));
            } else {
                self.trouble = Some(match text.contains("://") {
                    true => "that isn't a whole call link. copy it again.",
                    false => "copy the link first, then click this.",
                });
                cx.notify();
            }
            return;
        };
        // Our own, pasted back, must not cost us being its host.
        let ours = self.invite.iter().cloned().chain(self.spaces.iter().map(Space::link)).find(|ours| ours.same(&link));
        if self.live() && self.invite.as_ref().is_some_and(|invite| invite.same(&link)) {
            return;
        }
        let link = ours.unwrap_or(link);
        if !self.in_call() {
            let fresh = link.secret.is_some();
            return self.wait_at(link, fresh, window, cx);
        }
        let answer = window.prompt(
            gpui::PromptLevel::Info,
            "Leave this call?",
            Some("The link you opened is for another one."),
            &[PromptButton::new("Leave"), PromptButton::cancel("Stay")],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                // A recording is only whole once the call is over.
                let over = this.update(cx, |this, _| this.in_call().then(|| {
                    let (tell, over) = futures_channel::oneshot::channel();
                    this.over = Some(tell);
                    this.call.leave();
                    over
                }));
                if let Ok(Some(over)) = over && over.await.is_err() {
                    return;
                }
                this.update_in(cx, |this, window, cx| {
                    let fresh = link.secret.is_some();
                    this.wait_at(link, fresh, window, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.nameless = true;
            window.focus(&self.name.read(cx).focus.clone(), cx);
            return cx.notify();
        }
        let Some(link) = &self.invite else {
            return;
        };
        let last = self.seats.entry(link.room.clone()).or_default().clone();
        let entry = call::Entry {
            door: call::Door::Ask {
                site: link.site(),
                room: link.room.clone(),
                name: name.clone(),
                secret: link.secret.clone(),
                last,
            },
            key: Some(link.key.clone()),
        };
        remember(&name);
        self.chat.enter(&link.room, cx);
        link.remember();
        window.focus(&self.focus.clone(), cx);
        self.join.entry = Some(entry.clone());
        self.call.enter(entry);
        // Not when the call says so: a second press must not find us still waiting.
        if self.asks() {
            self.state = call::State::Knocking;
            return self.stir(cx);
        }
        self.state = call::State::Connecting;
        self.go_in(window, cx);
    }

    fn go_in(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.joined = Instant::now();
        self.follow_slow_join(cx);
        // Our picture grows from here to its place in the call.
        let theme = &self.theme;
        let window = window.viewport_size();
        self.room = (size(window.width, window.height - px(theme.header + theme.bar)), px(theme.gap));
        self.me.motion = Some(Motion::at(self.mirror()));
        self.stir(cx);
    }

    /// The host did. We may be in another app by now.
    pub fn let_in(&mut self, cx: &mut Context<Self>) {
        self.greet();
        let (stage, main) = (cx.entity(), self.window);
        // The window needs the stage, which is busy until this returns.
        cx.defer(move |cx| {
            if !crate::hidden() {
                cx.activate(true);
            }
            let Some(main) = main else { return };
            drop(main.update(cx, |_, window, cx| {
                if !crate::hidden() {
                    window.activate_window();
                }
                stage.update(cx, |stage, cx| stage.go_in(window, cx));
            }));
        });
    }

    /// Back to the same door.
    fn stop_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(link) = self.invite.clone() {
            self.wait_at(link, false, window, cx);
        }
    }

    pub fn paste_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.button("paste", icon::LINK, "paste a link to join", Look::Plain).on_click(cx.listener(|this, _, window, cx| this.paste(window, cx)))
    }

    /// Goes to the link they copied.
    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        self.visit(&copied.unwrap_or_default(), window, cx);
    }

    pub fn at_door(&self) -> bool {
        matches!(self.state, call::State::Waiting | call::State::Knocking) && !self.home
    }

    /// Whether they can hear us, or what to do about it.
    fn mic_check(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let check = div().child(div().font_weight(FontWeight(600.)).child("your microphone"));
        if self.mic == Device::Unavailable {
            return check.child(
                div()
                    .mt(theme.px(7.))
                    .pl(theme.px(12.))
                    .border_l(theme.px(3.))
                    .border_color(theme.leave)
                    .child(div().font_weight(FontWeight(650.)).child("your mac isn't letting aerogel hear you"))
                    .child(
                        div()
                            .mt(theme.px(3.))
                            .text_color(theme.quiet)
                            .child("turn aerogel on under microphone in system settings. this page notices by itself."),
                    )
                    .child(
                        div()
                            .mt(theme.px(10.))
                            .flex()
                            .child(self.big_button("allow mic", None, "open system settings", false).on_click(|_, _, cx| cx.open_url(&privacy("Microphone")))),
                    ),
            );
        }
        let bars = (0..call::VOICE_STEPS).map(|i| {
            let color = if i < self.me.voice { theme.accent } else { Rgba { a: 0.2, ..theme.ink } };
            div().w(theme.px(4.)).h(theme.px(14.)).rounded(theme.px(1.)).bg(color)
        });
        let said = match (self.mic, self.audible) {
            (Device::On, true) => div().child("we can hear you"),
            (Device::On, false) => div().text_color(theme.quiet).child("say something"),
            _ => div().text_color(theme.quiet).child("you're muted"),
        };
        let none = self.using.as_ref().is_some_and(|[mic, _]| mic.is_none());
        check.child(self.device(Kind::Mic, window, cx).mt(theme.px(5.))).children((!none).then(||
            div()
                .mt(theme.px(8.))
                .flex()
                .items_center()
                .gap(theme.px(10.))
                .when(self.mic == Device::On, |line| line.child(div().flex().gap(theme.px(3.)).children(bars)))
                .child(said),
        ))
    }

    pub fn door(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let viewport = window.viewport_size();
        let mirror = layout::mirror(size(viewport.width, viewport.height - px(theme.header)));
        let around = self.around.at(Instant::now());
        let first = self.fresh && self.crowd.is_none_or(|crowd| crowd.here == 0);
        let nameless = self.nameless && self.name.read(cx).text().trim().is_empty();
        let link = |id: &'static str, word: &'static str| {
            div()
                .id(id)
                .cursor_pointer()
                .text_color(theme.ink)
                .underline()
                .hover(|link| link.opacity(0.8))
                .child(word)
        };
        let knocking = self.state == call::State::Knocking;
        let go = div()
            .id("enter")
            .debug_selector(|| "enter".into())
            .mt(theme.px(10.))
            .h(theme.px(HIGH_LARGE))
            .text_size(px(theme.head()))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.px(CORNER))
            .bg(theme.ink)
            .text_color(theme.dark)
            .font_weight(FontWeight(650.))
            .cursor_pointer()
            .hover(|button| button.opacity(0.88)).active(|button| button.opacity(0.76))
            .child(match (first, self.mic == Device::Unavailable) {
                _ if self.asks() => "ask to join",
                (true, false) => "start",
                (false, false) => "join",
                (true, true) => "start without sound",
                (false, true) => "join without sound",
            })
            .on_click(cx.listener(|this, _, window, cx| this.enter(window, cx)));
        let below = div()
            .absolute()
            .left(mirror.left())
            .top(mirror.bottom() + theme.px(8.))
            .w(mirror.size.width)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(theme.px(6.))
                    // Lines the first icon up with the picture.
                    .ml(theme.px(-10.))
                    .child(self.mic_button(cx).child(div().w(self.mic_slack(window))))
                    .child(self.with_picker(Kind::Camera, self.camera_button(cx), window, cx))
                    .children(self.invite_button(window, cx).map(|invite| div().flex_1().flex().justify_end().child(invite))),
            )
            .when(self.camera == Device::Unavailable, |below| {
                below.child(div().mt(theme.px(4.)).flex().gap(theme.px(5.)).text_color(theme.quiet).child("no camera?").child(
                    link("allow", "allow it in System Settings").on_click(|_, _, cx| cx.open_url(&privacy("Camera"))),
                ))
            })
            .child(
                div()
                    .mt(theme.px(4.))
                    .ml(theme.px(-10.))
                    .flex()
                    .items_center()
                    .gap(theme.px(8.))
                    .when(knocking, |line| line.pl(theme.px(10.)))
                    .children((!knocking).then(|| self.paste_button(cx)))
                    // Whose server it is, since anyone can send a link.
                    .children(self.invite.as_ref().filter(|_| !self.fresh).map(|link| {
                        div().text_color(theme.quiet).child(format!("this one is on {}", link.host()))
                    })),
            )
            .children(self.trouble.or(self.locked_out()).map(|trouble| div().mt(theme.px(4.)).text_color(theme.leave).child(trouble)));
        let label = |words: &'static str| div().mt(theme.px(SPACE_MEDIUM)).font_weight(FontWeight(600.)).child(words);
        let beside = div()
            .absolute()
            .left(mirror.right() + layout::CHECK_GAP * theme.size)
            .top(mirror.top())
            .w(layout::CHECK * theme.size)
            .flex()
            .flex_col()
            .child(self.mic_check(window, cx))
            // Without a microphone there is enough to do already.
            .when(self.mic != Device::Unavailable, |beside| {
                beside
                    .child(label("your speakers"))
                    .child(self.device(Kind::Speaker, window, cx).mt(theme.px(5.)))
                    .child(
                        div().mt(theme.px(4.)).ml(theme.px(-10.)).flex().child(
                            self.button("ring", icon::PLAY, "play a short sound", Look::Plain).on_click(cx.listener(|this, _, _, _| this.ring())),
                        ),
                    )
            });
        let name = div()
            .child(label("your name"))
            .child(
                div()
                    .mt(theme.px(5.))
                    // The one thing to fill in here, so it is larger than the pickers.
                    .text_size(px(theme.head()))
                    .px(theme.px(9.))
                    .h(theme.px(HIGH_LARGE))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .rounded(theme.px(CORNER))
                    .border_1()
                    .border_color(if nameless { theme.leave } else { Rgba { a: 0.4, ..theme.ink } })
                    .child(field(&self.name, theme.accent, window, cx)),
            )
            .child(go);
        let beside = match knocking {
            false => beside.child(name),
            true => beside
                .child(div().mt(theme.px(18.)).child("the host can see your name. nobody can see or hear you yet."))
                .child(div().mt(theme.px(8.)).text_color(theme.quiet).child("it's fine to do something else. this window comes back when you're in."))
                .child(div().mt(theme.px(12.)).flex().child(
                    self.big_button("stop waiting", None, "stop waiting", false).on_click(cx.listener(|this, _, window, cx| this.stop_waiting(window, cx))),
                )),
        };
        div()
            .flex_1()
            .relative()
            .text_size(px(theme.text))
            .on_mouse_down(gpui::MouseButton::Left, crate::stay)
            .when(!knocking, |door| door.on_action(cx.listener(|this, _: &field::Submit, window, cx| this.enter(window, cx))))
            .child(
                div()
                    .absolute()
                    .opacity(around)
                    .left(mirror.left())
                    .top(mirror.top() - layout::TITLE * theme.size)
                    .w(mirror.size.width)
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(theme.title()))
                            .line_height(theme.px(40.))
                            .font_weight(FontWeight(theme.light))
                            .truncate()
                            .child(match (self.at_space(), first) {
                                _ if knocking => "waiting to be let in".into(),
                                (Some(i), _) => self.spaces[i].name.clone(),
                                (None, true) => "start a call".into(),
                                (None, false) => "join the call".into(),
                            }),
                    )
                    .child(div().text_color(theme.quiet).children(self.behind())),
            )
            .child(self.draw(&self.me, self.me.motion.map_or(mirror, |motion| motion.bounds()), true))
            .child(below.opacity(around))
            .child(beside.opacity(around))
    }
}

/// Who is in a call, for those not in it. The browser says the same, web/src/lib/door.ts.
fn crowd_words(crowd: call::Crowd) -> String {
    match crowd {
        call::Crowd { waiting: 1, .. } => "1 person is waiting".into(),
        call::Crowd { waiting: 2.., .. } => format!("{} people are waiting", crowd.waiting),
        call::Crowd { full: true, .. } => "this call is full".into(),
        call::Crowd { here: 0, .. } => "nobody's here yet".into(),
        call::Crowd { here: 1, .. } => "1 person is here".into(),
        call::Crowd { here, .. } => format!("{here} people are here"),
    }
}

/// Where macOS lets us have something.
fn privacy(what: &str) -> String {
    format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{what}")
}

fn name_file() -> std::path::PathBuf {
    crate::Theme::path().with_file_name("name")
}

/// The name last used.
pub fn remembered() -> String {
    std::fs::read_to_string(name_file()).unwrap_or_default().trim().into()
}

fn remember(name: &str) {
    let file = name_file();
    let saved = std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(&file, name));
    if let Err(e) = saved {
        eprintln!("name: {e}");
    }
}
