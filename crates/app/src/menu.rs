// The menu bar. Its actions are global, so they work while the window is minimized or covered.
use gpui::{Action, AnyWindowHandle, App, Entity, KeyBinding, Menu, MenuItem, Window, actions};

use crate::link::Link;
use crate::{Device, Stage, host, keys, settings};

actions!(
    aerogel,
    [
        CheckForUpdates, Hide, HideOthers, ShowAll, Quit, ToggleMic, ToggleCamera, NewCall, NewLink, CopyInvite, Settings, ShareScreen, RaiseHand, ToggleChat, Draw, LockCall, Leave, Minimize, Zoom,
        FullScreen, Close
    ]
);

/// What the Call menu says depends on.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    mic: Device,
    camera: Device,
    live: bool,
    in_call: bool,
    invite: bool,
    can_share: bool,
    sharing: bool,
    hosting: bool,
    shut: bool,
    hand: bool,
    chat: bool,
    drawing: bool,
    can_draw: bool,
}

/// Keys that nobody can change.
pub fn bind_fixed(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        KeyBinding::new("cmd-w", Close, None),
        KeyBinding::new("cmd-,", Settings, None),
    ]);
}

/// What a key in `keys::KEYS` does, unless it draws.
pub fn action(name: &str) -> Option<Box<dyn Action>> {
    Some(match name {
        "mute" => Box::new(ToggleMic),
        "camera" => Box::new(ToggleCamera),
        "share your screen" => Box::new(ShareScreen),
        "raise your hand" => Box::new(RaiseHand),
        "open chat" => Box::new(ToggleChat),
        "draw" => Box::new(Draw),
        "copy the link" => Box::new(CopyInvite),
        "new call" => Box::new(NewCall),
        _ => return None,
    })
}

pub fn install(stage: &Entity<Stage>, window: AnyWindowHandle, cx: &mut App) {
    keys::bind(&stage.read(cx).keys.clone(), cx);

    cx.on_action(|_: &CheckForUpdates, cx| cx.open_url(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases")));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx| cx.quit());

    fn on_stage<A: gpui::Action>(
        stage: &Entity<Stage>,
        cx: &mut App,
        act: fn(&mut Stage, &mut gpui::Context<Stage>),
    ) {
        let stage = stage.downgrade();
        cx.on_action(move |_: &A, cx| {
            stage
                .update(cx, |stage, cx| {
                    // The keys reach here even when the menu item is off.
                    if stage.live() {
                        // The bar shows what a key did.
                        stage.stir(cx);
                        act(stage, cx);
                        cx.notify();
                    }
                })
                .ok();
        });
    }
    on_stage::<ToggleMic>(stage, cx, |stage, _| stage.toggle_mic());
    on_stage::<ToggleCamera>(stage, cx, |stage, _| stage.toggle_camera());
    on_stage::<CopyInvite>(stage, cx, Stage::copy_invite);
    on_stage::<ShareScreen>(stage, cx, |stage, cx| {
        if stage.can_share() {
            stage.toggle_share(cx);
        }
    });
    on_stage::<RaiseHand>(stage, cx, |stage, _| {
        if stage.state == call::State::Connected {
            stage.toggle_hand();
        }
    });
    on_stage::<Draw>(stage, cx, |stage, cx| {
        if stage.can_draw() {
            stage.toggle_tools(cx);
        }
    });
    let chatter = stage.downgrade();
    cx.on_action(move |_: &ToggleChat, cx| {
        let stage = chatter.clone();
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| {
                    stage.update(cx, |stage, cx| {
                        if stage.in_call() {
                            stage.toggle_chat(window, cx);
                        }
                    })
                })
                .ok();
        });
    });
    on_stage::<LockCall>(stage, cx, |stage, _| stage.call.lock(!stage.shut));
    on_stage::<Leave>(stage, cx, |stage, _| {
        if stage.in_call() {
            stage.call.leave();
        }
    });

    let weak = stage.downgrade();
    cx.on_action(move |_: &NewCall, cx| {
        let stage = weak.clone();
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| {
                    stage.update(cx, |stage, cx| {
                        if !stage.in_call() {
                            stage.wait_at(Link::fresh(&host()), true, window, cx);
                        }
                    })
                })
                .ok();
        });
    });

    let renewer = stage.downgrade();
    cx.on_action(move |_: &NewLink, cx| {
        let stage = renewer.clone();
        cx.defer(move |cx| {
            window.update(cx, |_, window, cx| stage.update(cx, |stage, cx| stage.renew(window, cx))).ok();
        });
    });

    let setter = stage.downgrade();
    cx.on_action(move |_: &Settings, cx| {
        if let Some(stage) = setter.upgrade() {
            cx.defer(move |cx| settings::open(stage, cx));
        }
    });

    fn on_window<A: gpui::Action>(window: AnyWindowHandle, cx: &mut App, act: fn(&mut Window)) {
        cx.on_action(move |_: &A, cx| {
            // The window is busy delivering this action until it returns.
            cx.defer(move |cx| {
                window.update(cx, |_, window, _| act(window)).ok();
            })
        });
    }
    on_window::<Minimize>(window, cx, |window| window.minimize_window());
    on_window::<Zoom>(window, cx, |window| window.zoom_window());
    on_window::<FullScreen>(window, cx, |window| window.toggle_fullscreen());
    // Whichever is in front.
    let closer = stage.downgrade();
    cx.on_action(move |_: &Close, cx| {
        let front = cx.active_window().unwrap_or(window);
        let stage = closer.clone();
        cx.defer(move |cx| {
            front
                .update(cx, |_, its, cx| {
                    if front != window || stage.update(cx, |stage, cx| stage.may_close(its, cx)).unwrap_or(true) {
                        its.remove_window();
                    }
                })
                .ok();
        });
    });

    let mut shown = look(stage.read(cx));
    cx.set_menus(menus(shown));
    // Not from render, which stops while the window is covered.
    cx.observe(stage, move |stage, cx| {
        let now = look(stage.read(cx));
        if now != shown {
            shown = now;
            cx.set_menus(menus(now));
        }
    })
    .detach();
}

fn look(stage: &Stage) -> Look {
    Look {
        mic: stage.mic,
        camera: stage.camera,
        live: stage.live(),
        in_call: stage.in_call(),
        invite: stage.invite.is_some(),
        can_share: stage.can_share(),
        sharing: stage.sharing,
        hosting: stage.hosting(),
        shut: stage.shut,
        hand: stage.me.hand.is_some(),
        chat: stage.chat.open,
        drawing: stage.drawing.open,
        can_draw: stage.can_draw(),
    }
}

/// Once more, as a menu only learns of a new key when it is made.
pub fn show(stage: &Stage, cx: &App) {
    cx.set_menus(menus(look(stage)));
}

fn menus(look: Look) -> [Menu; 3] {
    let usable = |device| look.live && device != Device::Unavailable;
    let mic = if look.mic == Device::Off { "Unmute" } else { "Mute" };
    let camera = if look.camera == Device::Off { "Start Camera" } else { "Stop Camera" };
    [
        Menu::new("Aerogel").items([
            MenuItem::action(concat!("Version ", env!("CARGO_PKG_VERSION")), CheckForUpdates).disabled(true),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::action("Settings…", Settings),
            MenuItem::separator(),
            MenuItem::action("Hide Aerogel", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Aerogel", Quit),
        ]),
        Menu::new("Call").items([
            MenuItem::action("New Call", NewCall).disabled(look.in_call),
            MenuItem::action("Get a New Link…", NewLink).disabled(look.in_call),
            MenuItem::separator(),
            MenuItem::action(mic, ToggleMic).disabled(!usable(look.mic)),
            MenuItem::action(camera, ToggleCamera).disabled(!usable(look.camera)),
            MenuItem::separator(),
            MenuItem::action("Copy Link", CopyInvite).disabled(!(look.live && look.invite)),
            MenuItem::action(if look.sharing { "Stop Sharing" } else { "Share Screen…" }, ShareScreen).disabled(!look.can_share),
            MenuItem::action(if look.drawing { "Stop Drawing" } else { "Draw" }, Draw).disabled(!look.can_draw),
            MenuItem::action(if look.hand { "Lower Hand" } else { "Raise Hand" }, RaiseHand).disabled(!look.in_call),
            MenuItem::action(if look.chat { "Close Chat" } else { "Open Chat" }, ToggleChat).disabled(!look.in_call),
            MenuItem::action(if look.shut { "Unlock Call" } else { "Lock Call" }, LockCall).disabled(!look.hosting),
            MenuItem::separator(),
            MenuItem::action("Leave", Leave).disabled(!look.in_call),
        ]),
        // macOS adds the list of windows to a menu with this name.
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::action("Full Screen", FullScreen),
            MenuItem::separator(),
            MenuItem::action("Close", Close),
        ]),
    ]
}
