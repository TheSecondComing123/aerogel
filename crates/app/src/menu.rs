// The menu bar. Its actions are global, so they work while the window is minimized or covered.
use gpui::{AnyWindowHandle, App, Entity, KeyBinding, Menu, MenuItem, Window, actions};

use crate::link::Link;
use crate::{Device, Stage, host};

actions!(
    aerogel,
    [
        CheckForUpdates, Hide, HideOthers, ShowAll, Quit, ToggleMic, ToggleCamera, NewCall, NewLink, CopyInvite, Fold, Chime, ShareScreen, LockCall, Leave, Minimize, Zoom,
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
    folds: bool,
    chimes: bool,
}

pub fn install(stage: &Entity<Stage>, window: AnyWindowHandle, cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-d", ToggleMic, None),
        KeyBinding::new("cmd-e", ToggleCamera, None),
        KeyBinding::new("cmd-n", NewCall, None),
        KeyBinding::new("shift-cmd-c", CopyInvite, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        KeyBinding::new("cmd-w", Close, None),
    ]);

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
                            stage.wait_at(Link::mine(&host()), true, window, cx);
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

    let folder = stage.downgrade();
    cx.on_action(move |_: &Fold, cx| {
        folder
            .update(cx, |stage, cx| {
                stage.folds = !stage.folds;
                stage.keep();
                cx.notify();
            })
            .ok();
    });

    let chimer = stage.downgrade();
    cx.on_action(move |_: &Chime, cx| {
        chimer
            .update(cx, |stage, cx| {
                stage.chimes = !stage.chimes;
                stage.keep();
                cx.notify();
            })
            .ok();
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
    on_window::<Close>(window, cx, |window| window.remove_window());

    let look = |stage: &Stage| Look {
        mic: stage.mic,
        camera: stage.camera,
        live: stage.live(),
        in_call: stage.in_call(),
        invite: stage.invite.is_some(),
        can_share: stage.can_share(),
        sharing: stage.sharing,
        hosting: stage.hosting(),
        shut: stage.shut,
        folds: stage.folds,
        chimes: stage.chimes,
    };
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

fn menus(look: Look) -> [Menu; 4] {
    let usable = |device| look.live && device != Device::Unavailable;
    let mic = if look.mic == Device::Off { "Unmute" } else { "Mute" };
    let camera = if look.camera == Device::Off { "Start Camera" } else { "Stop Camera" };
    [
        Menu::new("Aerogel").items([
            MenuItem::action(concat!("Version ", env!("CARGO_PKG_VERSION")), CheckForUpdates).disabled(true),
            MenuItem::action("Check for Updates…", CheckForUpdates),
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
            MenuItem::action(if look.shut { "Unlock Call" } else { "Lock Call" }, LockCall).disabled(!look.hosting),
            MenuItem::separator(),
            MenuItem::action("Leave", Leave).disabled(!look.in_call),
        ]),
        Menu::new("View").items([
            MenuItem::action("Fold Into Bubbles When I Switch Apps", Fold).checked(look.folds),
            MenuItem::action("Play a Sound When Someone Joins", Chime).checked(look.chimes),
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
