//! What people do in a call, in the order they do it: real clicks and keys, no window, no devices.
use std::sync::Once;

use gpui::{Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};

use super::*;

/// At the door, with no name and no link yet.
fn door(cx: &mut TestAppContext) -> (Entity<Stage>, &mut VisualTestContext) {
    static QUIET: Once = Once::new();
    QUIET.call_once(|| {
        let theme = std::env::temp_dir().join(format!("aerogel-test-{}/theme.toml", std::process::id()));
        // SAFETY: every test waits here before it reads any.
        unsafe {
            std::env::set_var("AEROGEL_NO_CAMERA", "1");
            std::env::set_var("AEROGEL_NO_AUDIO", "1");
            std::env::set_var("AEROGEL_THEME", theme);
        }
    });
    cx.update(field::bind_keys);
    let join = call::Join {
        entry: None,
        mic: true,
        camera: true,
        mic_device: None,
        speaker_device: None,
        camera_device: None,
    };
    let (stage, cx) = cx.add_window_view(|window, cx| {
        let mut stage = Stage::new(join, Instant::now(), Theme::default(), cx);
        // Only what a test says happens, and none of it on another thread.
        stage.listening.clear();
        stage.call.leave();
        gpui::block_on(stage.call.ended());
        stage.bars = motion::Fade::still(1.);
        stage.follow_keys(window, cx);
        window.focus(&stage.focus.clone(), cx);
        stage
    });
    cx.simulate_resize(size(px(960.), px(600.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (stage, cx)
}

/// In a call with one other person, muted if `muted`.
fn call(muted: bool, cx: &mut TestAppContext) -> (Entity<Stage>, &mut VisualTestContext) {
    let (stage, cx) = door(cx);
    stage.update(cx, |stage, cx| {
        stage.apply(call::Event::State(call::State::Connected), cx);
        stage.apply(call::Event::ParticipantJoined { id: "ana".into(), name: "Ana".into() }, cx);
        if muted {
            stage.toggle_mic();
        }
        cx.notify();
    });
    cx.run_until_parked();
    (stage, cx)
}

/// Where something is now.
fn place(id: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.debug_bounds(id).unwrap().center()
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    let at = place(id, cx);
    cx.simulate_click(at, Modifiers::default());
}

fn press(cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("space").unwrap();
    for is_held in [false, true, true] {
        let keystroke = keystroke.clone();
        cx.simulate_event(KeyDownEvent { keystroke, is_held, prefer_character_input: false });
    }
}

fn release(cx: &mut VisualTestContext) {
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("space").unwrap() });
}

fn talking(stage: &Entity<Stage>, cx: &mut VisualTestContext) -> bool {
    stage.read_with(cx, |stage, _| stage.mic == Device::On)
}

fn typed(stage: &Entity<Stage>, cx: &mut VisualTestContext) -> String {
    stage.read_with(cx, |stage, cx| stage.chat.typed(cx))
}

#[track_caller]
fn holds(stage: &Entity<Stage>, cx: &mut VisualTestContext) {
    press(cx);
    assert!(talking(stage, cx), "held");
    release(cx);
    assert!(!talking(stage, cx), "let go");
}

#[gpui::test]
fn space_talks_while_held(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    for _ in 0..3 {
        holds(&stage, cx);
    }
}

#[gpui::test]
fn space_leaves_an_open_mic_alone(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    press(cx);
    assert!(talking(&stage, cx));
    release(cx);
    assert!(talking(&stage, cx));
}

#[gpui::test]
fn space_talks_after_clicking_mute(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    click("mic", cx);
    assert!(!talking(&stage, cx));
    holds(&stage, cx);
    click("mic", cx);
    assert!(talking(&stage, cx));
}

#[gpui::test]
fn space_talks_from_an_empty_chat(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    click("chat", cx);
    holds(&stage, cx);
    assert_eq!(typed(&stage, cx), "");
    cx.simulate_input("hi");
    press(cx);
    assert!(!talking(&stage, cx), "it is a letter in a message");
    release(cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(typed(&stage, cx), "");
    holds(&stage, cx);
    click("chat", cx);
    holds(&stage, cx);
}

#[gpui::test]
fn space_talks_in_the_next_call(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    click("chat", cx);
    let end = call::State::Ended(call::Reason::HungUp);
    stage.update(cx, |stage, cx| {
        stage.apply(call::Event::State(end), cx);
        cx.notify();
    });
    cx.run_until_parked();
    stage.update(cx, |stage, cx| {
        stage.apply(call::Event::State(call::State::Connected), cx);
        cx.notify();
    });
    cx.run_until_parked();
    holds(&stage, cx);
}

#[gpui::test]
fn cmd_or_leaving_the_window_lets_go(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    press(cx);
    cx.simulate_modifiers_change(Modifiers::command());
    assert!(!talking(&stage, cx));
    cx.simulate_modifiers_change(Modifiers::default());
    release(cx);
    press(cx);
    cx.deactivate_window();
    assert!(!talking(&stage, cx));
}

#[gpui::test]
fn the_chat_follows_its_edge(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    click("chat", cx);
    // Past the slide.
    stage.update(cx, |stage, cx| stage.chat.still(cx));
    cx.run_until_parked();
    let mut drag = |to: f32| {
        let from = place("edge", cx);
        let to = point(px(to), px(300.));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        // Let go of.
        cx.simulate_mouse_move(point(px(400.), px(300.)), None, Modifiers::default());
        stage.read_with(cx, |stage, _| (stage.chat.takes(px(960.)), stage.room.0.width))
    };
    assert_eq!(drag(603.), (px(360.), px(600.)));
    assert_eq!(drag(10.), (px(600.), px(360.)));
    assert_eq!(drag(950.), (px(200.), px(760.)));
    assert_eq!(kept::Kept::load().chat, Some(200.));
}

#[gpui::test]
fn clicking_a_button_leaves_the_message_alone(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    click("chat", cx);
    cx.simulate_input("hi");
    click("mic", cx);
    press(cx);
    assert!(!talking(&stage, cx), "it is a letter in a message");
    release(cx);
    cx.simulate_input("there");
    assert!(typed(&stage, cx).ends_with("there"));
}

#[gpui::test]
fn a_message_waits_for_the_connection(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let state = |state, cx: &mut VisualTestContext| {
        stage.update(cx, |stage, cx| stage.apply(call::Event::State(state), cx));
        cx.simulate_keystrokes("enter");
    };
    click("chat", cx);
    cx.simulate_input("hi");
    state(call::State::Reconnecting, cx);
    assert_eq!(typed(&stage, cx), "hi");
    state(call::State::Connected, cx);
    assert_eq!(typed(&stage, cx), "");
}

#[gpui::test]
fn enter_joins_after_clicking_a_switch(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    stage.update_in(cx, |stage, window, cx| stage.wait_at(Link::fresh("localhost:1"), true, window, cx));
    cx.simulate_input("Ana");
    click("camera", cx);
    cx.simulate_keystrokes("enter");
    assert!(stage.read_with(cx, |stage, _| stage.state == call::State::Connecting));
    let link = stage.read_with(cx, |stage, _| stage.invite.clone().unwrap());
    assert_eq!(Link::read(&link.web()), Some(link), "still ours after quitting");
}

#[gpui::test]
fn sharing_starts_with_a_pick(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let sharing = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.sharing);
    click("share", cx);
    assert!(!sharing(cx));
    stage.update(cx, |stage, cx| stage.apply(call::Event::Sharing(true), cx));
    assert!(sharing(cx));
    click("share", cx);
    assert!(!sharing(cx));
}

#[gpui::test]
fn drawing_on_a_shared_screen(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let mut frame = std::ptr::null_mut();
    // SAFETY: it makes a buffer, or leaves the pointer alone.
    let frame = unsafe {
        let format = objc2_core_video::kCVPixelFormatType_420YpCbCr8BiPlanarFullRange;
        objc2_core_video::CVPixelBufferCreate(None, 1600, 500, format, None, std::ptr::NonNull::from(&mut frame));
        CFRetained::from_raw(std::ptr::NonNull::new(frame).unwrap())
    };
    stage.update(cx, |stage, cx| {
        let track = Some("screen".into());
        stage.shares.push(Tile { id: "ana".into(), track, screen: true, frame: Some(frame), ..Default::default() });
        cx.notify();
    });
    place("chat", cx);
    // It takes a moment to get to its place.
    stage.update(cx, |stage, _| stage.shares[0].motion.as_mut().unwrap().step(9.));
    place("picture", cx);
    let picture = cx.debug_bounds("picture").unwrap();
    assert!((picture.size.width / picture.size.height - 3.2).abs() < 0.01, "{picture:?}");
    let pen = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.drawing.pen);
    let near = |pen: Option<(f32, f32)>, x: f32, y: f32| {
        assert!(pen.is_some_and(|(px, py)| (px - x).abs() < 0.01 && (py - y).abs() < 0.01), "{pen:?}");
    };
    let at = |x: f32, y: f32| picture.origin + point(picture.size.width * x, picture.size.height * y);
    let (left, none) = (MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(0.2, 0.2), None, none);
    assert_eq!(pen(cx), None);
    cx.simulate_mouse_down(at(0.5, -0.2), left, none);
    assert_eq!(pen(cx), None, "beside the picture");
    cx.simulate_mouse_up(at(0.5, -0.2), left, none);
    cx.simulate_mouse_down(at(0.25, 0.5), left, none);
    near(pen(cx), 0.25, 0.5);
    cx.simulate_mouse_move(at(0.75, 1.5), left, none);
    near(pen(cx), 0.75, 1.);
    cx.simulate_mouse_up(at(0.75, 1.5), left, none);
    assert_eq!(pen(cx), None);
    cx.simulate_mouse_down(at(0.25, 0.5), left, none);
    let gone = call::Event::VideoRemoved { participant: "ana".into(), track: "screen".into() };
    stage.update(cx, |stage, cx| stage.apply(gone, cx));
    assert_eq!(pen(cx), None, "the screen is gone");
}

#[gpui::test]
fn strokes_fade(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    // Asks macOS which app is in front.
    stage.update(cx, |stage, _| stage.looking = None);
    let draw = |stroke, cx: &mut VisualTestContext| {
        let (by, on) = (Some("ana".into()), Some("ben".into()));
        let mark = call::Mark { stroke, by, on, color: 7, points: vec![(0.1, 0.1), (0.2, 0.3)] };
        stage.update(cx, |stage, cx| stage.apply(call::Event::Drawn(mark), cx));
    };
    let count = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.drawing.count());
    let wait = |ms, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    draw(1, cx);
    wait(2000, cx);
    draw(1, cx);
    draw(2, cx);
    assert_eq!(count(cx), (2, 6));
    wait(2000, cx);
    draw(2, cx);
    wait(1200, cx);
    assert_eq!(count(cx), (2, 8), "still fading");
    for _ in 0..20 {
        wait(20, cx);
    }
    assert_eq!(count(cx), (1, 4), "only the one still drawn on");
    stage.update(cx, |stage, cx| stage.apply(call::Event::State(call::State::Ended(call::Reason::HungUp)), cx));
    assert_eq!(count(cx), (0, 0));
}
