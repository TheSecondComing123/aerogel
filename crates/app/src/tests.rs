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
        idle: false,
        entry: None,
        mic: true,
        camera: true,
        mic_device: None,
        speaker_device: None,
        camera_device: None,
        original: false,
    };
    let (stage, cx) = cx.add_window_view(|window, cx| {
        let mut stage = Stage::new(join, Instant::now(), Theme::default(), cx);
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
        stage.apply(call::Event::ParticipantJoined { id: "ana".into(), name: "Ana".into(), host: false }, cx);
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
    place_of(id, cx).unwrap()
}

/// None if it isn't there.
fn place_of(id: &'static str, cx: &mut VisualTestContext) -> Option<Point<Pixels>> {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.debug_bounds(id).map(|bounds| bounds.center())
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
    assert_eq!(stage.read_with(cx, |stage, _| stage.kept().chat), Some(200.));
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
fn a_message_can_have_more_lines(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    click("chat", cx);
    cx.simulate_input("one");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("three");
    assert_eq!(typed(&stage, cx), "one\nthree");
    // From the end of the longer line to the end of the shorter, and back to where it was.
    cx.simulate_keystrokes("up");
    cx.simulate_input("!");
    assert_eq!(typed(&stage, cx), "one!\nthree");
    cx.simulate_keystrokes("cmd-left");
    cx.simulate_input("0");
    cx.simulate_keystrokes("down cmd-right");
    cx.simulate_input(".");
    assert_eq!(typed(&stage, cx), "0one!\nthree.");
    cx.simulate_keystrokes("shift-up shift-up cmd-shift-up backspace");
    assert!(typed(&stage, cx).len() < 5);
    // One too long for the column wraps, and goes up a row at a time.
    cx.simulate_keystrokes("cmd-a backspace");
    cx.simulate_input(&"word ".repeat(30));
    let long = typed(&stage, cx);
    cx.simulate_keystrokes("up");
    cx.simulate_input("X");
    let at = typed(&stage, cx).find('X').unwrap();
    assert!(at > 0 && at < long.len(), "{at}");
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_keystrokes("backspace");
    assert_eq!(typed(&stage, cx), "");
    // Pasted lines stay lines.
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("a\r\nb\tc".into()));
    cx.simulate_keystrokes("cmd-v");
    assert_eq!(typed(&stage, cx), "a\nbc");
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
fn a_file_is_still_there_after_our_line_started_over(cx: &mut TestAppContext) {
    use call::{Event, State};
    let (stage, cx) = call(false, cx);
    let offer = call::FileOffer { id: "f1".into(), name: "notes.txt".into(), size: 3, mime: "text/plain".into(), sha256: String::new() };
    happens(Event::FileOffered { by: "ana".into(), offer }, &stage, cx);
    // What a full reconnect looks like: everyone "leaves" after Reconnecting and is back before Connected.
    happens(Event::State(State::Reconnecting), &stage, cx);
    happens(Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    happens(Event::ParticipantJoined { id: "ana".into(), name: "Ana".into(), host: false }, &stage, cx);
    happens(Event::State(State::Connected), &stage, cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.chat.expired_files()), 0, "ana never left, and still offers it");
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
    let loud = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.share_loud);
    click("share", cx);
    assert!(!loud(cx) && place_of("choose", cx).is_some());
    click("share loud", cx);
    assert!(loud(cx));
    click("choose", cx);
    assert!(!sharing(cx) && place_of("choose", cx).is_none());
    happens(call::Event::Sharing(true), &stage, cx);
    happens(call::Event::ShareSound(true), &stage, cx);
    let heard = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.share_heard);
    click("sound", cx);
    assert!(!heard(cx));
    click("sound", cx);
    assert!(sharing(cx) && heard(cx));
    click("share", cx);
    happens(call::Event::Sharing(false), &stage, cx);
    assert!(!sharing(cx) && !heard(cx), "stopping stops both");
    click("share", cx);
    assert!(!loud(cx), "off again every time");
}

#[gpui::test]
fn picking_after_someone_else_began_to_share_shares_nothing(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    click("share", cx);
    click("choose", cx);
    // Ana is faster, while the system's picker is still open here.
    share(&stage, cx);
    happens(call::Event::Sharing(true), &stage, cx);
    assert!(!stage.read_with(cx, |stage, _| stage.sharing), "everyone sees ana's screen, and nobody ours");
}

#[gpui::test]
fn the_key_for_sharing_works_with_its_button_put_away(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let at = place("share", cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    click("take out", cx);
    assert!(place_of("share", cx).is_none());
    // What "Share Screen…" in the menu and its key do.
    stage.update(cx, |stage, cx| {
        assert!(stage.can_share());
        stage.toggle_share(cx);
    });
    cx.run_until_parked();
    assert!(place_of("choose", cx).is_some(), "nothing to pick from, and the app thinks a panel is open");
}

#[gpui::test]
fn the_header_has_room_for_who_waits(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    happens(call::Event::Sharing(true), &stage, cx);
    for width in [720., 960.] {
        cx.simulate_resize(size(px(width), px(480.)));
        for names in [&["Bartholomew Worthington"][..], &["Ben", "Maya"]] {
            happens(call::Event::Queue(names.iter().map(|name| (name.to_string(), name.to_string())).collect()), &stage, cx);
            place_of("who waits", cx).unwrap();
            let [who, pause, change, settings] = ["who waits", "pause", "change", "settings"].map(|id| cx.debug_bounds(id).unwrap());
            assert!(who.right() < pause.left() && change.right() < settings.left(), "{width}: {who:?} {pause:?} {settings:?}");
            assert!(((pause.left() + change.right()) / 2. - px(width / 2.)).abs() < px(if width < 860. { 8. } else { 80. }), "in the middle");
        }
    }
    stage.update(cx, |stage, _| {
        stage.sharing = false;
        assert!(stage.busy(), "or the bars fade with someone at the door");
    });
}

#[gpui::test]
fn the_bar_over_other_apps_works_by_itself(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, cx| stage.apply(call::Event::Sharing(true), cx));
    let (_, bar) = cx.add_window_view(|_, _| strip::Strip(stage.clone()));
    click("mic", bar);
    assert!(!talking(&stage, bar));
    assert_eq!(stage.read_with(bar, |stage, _| stage.pressed), None, "a click on the bar itself brings the app back");
    let paused = |bar: &mut VisualTestContext| stage.read_with(bar, |stage, _| stage.paused);
    click("pause", bar);
    assert!(paused(bar));
    click("change", bar);
    assert!(paused(bar), "nobody sees the next one before we go on");
    assert!(stage.read_with(bar, |stage, _| stage.sharing), "goes on until something is picked");
    click("close bar", bar);
    assert!(stage.read_with(bar, |stage, _| stage.sharing && stage.strip_closed));
    click("share", bar);
    assert!(!stage.read_with(bar, |stage, _| stage.sharing));
    stage.update(bar, |stage, cx| stage.apply(call::Event::Sharing(false), cx));
    assert!(!stage.read_with(bar, |stage, _| stage.strip_closed), "back the next time we share");
    assert!(!paused(bar), "or it would start with nothing to see");
}

/// Ana shares her screen, a wide one. Returns where it is.
fn share(stage: &Entity<Stage>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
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
    settled(stage, cx)
}

/// Where the picture of the screen is, once it is in its place.
fn settled(stage: &Entity<Stage>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    place("chat", cx);
    // It takes a moment to get to its place.
    stage.update(cx, |stage, _| stage.shares[0].motion.as_mut().unwrap().step(9.));
    place("picture", cx);
    cx.debug_bounds("picture").unwrap()
}

/// A line on Ana's screen, or on ours.
fn line(line: u64, by: Option<&str>, on: Option<&str>, tool: call::Tool, keep: bool) -> call::Mark {
    let look = call::Look { tool, color: 5, size: 3, keep };
    let (by, on) = (by.map(String::from), on.map(String::from));
    call::Mark { line, by, on, look, text: String::new(), page: None, first: true, points: vec![(0.1, 0.1)] }
}

fn count(stage: &Entity<Stage>, cx: &mut VisualTestContext) -> (usize, usize) {
    stage.read_with(cx, |stage, _| stage.drawing.count())
}

fn happens(event: call::Event, stage: &Entity<Stage>, cx: &mut VisualTestContext) {
    stage.update(cx, |stage, cx| stage.apply(event, cx));
}

#[gpui::test]
fn drawing_on_a_shared_screen(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let picture = share(&stage, cx);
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
    cx.simulate_mouse_up(at(0.25, 0.5), left, none);
    assert_eq!(count(&stage, cx).0, 0, "a click with the tools closed leaves no dot");
    let open = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.drawing.open);
    assert!(!open(cx));
    cx.simulate_mouse_down(at(0.25, 0.5), left, none);
    cx.simulate_mouse_move(at(0.3, 0.5), left, none);
    near(pen(cx), 0.3, 0.5);
    assert!(open(cx) && cx.debug_bounds("tools").is_none(), "a line opens them, and the screen holds still under it");
    cx.simulate_mouse_move(at(0.75, 1.5), left, none);
    near(pen(cx), 0.75, 1.);
    cx.simulate_mouse_up(at(0.75, 1.5), left, none);
    assert_eq!(pen(cx), None);
    cx.simulate_mouse_down(at(0.25, 0.5), left, none);
    happens(call::Event::VideoRemoved { participant: "ana".into(), track: "screen".into() }, &stage, cx);
    assert_eq!(pen(cx), None, "the screen is gone");
}

#[gpui::test]
fn a_line_lands_under_the_pointer_with_people_beside_the_screen(cx: &mut TestAppContext) {
    let (stage, cx, _) = film(cx);
    let picture = share(&stage, cx);
    for foot in ["foot ana", "foot ben", "foot priya"] {
        assert!(!cx.debug_bounds(foot).unwrap().intersects(&picture), "{foot} is beside the screen, not on it");
    }
    let at = |x: f32, y: f32| picture.origin + point(picture.size.width * x, picture.size.height * y);
    let (left, none) = (MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_down(at(0.25, 0.5), left, none);
    cx.simulate_mouse_move(at(0.3, 0.5), left, none);
    let pen = stage.read_with(cx, |stage, _| stage.drawing.pen).unwrap();
    assert!((pen.0 - 0.3).abs() < 0.01 && (pen.1 - 0.5).abs() < 0.01, "{pen:?}");
}

#[gpui::test]
fn the_tools_leave_the_keyboard_and_the_bar_alone(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    let ends = |cx: &mut VisualTestContext| ["mic", "leave"].map(|id| place(id, cx));
    let was = ends(cx);
    let camera = place("camera", cx);
    let (first, chat) = (place("share", cx), place("chat", cx));
    assert!(cx.debug_bounds("draw").is_none(), "nothing to draw on");
    share(&stage, cx);
    assert!(cx.debug_bounds("share").is_none(), "there is room for one");
    assert_eq!((place("draw", cx), place("chat", cx)), (first, chat));
    click("draw", cx);
    assert_eq!((ends(cx), place("draw", cx), place("camera", cx)), (was, first, camera), "nothing in the bar makes room for them");
    for id in ["pen", "laser", "highlighter", "arrow", "box", "text", "eraser", "color 6", "thicker", "undo", "clear"] {
        assert!(place(id, cx).y < camera.y, "{id} is in sight");
    }
    click("chat", cx);
    cx.simulate_input("hi");
    stage.update(cx, |stage, _| stage.shares[0].motion.as_mut().unwrap().step(9.));
    click("arrow", cx);
    click("color 3", cx);
    click("thicker", cx);
    click("thicker", cx);
    click("thinner", cx);
    stage.read_with(cx, |stage, _| {
        let drawing = &stage.drawing;
        assert_eq!((drawing.tool, drawing.color, drawing.size(), drawing.laser), (call::Tool::Arrow, Some(2), 4, false));
        assert_eq!(drawing.sizes, [3, 5, 4, 3, 3], "each has its own");
        assert!(drawing.pen.is_none(), "a click on a tool isn't a dot");
        assert!(!drawing.inking);
    });
    cx.simulate_input("there");
    assert_eq!(typed(&stage, cx), "hithere", "a letter is only a tool when nobody types");
    click("chat", cx);
    holds(&stage, cx);
    click("done", cx);
    assert!(cx.debug_bounds("tools").is_none());
    assert_eq!(ends(cx), was);
}

#[gpui::test]
fn keys_pick_the_tools(cx: &mut TestAppContext) {
    use call::Tool;
    let (stage, cx) = call(true, cx);
    share(&stage, cx);
    let held = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| (stage.drawing.open, stage.drawing.tool, stage.drawing.laser));
    let was = held(cx);
    cx.simulate_keystrokes("a l");
    assert_eq!(held(cx), was, "the tools are closed");
    click("draw", cx);
    cx.simulate_keystrokes("r");
    assert_eq!(held(cx), (true, Tool::Box, false));
    cx.simulate_keystrokes("l");
    assert_eq!(held(cx), (true, Tool::Box, true));
    cx.simulate_keystrokes("p ] c");
    assert_eq!(held(cx), (true, Tool::Pen, false));
    stage.read_with(cx, |stage, _| assert_eq!(stage.drawing.sizes[0], 4));
    stage.update(cx, |stage, _| stage.keys = [("arrow".to_owned(), "b".to_owned()), ("pen".to_owned(), String::new())].into());
    cx.simulate_keystrokes("a");
    assert_eq!(held(cx).1, Tool::Pen);
    cx.simulate_keystrokes("b p");
    assert_eq!(held(cx).1, Tool::Arrow);
    happens(call::Event::Drawn(line(1, None, Some("ana"), Tool::Pen, true)), &stage, cx);
    happens(call::Event::Drawn(line(2, None, Some("ana"), Tool::Pen, true)), &stage, cx);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(count(&stage, cx).0, 1);
    cx.simulate_keystrokes("x escape");
    assert_eq!((count(&stage, cx).0, held(cx).0), (0, false));
}

#[gpui::test]
fn a_key_moves_to_what_took_it(cx: &mut TestAppContext) {
    use crate::keys::Key;
    let (stage, cx) = call(true, cx);
    let stroke = |text| gpui::Keystroke::parse(text).unwrap();
    let kept = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.keys.clone().into_iter().collect::<Vec<_>>());
    let give = |name, text, cx: &mut VisualTestContext| stage.update(cx, |stage, cx| stage.give_key(Key::named(name), stroke(text), cx));
    give("mute", "ctrl-m", cx);
    assert_eq!(kept(cx), [("mute".into(), "ctrl-m".into())]);
    give("camera", "ctrl-m", cx);
    assert_eq!(kept(cx).len(), 1, "it asks first");
    stage.update(cx, |stage, cx| stage.take_key(cx));
    assert_eq!(kept(cx), [("camera".into(), "ctrl-m".into()), ("mute".into(), String::new())]);
    give("mute", "cmd-d", cx);
    give("camera", "cmd-e", cx);
    assert_eq!(kept(cx), [], "the usual ones aren't kept");

    let learns = |cx: &mut VisualTestContext| {
        stage.update_in(cx, |stage, window, cx| {
            stage.settings = Some(window.window_handle());
            stage.learn("mute", cx);
        })
    };
    let muted = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.mic);
    let was = muted(cx);
    learns(cx);
    cx.simulate_keystrokes("cmd-q k cmd-d");
    assert_eq!((kept(cx).len(), muted(cx)), (0, was), "it is only heard");
    learns(cx);
    cx.simulate_keystrokes("cmd-j");
    assert_eq!(kept(cx), [("mute".into(), "cmd-j".into())]);
    learns(cx);
    cx.simulate_keystrokes("backspace");
    assert_eq!(kept(cx), [("mute".into(), String::new())]);
    learns(cx);
    cx.simulate_keystrokes("escape");
    stage.read_with(cx, |stage, _| assert!(stage.learning.is_none()));
}

#[gpui::test]
fn lines_fade_or_stay(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    // Asks macOS which app is in front.
    stage.update(cx, |stage, _| stage.looking = None);
    let wait = |ms, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    let pen = |id, keep| line(id, Some("ana"), Some("ben"), call::Tool::Pen, keep);
    let more = |id| call::Mark { first: false, points: vec![(0.2, 0.2), (0.3, 0.3)], ..pen(id, false) };
    for id in [1, 2] {
        happens(call::Event::Drawn(pen(id, false)), &stage, cx);
    }
    happens(call::Event::Drawn(pen(3, true)), &stage, cx);
    wait(2000, cx);
    happens(call::Event::Drawn(more(2)), &stage, cx);
    wait(1200, cx);
    assert_eq!(count(&stage, cx), (3, 5), "still fading");
    for _ in 0..20 {
        wait(20, cx);
    }
    assert_eq!(count(&stage, cx), (2, 4), "the one still drawn on, and the one that stays");
    for _ in 0..400 {
        wait(20, cx);
    }
    assert_eq!(count(&stage, cx), (1, 1));
    happens(call::Event::State(call::State::Ended(call::Reason::HungUp)), &stage, cx);
    assert_eq!(count(&stage, cx), (0, 0));
}

#[gpui::test]
fn lines_go_when_they_should(cx: &mut TestAppContext) {
    use call::{Cut, Event, Tool};
    let (stage, cx) = call(false, cx);
    let theirs = |id| line(id, Some("ben"), Some("ana"), Tool::Pen, true);
    let cut = |by: &str, cut| Event::Cut { by: by.into(), on: Some("ana".into()), cut };
    let late = |id| Event::Drawn(call::Mark { first: false, points: vec![(0.5, 0.5); 3], ..theirs(id) });

    happens(Event::Drawn(line(1, Some("ben"), Some("ana"), Tool::Arrow, true)), &stage, cx);
    happens(late(1), &stage, cx);
    happens(late(1), &stage, cx);
    for _ in 0..6 {
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
    assert_eq!(count(&stage, cx), (1, 2), "an arrow has two ends");
    happens(Event::Drawn(theirs(1)), &stage, cx);
    assert_eq!(count(&stage, cx), (1, 1), "sent once more");
    happens(cut("cleo", Cut::Line(1)), &stage, cx);
    happens(cut("cleo", Cut::Mine), &stage, cx);
    assert_eq!(count(&stage, cx).0, 1, "not hers");
    happens(cut("ben", Cut::Line(1)), &stage, cx);
    happens(late(1), &stage, cx);
    assert_eq!(count(&stage, cx).0, 0, "it doesn't come back");

    for id in 0..110 {
        happens(Event::Drawn(theirs(id)), &stage, cx);
    }
    assert_eq!(count(&stage, cx).0, 100);
    happens(Event::Drawn(line(1, None, Some("ana"), Tool::Pen, true)), &stage, cx);
    happens(cut("ben", Cut::Mine), &stage, cx);
    assert_eq!(count(&stage, cx).0, 1, "ours stays");
    happens(cut("ana", Cut::All), &stage, cx);
    assert_eq!(count(&stage, cx).0, 0);

    happens(Event::Drawn(theirs(1)), &stage, cx);
    happens(Event::Drawn(line(2, None, Some("ana"), Tool::Pen, true)), &stage, cx);
    happens(Event::State(call::State::Reconnecting), &stage, cx);
    happens(Event::State(call::State::Connected), &stage, cx);
    assert_eq!(count(&stage, cx).0, 2, "nobody would send theirs again yet");
    stage.update(cx, |stage, _| stage.looking = None);
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_secs(6));
        cx.run_until_parked();
    }
    assert_eq!(count(&stage, cx).0, 1, "whoever drew the rest sends it again");
    happens(Event::Drawn(theirs(1)), &stage, cx);
    happens(Event::ParticipantLeft { id: "ben".into() }, &stage, cx);
    assert_eq!(count(&stage, cx).0, 1, "ben left");
    share(&stage, cx);
    happens(Event::VideoRemoved { participant: "ana".into(), track: "screen".into() }, &stage, cx);
    assert_eq!(count(&stage, cx).0, 0, "the screen is gone");
}

#[gpui::test]
fn our_lines_stay_when_our_line_starts_over(cx: &mut TestAppContext) {
    use call::{Event, State, Tool};
    let (stage, cx) = call(false, cx);
    share(&stage, cx);
    happens(Event::Drawn(line(1, None, Some("ana"), Tool::Pen, true)), &stage, cx);
    assert_eq!(count(&stage, cx).0, 1);
    // A full reconnect takes everyone's tracks and everyone away, then brings them back.
    happens(Event::State(State::Reconnecting), &stage, cx);
    happens(Event::VideoRemoved { participant: "ana".into(), track: "screen".into() }, &stage, cx);
    happens(Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    happens(Event::ParticipantJoined { id: "ana".into(), name: "Ana".into(), host: false }, &stage, cx);
    happens(Event::State(State::Connected), &stage, cx);
    assert_eq!(count(&stage, cx).0, 1, "nobody else has it to send again");
    // Nothing to do with it, and it needs the main thread.
    stage.update(cx, |stage, _| stage.looking = None);
    stage.update(cx, |stage, cx| stage.attach_video("ana", "screen", true, "", cx));
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert_eq!(count(&stage, cx).0, 1, "the screen came back");
    // She stopped sharing while we were cut off, and stayed.
    happens(Event::State(State::Reconnecting), &stage, cx);
    happens(Event::VideoRemoved { participant: "ana".into(), track: "screen".into() }, &stage, cx);
    happens(Event::State(State::Connected), &stage, cx);
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert_eq!(count(&stage, cx).0, 0, "that screen stayed away");
}

#[gpui::test]
fn the_lines_of_others_stay_until_they_would_send_them_again(cx: &mut TestAppContext) {
    use call::{Event, State, Tool};
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| stage.looking = None);
    // Seeing her screen asks everyone for their lines, and nobody answers us twice within a few seconds.
    stage.update(cx, |stage, cx| stage.attach_video("ana", "a", true, "screen 1", cx));
    happens(Event::Drawn(line(1, Some("ben"), Some("ana"), Tool::Pen, true)), &stage, cx);
    // A short loss that takes nobody's tracks away. As with hands, what ben drew stays until he would answer.
    for _ in 0..2 {
        happens(Event::State(State::Reconnecting), &stage, cx);
        happens(Event::State(State::Connected), &stage, cx);
        assert_eq!(count(&stage, cx).0, 1, "forgotten and asked for at once, when ben won't send it");
    }
}

#[gpui::test]
fn what_was_wiped_does_not_come_back(cx: &mut TestAppContext) {
    use call::{Event, Tool};
    let (stage, cx) = call(false, cx);
    let from_ben = |page| Event::Drawn(call::Mark { page, ..line(1, Some("ben"), None, Tool::Pen, true) });
    happens(Event::Sharing(true), &stage, cx);
    happens(from_ben(Some(0)), &stage, cx);
    // Change window, while ben is cut off.
    happens(Event::Sharing(true), &stage, cx);
    happens(from_ben(Some(0)), &stage, cx);
    assert_eq!(count(&stage, cx).0, 0, "he is back and sends it again");

    // As ben: ana wiped hers while we were away.
    let ours = |id, page| Event::Drawn(call::Mark { page: Some(page), ..line(id, None, Some("ana"), Tool::Pen, true) });
    happens(ours(1, 0), &stage, cx);
    happens(ours(2, 7), &stage, cx);
    happens(Event::Paged { on: "ana".into(), page: 7 }, &stage, cx);
    assert_eq!(count(&stage, cx).0, 1, "only what was drawn since");
}

#[gpui::test]
fn of_two_screens_that_started_at_once_the_lower_id_stays(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = call(false, cx);
    // Asks macOS which app is in front.
    stage.update(cx, |stage, _| stage.looking = None);
    let crosses = |us: &str, cx: &mut VisualTestContext| {
        happens(Event::Us(us.into()), &stage, cx);
        happens(Event::Sharing(true), &stage, cx);
        stage.update(cx, |stage, cx| stage.attach_video("ana", us, true, "screen 1", cx));
        place("share", cx);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        stage.read_with(cx, |stage, _| (stage.sharing, stage.failed.is_some()))
    };
    assert_eq!(crosses("abe", cx), (true, false), "ours stays, and can be stopped");
    assert_eq!(crosses("ben", cx), (false, true), "hers does");
}

#[gpui::test]
fn lines_wait_for_a_sharer_whose_line_starts_over(cx: &mut TestAppContext) {
    use call::{Event, Tool};
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| stage.looking = None);
    let shows = |track: &str, capture: &str, cx: &mut VisualTestContext| stage.update(cx, |stage, cx| stage.attach_video("ana", track, true, capture, cx));
    let goes = |track: &str, cx: &mut VisualTestContext| happens(Event::VideoRemoved { participant: "ana".into(), track: track.into() }, &stage, cx);
    let draws = |cx: &mut VisualTestContext| happens(Event::Drawn(line(1, Some("ben"), Some("ana"), Tool::Pen, true)), &stage, cx);
    let later = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(6));
        cx.run_until_parked();
    };

    shows("a", "screen 1", cx);
    draws(cx);
    happens(Event::Drawn(line(2, None, Some("ana"), Tool::Pen, true)), &stage, cx);
    goes("a", cx);
    let ours = |to: Option<&str>, cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.staying(to).len());
    assert_eq!((ours(None, cx), ours(Some("ben"), cx), ours(Some("ana"), cx)), (0, 0, 1), "only she has it while it waits");
    happens(Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    happens(Event::ParticipantJoined { id: "ana".into(), name: "Ana".into(), host: false }, &stage, cx);
    shows("b", "screen 1", cx);
    later(cx);
    assert_eq!(count(&stage, cx).0, 2, "the same screen, sent again");

    goes("b", cx);
    shows("c", "screen 2", cx);
    assert_eq!(count(&stage, cx).0, 0, "not on another picture");

    draws(cx);
    goes("c", cx);
    later(cx);
    assert_eq!(count(&stage, cx).0, 0, "it stayed away");

    // An older build names every screen alike.
    shows("d", "screen", cx);
    draws(cx);
    goes("d", cx);
    assert_eq!(count(&stage, cx).0, 0, "can't tell, so at once");
}

#[gpui::test]
fn a_late_batch_still_grows_evenly(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    // Asks macOS which app is in front.
    stage.update(cx, |stage, _| stage.looking = None);
    let pen = |id, by| line(id, by, Some("ana"), call::Tool::Pen, true);
    let more = |mark: call::Mark, points| call::Event::Drawn(call::Mark { first: false, points: vec![(0.5, 0.5); points], ..mark });
    happens(call::Event::Drawn(pen(1, Some("ben"))), &stage, cx);
    happens(more(pen(1, Some("ben")), 30), &stage, cx);
    let mut grew = vec![count(&stage, cx).1];
    while grew.len() < 40 && grew.last() < Some(&31) {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
        grew.push(count(&stage, cx).1);
    }
    assert_eq!(grew[..3], [1, 11, 15]);
    assert_eq!((grew.len(), grew.last()), (13, Some(&31)), "a fifth of a second: {grew:?}");
    happens(call::Event::Drawn(pen(2, None)), &stage, cx);
    happens(more(pen(2, None), 9), &stage, cx);
    assert_eq!(count(&stage, cx).1, 41, "ours is there at once");
    happens(more(pen(1, Some("ben")), 500), &stage, cx);
    cx.executor().advance_clock(Duration::from_millis(16));
    cx.run_until_parked();
    assert_eq!(count(&stage, cx).1, 541, "so is a whole line sent once more");
}

#[gpui::test]
fn undo_and_clear(cx: &mut TestAppContext) {
    use call::{Event, Tool};
    let (stage, cx) = call(false, cx);
    share(&stage, cx);
    click("draw", cx);
    happens(Event::Drawn(line(9, Some("ben"), Some("ana"), Tool::Box, true)), &stage, cx);
    let was = place("pen", cx);
    for id in 0..3 {
        happens(Event::Drawn(line(id, None, Some("ana"), Tool::Box, true)), &stage, cx);
    }
    click("undo", cx);
    assert_eq!(place("pen", cx), was);
    assert_eq!(count(&stage, cx).0, 3);
    click("clear", cx);
    assert_eq!(count(&stage, cx).0, 1);
}

#[gpui::test]
fn scrolling_over_the_picture_changes_how_thick(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};
    let (stage, cx) = call(false, cx);
    // Asks macOS which app is in front.
    stage.update(cx, |stage, _| stage.looking = None);
    let at = share(&stage, cx).center();
    let size = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.drawing.size());
    let ringed = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.drawing.ringed());
    let scroll = |delta: ScrollDelta, ms: u64, cx: &mut VisualTestContext| {
        place("picture", cx);
        cx.simulate_event(ScrollEvent { position: at, delta, modifiers: Modifiers::default(), touch_phase: TouchPhase::Moved, source: ScrollSource::Pointer });
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    };
    let notch = |up: f32| ScrollDelta::Lines(point(0., up));
    let swipe = |up: f32| ScrollDelta::Pixels(point(px(0.), px(up)));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    scroll(notch(0.3), 100, cx);
    assert_eq!(size(cx), 3, "people scroll a shared page by habit, so not with the tools closed");
    click("draw", cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    scroll(notch(0.3), 100, cx);
    assert_eq!((size(cx), ringed(cx)), (4, true), "a click of a wheel is one size, however far it says it went");
    scroll(notch(-3.), 20, cx);
    scroll(notch(-3.), 100, cx);
    assert_eq!(size(cx), 3, "and never two at once");
    cx.executor().advance_clock(Duration::from_millis(1000));
    cx.run_until_parked();
    assert!(!ringed(cx), "the ring goes");
    scroll(swipe(15.), 16, cx);
    scroll(swipe(15.), 16, cx);
    assert_eq!(size(cx), 3, "a trackpad has to go some way");
    scroll(swipe(15.), 16, cx);
    assert_eq!(size(cx), 4);
    for _ in 0..200 {
        scroll(swipe(40.), 10, cx);
    }
    assert_eq!(size(cx), 8, "one that keeps rolling stops at the thickest");
    for _ in 0..200 {
        scroll(swipe(-40.), 10, cx);
    }
    assert_eq!(size(cx), 1);
    cx.simulate_keystrokes("h");
    assert_eq!(size(cx), 5, "each tool has its own");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    scroll(notch(1.), 100, cx);
    assert_eq!((size(cx), ringed(cx)), (5, false), "not while a line is drawn");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("e");
    scroll(notch(1.), 100, cx);
    cx.simulate_keystrokes("p");
    assert_eq!(size(cx), 1, "the eraser has no size");
    stage.read_with(cx, |stage, _| assert_eq!(stage.kept().sizes, Some(vec![1, 5, 3, 3, 3]), "for the next call too"));
}

#[gpui::test]
fn words_are_typed_where_they_go(cx: &mut TestAppContext) {
    use call::{Event, Tool};
    let (stage, cx) = call(false, cx);
    share(&stage, cx);
    let writing = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, cx| stage.drawing.writing.as_ref().map(|(_, at, words)| (*at, words.read(cx).text().to_string())));
    click("draw", cx);
    let picture = settled(&stage, cx);
    let at = picture.origin + point(picture.size.width * 0.25, picture.size.height * 0.5);
    cx.simulate_keystrokes("t");
    place("picture", cx);
    cx.simulate_click(at, Modifiers::default());
    let (place_of_words, text) = writing(cx).expect("a field where it was pressed");
    assert!((place_of_words.0 - 0.25).abs() < 0.01 && (place_of_words.1 - 0.5).abs() < 0.01 && text.is_empty(), "{place_of_words:?}");
    assert_eq!(count(&stage, cx).0, 0, "a press is not a dot");
    let field = place("words", cx);
    assert!(field.x > at.x && (field.y - at.y).abs() < px(2.), "it starts at the press, halfway up: {field:?} {at:?}");
    cx.simulate_input("pen");
    assert_eq!(writing(cx).unwrap().1, "pen", "letters are words here, not tools");
    stage.read_with(cx, |stage, _| assert_eq!(stage.drawing.tool, Tool::Text));
    cx.simulate_keystrokes("escape");
    assert_eq!((writing(cx), stage.read_with(cx, |stage, _| stage.drawing.open)), (None, true), "escape closes the words first");
    place("picture", cx);
    cx.simulate_click(at, Modifiers::default());
    cx.simulate_input("here");
    cx.simulate_keystrokes("enter");
    assert_eq!(writing(cx), None);
    cx.simulate_keystrokes("p");
    stage.read_with(cx, |stage, _| assert_eq!(stage.drawing.tool, Tool::Pen, "the keys are tools again"));
    // What the call says when it is sent.
    let text = |id, by: Option<&str>, words: &str| Event::Drawn(call::Mark { text: words.into(), points: vec![(0.25, 0.5)], ..line(id, by, Some("ana"), Tool::Text, true) });
    happens(text(1, None, "here"), &stage, cx);
    happens(text(1, Some("ben"), "there"), &stage, cx);
    place("picture", cx);
    assert_eq!(count(&stage, cx), (2, 2));
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(count(&stage, cx).0, 1, "undo takes ours away");
}

#[gpui::test]
fn the_eraser_takes_our_marks_and_undo_brings_them_back(cx: &mut TestAppContext) {
    use call::{Event, Tool};
    let (stage, cx) = call(false, cx);
    share(&stage, cx);
    let (left, none) = (MouseButton::Left, Modifiers::default());
    let across = |id, by: Option<&str>, tool, y: f32| Event::Drawn(call::Mark { points: vec![(0.2, y), (0.5, y), (0.8, y)], ..line(id, by, Some("ana"), tool, true) });
    let words = Event::Drawn(call::Mark { text: "here".into(), points: vec![(0.1, 0.8)], ..line(4, None, Some("ana"), Tool::Text, true) });
    for mark in [across(1, None, Tool::Pen, 0.2), across(2, None, Tool::Box, 0.4), across(3, Some("ben"), Tool::Pen, 0.2), words] {
        happens(mark, &stage, cx);
    }
    click("draw", cx);
    let picture = settled(&stage, cx);
    let at = |x: f32, y: f32| picture.origin + point(picture.size.width * x, picture.size.height * y);
    click("eraser", cx);
    stage.read_with(cx, |stage, _| assert_eq!(stage.drawing.tool, Tool::Eraser));
    place("picture", cx);
    cx.simulate_mouse_down(at(0.9, 0.9), left, none);
    cx.simulate_mouse_up(at(0.9, 0.9), left, none);
    assert_eq!(count(&stage, cx).0, 4, "it leaves no mark, and takes none it isn't on");
    cx.simulate_mouse_down(at(0.5, 0.1), left, none);
    cx.simulate_mouse_move(at(0.5, 0.2), left, none);
    assert_eq!(count(&stage, cx).0, 3, "ours, and not someone else's under it");
    cx.simulate_mouse_move(at(0.5, 0.3), left, none);
    assert_eq!(count(&stage, cx).0, 3, "not what is inside a box");
    cx.simulate_mouse_move(at(0.5, 0.4), left, none);
    cx.simulate_mouse_up(at(0.5, 0.4), left, none);
    assert_eq!(count(&stage, cx).0, 2);
    cx.simulate_mouse_down(at(0.12, 0.8), left, none);
    cx.simulate_mouse_up(at(0.12, 0.8), left, none);
    assert_eq!(count(&stage, cx).0, 1, "a text too");
    place("undo", cx);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(count(&stage, cx).0, 2, "the text is back");
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(count(&stage, cx), (4, 10), "then all that one stroke of the eraser took, as it was");
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(count(&stage, cx).0, 3, "then what was drawn last");
    click("clear", cx);
    assert_eq!(count(&stage, cx).0, 1);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(count(&stage, cx).0, 3, "clearing can be taken back too");
}

#[gpui::test]
fn a_line_that_stands_is_built_once(cx: &mut TestAppContext) {
    use call::{Event, Tool};
    let (stage, cx) = call(false, cx);
    share(&stage, cx);
    let grown = |points| Event::Drawn(call::Mark { first: false, points, ..line(1, None, Some("ana"), Tool::Pen, true) });
    happens(Event::Drawn(line(1, None, Some("ana"), Tool::Pen, true)), &stage, cx);
    happens(grown(vec![(0.4, 0.3), (0.6, 0.2)]), &stage, cx);
    let built = |cx: &mut VisualTestContext| {
        place("picture", cx);
        stage.read_with(cx, |stage, _| stage.drawing.built())
    };
    for _ in 0..5 {
        stage.update(cx, |_, cx| cx.notify());
        assert_eq!(built(cx), 1, "however often it is drawn");
    }
    happens(grown(vec![(0.7, 0.7)]), &stage, cx);
    assert_eq!(built(cx), 2, "it grew");
}

#[gpui::test]
fn whoever_shares_can_wipe_their_screen(cx: &mut TestAppContext) {
    use call::{Event, Tool};
    let (stage, cx) = call(false, cx);
    happens(Event::Sharing(true), &stage, cx);
    let bar = |cx: &mut VisualTestContext| ["mic", "share", "chat", "leave"].map(|id| place(id, cx));
    let was = bar(cx);
    happens(Event::Drawn(line(1, Some("ana"), None, Tool::Pen, true)), &stage, cx);
    assert_eq!(bar(cx), was);
    click("clear drawings", cx);
    assert_eq!(count(&stage, cx).0, 0);
    place("chat", cx);
    assert!(cx.debug_bounds("clear drawings").is_none());
}

#[gpui::test]
fn alone_there_is_a_link_to_send(cx: &mut TestAppContext) {
    use call::{Event, State};
    let (stage, cx) = door(cx);
    stage.update_in(cx, |stage, window, cx| stage.wait_at(Link::fresh("localhost:1"), true, window, cx));
    let shown = |cx: &mut VisualTestContext| {
        stage.update(cx, |stage, _| stage.alone = motion::Fade::still(stage.alone() as u8 as f32));
        place("chat", cx);
        cx.debug_bounds("alone").is_some()
    };
    let ana = || Event::ParticipantJoined { id: "ana".into(), name: "Ana".into(), host: false };
    happens(Event::State(State::Connected), &stage, cx);
    assert!(!shown(cx), "someone may be here");
    happens(Event::Shut(false), &stage, cx);
    assert!(shown(cx));
    click("share", cx);
    assert!(!shown(cx), "what the bar opened is over it");
    click("share", cx);
    assert!(shown(cx));
    click("copy", cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, stage.read_with(cx, |stage, _| stage.invite.as_ref().map(Link::web)));
    happens(ana(), &stage, cx);
    assert!(!shown(cx));
    happens(Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    assert!(shown(cx));
    happens(Event::Shut(true), &stage, cx);
    assert!(shown(cx));
    assert!(cx.debug_bounds("copy").is_none(), "the link lets nobody in");
    click("close alone", cx);
    assert!(!shown(cx));
    happens(Event::Shut(false), &stage, cx);
    assert!(!shown(cx), "it was closed");
    happens(ana(), &stage, cx);
    happens(Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    assert!(shown(cx), "someone was here since");
    stage.update(cx, |stage, _| stage.inviting = true);
    assert!(!shown(cx), "the panel has the same link");
    stage.update(cx, |stage, _| stage.inviting = false);
    happens(Event::Queue(vec![("maya".into(), "Maya".into())]), &stage, cx);
    assert!(!shown(cx), "someone is at the door");
}

#[gpui::test]
fn a_panel_closes_with_its_button(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    click("share", cx);
    assert!(stage.read_with(cx, |stage, _| stage.asking_share));
    // Ana shares first: the draw button takes the share button's place, and the panel with it.
    share(&stage, cx);
    assert!(place_of("choose", cx).is_none());
    assert!(!stage.read_with(cx, |stage, _| stage.asking_share), "or it opens by itself when ana stops, and the bars never fade");
}

#[gpui::test]
fn everyone_left_shows_over_a_list_that_is_gone(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = call(false, cx);
    happens(Event::Shut(false), &stage, cx);
    stage.update(cx, |stage, _| stage.missing = true);
    happens(Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    place("chat", cx);
    assert!(place_of("missed", cx).is_none(), "its button went with ana");
    assert!(stage.read_with(cx, |stage, _| stage.alone()), "nothing is over the picture");
}

#[gpui::test]
fn a_call_that_is_over_says_who_was_in_it(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    happens(call::Event::ParticipantJoined { id: "ben".into(), name: "Ben".into(), host: false }, &stage, cx);
    happens(call::Event::ParticipantLeft { id: "ben".into() }, &stage, cx);
    happens(call::Event::Sharing(true), &stage, cx);
    happens(call::Event::Sharing(false), &stage, cx);
    assert_eq!(place_of("after", cx), None);
    happens(call::Event::State(call::State::Ended(call::Reason::HungUp)), &stage, cx);
    assert!(place_of("after", cx).is_some());
    let (company, showed) = stage.read_with(cx, |stage, _| (stage.company.clone(), stage.showed.clone()));
    let names: Vec<_> = company.iter().map(|(_, name, _)| name.as_str()).collect();
    assert_eq!((names, showed), (vec!["Ana", "Ben"], vec![String::new()]), "also who left before us");
}

#[gpui::test]
fn who_waits_at_our_link_shows_over_other_apps(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    let ours = Link::mine(&host()).unwrap();
    let come = |here| call::Event::Crowd { room: ours.room.clone(), crowd: call::Crowd { here, ..Default::default() } };
    stage.update(cx, |stage, _| {
        stage.state = call::State::Waiting;
        stage.home = true;
        stage.invite = Some(ours.clone());
    });
    let waiting = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.waiting());
    happens(come(7), &stage, cx);
    assert_eq!(waiting(cx), 7);
    let (_, panel) = cx.add_window_view(|_, _| before::Before(stage.clone()));
    assert!(place_of("before", panel).is_some());
    click("close before", panel);
    assert!(stage.read_with(panel, |stage, _| stage.before_closed && stage.home), "closing it joins nothing");
    happens(come(8), &stage, panel);
    assert!(stage.read_with(panel, |stage, _| stage.before_closed), "one more is no reason to come back");
    happens(come(0), &stage, panel);
    assert!(!stage.read_with(panel, |stage, _| stage.before_closed), "the next one to come is");
    happens(come(1), &stage, panel);
    stage.update(panel, |stage, _| stage.home = false);
    assert_eq!(waiting(panel), 0, "at a door or in a call we see them ourselves");
}

#[gpui::test]
fn the_door_says_who_is_there(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    let (ours, mut theirs) = (Link::fresh("localhost:1"), Link::fresh("localhost:1"));
    theirs.secret = None;
    let crowd = |here| call::Crowd { here, ..Default::default() };
    let seen = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.crowd);
    stage.update_in(cx, |stage, window, cx| stage.wait_at(theirs.clone(), false, window, cx));
    happens(call::Event::Crowd { room: ours.room.clone(), crowd: crowd(9) }, &stage, cx);
    assert_eq!(seen(cx), None, "a late answer about another call");
    happens(call::Event::Crowd { room: theirs.room.clone(), crowd: crowd(2) }, &stage, cx);
    assert_eq!(seen(cx), Some(crowd(2)));
    stage.update_in(cx, |stage, window, cx| stage.wait_at(ours, true, window, cx));
    assert_eq!(seen(cx), None);
}

#[gpui::test]
fn waiting_happens_on_the_door_page(cx: &mut TestAppContext) {
    use call::{Event, State};
    let (stage, cx) = door(cx);
    let mut theirs = Link::fresh("localhost:1").held();
    theirs.secret = None;
    stage.update_in(cx, |stage, window, cx| {
        stage.wait_at(theirs.clone(), false, window, cx);
        stage.name = cx.new(|cx| Field::new("Maya".into(), door::LONGEST_NAME, cx));
    });
    happens(Event::Crowd { room: theirs.room.clone(), crowd: call::Crowd { waits: true, ..Default::default() } }, &stage, cx);
    click("enter", cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.state.clone()), State::Knocking);
    assert!(place_of("stop waiting", cx).is_some() && cx.debug_bounds("enter").is_none());
    stage.read_with(cx, |stage, _| assert!(stage.at_door() && !stage.in_call()));
    click("stop waiting", cx);
    assert!(place_of("enter", cx).is_some(), "back at the same door");
    assert!(stage.read_with(cx, |stage, _| stage.invite.as_ref().is_some_and(|link| link.same(&theirs))));
    // A call may only say so once we ask.
    stage.update(cx, |stage, _| stage.state = State::Connecting);
    happens(Event::State(State::Knocking), &stage, cx);
    assert!(place_of("stop waiting", cx).is_some());
    happens(Event::State(State::Connecting), &stage, cx);
    happens(Event::State(State::Connected), &stage, cx);
    assert!(place_of("leave", cx).is_some());
}

#[gpui::test]
fn nothing_of_one_call_is_left_in_the_next(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, cx| {
        (stage.strip_closed, stage.unfoldable, stage.me.small) = (true, true, true);
        (stage.me.away, stage.me.gone) = (Some(Instant::now()), Some(Fade::still(0.)));
        stage.clear(cx);
        assert!(!stage.strip_closed && !stage.unfoldable && !stage.me.small);
        assert!(stage.me.away.is_none() && stage.me.gone.is_none());
    });
}

#[gpui::test]
fn the_host_sees_who_waits(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| stage.invite = Some(Link::fresh("localhost:1").held()));
    let queue = |names: &[&str]| Event::Queue(names.iter().map(|name| (format!("id of {name}"), name.to_string())).collect());
    happens(Event::Held(true), &stage, cx);
    assert!(place_of("who waits", cx).is_none());
    happens(queue(&["Ben"]), &stage, cx);
    click("who waits", cx);
    assert!(place_of("admit 0", cx).is_some() && place_of("deny 0", cx).is_some());
    assert!(place_of("admit all", cx).is_none(), "there is only one");
    happens(queue(&["Ben", "Maya"]), &stage, cx);
    assert!(place_of("admit all", cx).is_some());
    assert_eq!(stage.read_with(cx, |stage, _| stage.queue_words()).as_deref(), Some("2 people are waiting"));
    happens(Event::Held(false), &stage, cx);
    assert!(place_of("admit 0", cx).is_none() && place_of("hold", cx).is_some());
}

#[gpui::test]
fn something_that_failed_once_doesnt_hide_who_waits(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| stage.invite = Some(Link::fresh("localhost:1").held()));
    happens(Event::Held(true), &stage, cx);
    happens(Event::Failed("couldn't send that. try again."), &stage, cx);
    happens(Event::Queue(vec![("ben".into(), "Ben".into())]), &stage, cx);
    assert!(place_of("who waits", cx).is_some(), "the failure stays in its place for the rest of the call");
    // Nothing to do with it, and it needs the main thread.
    stage.update(cx, |stage, _| stage.looking = None);
    for (seconds, there) in [(7, true), (2, false)] {
        cx.executor().advance_clock(Duration::from_secs(seconds));
        cx.run_until_parked();
        assert_eq!(stage.read_with(cx, |stage, _| stage.failed.is_some()), there);
    }
}

#[gpui::test]
fn a_co_host_lets_people_in_and_nothing_more(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = call(false, cx);
    let cohost = |id: &str, on| Event::Cohost { id: id.into(), on };
    let mut link = Link::fresh("localhost:1").held();
    link.secret = None;
    stage.update(cx, |stage, _| stage.invite = Some(link));
    happens(Event::Us("us".into()), &stage, cx);
    happens(Event::Held(true), &stage, cx);
    happens(Event::Show("hosts".into()), &stage, cx);
    assert!(!stage.read_with(cx, |stage, _| stage.can_share()));
    happens(cohost("us", true), &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.can_share() && stage.promoted.is_some() && stage.busy()));
    happens(Event::Queue(vec![("ben".into(), "Ben".into())]), &stage, cx);
    click("who waits", cx);
    assert!(place_of("admit 0", cx).is_some());
    assert!(["lock", "hold", "show"].iter().all(|id| place_of(id, cx).is_none()));
    assert!(place_of("options", cx).is_none(), "nor can they remove anyone");
    happens(cohost("us", false), &stage, cx);
    assert!(place_of("admit 0", cx).is_none());
    assert!(!stage.read_with(cx, |stage, _| stage.can_share() || stage.promoted.is_some()));

    // The host's side.
    stage.update(cx, |stage, _| {
        stage.inviting = false;
        stage.invite = Some(Link::fresh("localhost:1"));
    });
    for on in [true, false] {
        happens(cohost("ana", on), &stage, cx);
        assert_eq!(stage.read_with(cx, |stage, _| stage.tiles[0].helps), on);
    }
    click("options", cx);
    click("cohost", cx);
    assert!(stage.read_with(cx, |stage, _| stage.asked.is_none()));
}

#[gpui::test]
fn the_host_says_who_shares(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = call(false, cx);
    let may = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.can_share());
    happens(Event::Us("us".into()), &stage, cx);
    for (who, can) in [("hosts", false), ("ana", false), ("us", true), ("hosts", false), ("anyone", true)] {
        happens(Event::Show(who.into()), &stage, cx);
        assert_eq!(may(cx), can, "{who}");
    }
    let mut link = Link::fresh("localhost:1");
    let secret = link.secret.take();
    stage.update(cx, |stage, _| (stage.invite, stage.inviting) = (Some(link.clone()), true));
    assert!(place_of("show", cx).is_none(), "a guest has no say");
    link.secret = secret;
    stage.update(cx, |stage, _| stage.invite = Some(link));
    happens(Event::Show("hosts".into()), &stage, cx);
    assert!(may(cx), "it's our call");
    click("show", cx);
    assert!(place_of("show 2", cx).is_some() && cx.debug_bounds("show 3").is_none(), "anyone, only us, or us and Ana");
    assert!(cx.debug_bounds("stop share").is_none());
    share(&stage, cx);
    assert!(place_of("stop share", cx).is_some());
}

#[gpui::test]
fn a_locked_call_knows_us_again(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    let link = Link::fresh("localhost:1");
    let seat = |stage: &mut Stage, window: &mut Window, cx: &mut Context<Stage>| {
        stage.state = call::State::Waiting;
        stage.wait_at(link.clone(), false, window, cx);
        stage.name = cx.new(|cx| Field::new("Ana".into(), door::LONGEST_NAME, cx));
        stage.enter(window, cx);
        let Some(call::Entry { door: call::Door::Ask { last, .. }, .. }) = &stage.join.entry else { panic!() };
        last.clone()
    };
    cx.update(|window, cx| {
        stage.update(cx, |stage, cx| {
            *seat(stage, window, cx).lock().unwrap() = Some("token".into());
            assert_eq!(seat(stage, window, cx).lock().unwrap().as_deref(), Some("token"));
        })
    });
}

#[gpui::test]
fn only_newcomers_are_greeted(cx: &mut TestAppContext) {
    use call::{Event, State};
    let (stage, cx) = door(cx);
    let new = |id: &str, cx: &mut VisualTestContext| {
        let new = stage.read_with(cx, |stage, _| stage.newcomer(id));
        happens(Event::ParticipantJoined { id: id.into(), name: String::new(), host: false }, &stage, cx);
        new
    };
    happens(Event::State(State::Connected), &stage, cx);
    assert!(!new("ana", cx), "here before us");
    happens(Event::Shut(false), &stage, cx);
    assert!(new("ben", cx));
    assert!(!new("ben", cx));
    happens(Event::State(State::Reconnecting), &stage, cx);
    happens(Event::ParticipantLeft { id: "ben".into() }, &stage, cx);
    happens(Event::State(State::Connected), &stage, cx);
    assert!(!new("ben", cx), "it was us who dropped");
    happens(Event::ParticipantLeft { id: "ben".into() }, &stage, cx);
    assert!(new("ben", cx), "he left and came back");
}

#[gpui::test]
fn our_link_lasts_until_we_want_a_new_one(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    let first = Link::mine(&host()).unwrap();
    assert_eq!(Link::mine(&host()).unwrap(), first);
    stage.update_in(cx, |stage, window, cx| stage.wait_at(first.clone(), true, window, cx));
    let answer = |word, cx: &mut VisualTestContext| {
        stage.update_in(cx, |stage, window, cx| stage.renew(window, cx));
        cx.simulate_prompt_answer(word);
        cx.run_until_parked();
        stage.read_with(cx, |stage, _| stage.invite.clone().unwrap())
    };
    assert_eq!(answer("Cancel", cx), first);
    let second = answer("Get a New Link", cx);
    assert!(!second.same(&first));
    assert_eq!(Link::mine(&host()).unwrap(), second);
}

#[gpui::test]
fn the_link_and_the_lock_are_behind_invite(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    assert!(place_of("invite", cx).is_none(), "there is no link to this call");
    let mut link = Link::fresh("localhost:1");
    link.secret = None;
    stage.update(cx, |stage, _| stage.invite = Some(link));
    click("invite", cx);
    assert!(place_of("link", cx).is_some() && place_of("lock", cx).is_none(), "a guest can't lock it");
    assert!(place_of("options", cx).is_none(), "or remove anyone");
    click("link", cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, stage.read_with(cx, |stage, _| stage.invite.as_ref().map(Link::web)));
    stage.update(cx, |stage, _| stage.invite = Some(Link::fresh("localhost:1")));
    assert!(place_of("lock", cx).is_some());
    cx.simulate_click(point(px(400.), px(200.)), Modifiers::default());
    assert!(place_of("link", cx).is_none(), "a click elsewhere closes it");
    click("options", cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.asked.clone().map(|(id, _)| id)), Some("ana".into()));
}

#[gpui::test]
fn the_bar_stays_while_muted_or_sharing(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let busy = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.busy());
    assert!(!busy(cx));
    click("mic", cx);
    assert!(busy(cx));
    click("mic", cx);
    assert!(!busy(cx));
    stage.update(cx, |stage, _| stage.sharing = true);
    assert!(busy(cx));
}

#[gpui::test]
fn messages_are_counted_until_the_chat_opens(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let unread = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.chat.unread);
    for text in ["hi", "there"] {
        happens(call::Event::Said { id: Some("ana".into()), text: text.into() }, &stage, cx);
    }
    assert_eq!(unread(cx), 2);
    assert!(stage.read_with(cx, |stage, _| stage.busy()), "the bar stays until it is read");
    click("chat", cx);
    assert_eq!(unread(cx), 0);
    happens(call::Event::Said { id: Some("ana".into()), text: "again".into() }, &stage, cx);
    assert_eq!(unread(cx), 0);
}

#[gpui::test]
fn a_message_shows_above_the_closed_chat(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let says = |text: &str| call::Event::Said { id: Some("ana".into()), text: text.into() };
    assert!(place_of("news", cx).is_none());
    happens(says("**hello**\nthere"), &stage, cx);
    std::thread::sleep(Duration::from_millis(20));
    assert!(place_of("news", cx).is_some());
    click("chat", cx);
    assert!(place_of("news", cx).is_none());
    happens(says("again"), &stage, cx);
    assert!(place_of("news", cx).is_none(), "it is in the open chat");
}

#[gpui::test]
fn talking_while_muted_is_said(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let said = |cx: &mut VisualTestContext| {
        std::thread::sleep(Duration::from_millis(20));
        place_of("unheard", cx).is_some()
    };
    happens(call::Event::Unheard, &stage, cx);
    assert!(!said(cx), "they hear us");
    click("mic", cx);
    happens(call::Event::Voice { id: "ana".into(), step: 5 }, &stage, cx);
    happens(call::Event::Unheard, &stage, cx);
    assert!(!said(cx), "it may be her, out of our speaker");
    stage.update(cx, |stage, _| stage.tiles.iter_mut().for_each(|tile| (tile.voice, tile.spoke) = (0, None)));
    happens(call::Event::Unheard, &stage, cx);
    assert!(said(cx));
    click("mic", cx);
    assert!(!said(cx));
}

#[gpui::test]
fn nobody_looks_muted_while_we_are_cut_off(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let muted = |off| call::Event::Muted { id: "ana".into(), mic: off, camera: off };
    let looks = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| (stage.tiles[0].mic_off, stage.tiles[0].camera_off));
    happens(muted(false), &stage, cx);
    happens(call::Event::State(call::State::Reconnecting), &stage, cx);
    happens(muted(true), &stage, cx);
    assert_eq!(looks(cx), (false, false));
    assert!(place_of("reconnecting", cx).is_some());
    happens(call::Event::State(call::State::Connected), &stage, cx);
    happens(muted(true), &stage, cx);
    assert_eq!(looks(cx), (true, true));
}

#[gpui::test]
fn escape_closes_one_thing_at_a_time(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let open = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| (stage.asking_share, stage.chat.takes(px(960.)) > px(0.)));
    click("chat", cx);
    click("share", cx);
    assert_eq!(open(cx), (true, true));
    cx.simulate_keystrokes("escape");
    assert_eq!(open(cx), (false, true));
    cx.simulate_keystrokes("escape");
    assert_eq!(open(cx), (false, false));
}

#[gpui::test]
fn a_camera_that_went_away_can_be_tried_again(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    happens(call::Event::CameraUnavailable, &stage, cx);
    click("camera", cx);
    assert!(stage.read_with(cx, |stage, _| stage.camera == Device::On));
    // It comes back by itself too, unless it was turned off.
    happens(call::Event::CameraUnavailable, &stage, cx);
    happens(call::Event::CameraFound, &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.camera == Device::On));
    click("camera", cx);
    happens(call::Event::CameraFound, &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.camera == Device::Off));
}

#[gpui::test]
fn the_wait_for_the_camera_starts_with_the_call(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    for (home, waits) in [(true, false), (false, true)] {
        stage.update(cx, |stage, cx| {
            stage.home = home;
            stage.camera = Device::On;
            stage.me.frame = None;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(stage.read_with(cx, |stage, _| stage.warming.is_some()), waits);
    }
}

#[gpui::test]
fn the_chat_is_still_there_after_coming_back(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, cx| {
        stage.chat.enter("a", cx);
        stage.apply(call::Event::Said { id: Some("ana".into()), text: "hi".into() }, cx);
        stage.apply(call::Event::State(call::State::Ended(call::Reason::HungUp)), cx);
        stage.chat.enter("a", cx);
        assert_eq!(stage.chat.unread, 1);
        stage.chat.enter("b", cx);
        assert_eq!(stage.chat.unread, 0);
    });
}

#[gpui::test]
fn closing_the_window_asks_before_it_ends_a_call(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    let may = |cx: &mut VisualTestContext| stage.update_in(cx, |stage, window, cx| stage.may_close(window, cx));
    assert!(may(cx));
    happens(call::Event::State(call::State::Connected), &stage, cx);
    assert!(!may(cx) && !may(cx));
    cx.simulate_prompt_answer("Stay");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt(), "asked once");
    assert!(!may(cx) && cx.has_pending_prompt());
}

#[gpui::test]
fn everyone_looks_at_whoever_talks(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    happens(call::Event::ParticipantJoined { id: "ben".into(), name: "Ben".into(), host: true }, &stage, cx);
    // Ana, Ben and us, from left to right.
    let ways = |cx: &mut VisualTestContext| {
        stage.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        stage.read_with(cx, |stage, _| {
            stage.tiles.iter().chain([&stage.me]).map(|tile| tile.eyes.unwrap().goal().origin.x.as_f32().signum()).collect::<Vec<_>>()
        })
    };
    let talks = |id: &str, step, cx: &mut VisualTestContext| happens(call::Event::Voice { id: id.into(), step }, &stage, cx);
    talks("ben", TALKING, cx);
    let at_ben = ways(cx);
    talks("ana", TALKING, cx);
    assert_eq!(ways(cx), at_ben, "Ben isn't done");
    talks("ben", 0, cx);
    assert_ne!(ways(cx), at_ben);
    let at_ana = ways(cx);
    talks("ana", 0, cx);
    assert_eq!(ways(cx), at_ana, "nobody talks, so nobody turns");
}

/// Ana, Ben and Priya, shown like a film, and what to pass the time with: who talks, and for how long.
fn film(cx: &mut TestAppContext) -> (Entity<Stage>, &mut VisualTestContext, impl FnMut(&str, u32, &mut VisualTestContext)) {
    let (stage, cx) = call(false, cx);
    // Everyone is where they go at once, to be clicked on.
    cx.update(|_, cx| cx.set_reduce_motion(true));
    for name in ["Ben", "Priya"] {
        happens(call::Event::ParticipantJoined { id: name.to_lowercase(), name: name.into(), host: false }, &stage, cx);
    }
    let mut now = Instant::now();
    stage.update(cx, |stage, cx| {
        stage.set_film(true, cx);
        // Only the test says what time it is.
        stage.directing = None;
        stage.director = director::Director::new(now);
        stage.direct(now, cx);
    });
    let whose = stage.clone();
    (stage, cx, move |who: &str, seconds: u32, cx: &mut VisualTestContext| {
        for id in ["ana", "ben", "priya"] {
            happens(call::Event::Voice { id: id.into(), step: if who == id { TALKING } else { 0 } }, &whose, cx);
        }
        for _ in 0..seconds * 10 {
            now += director::TICK;
            whose.update(cx, |stage, cx| stage.direct(now, cx));
        }
        cx.run_until_parked();
    })
}

fn large(stage: &Entity<Stage>, cx: &mut VisualTestContext) -> Vec<String> {
    stage.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    stage.read_with(cx, |stage, _| stage.tiles.iter().filter(|tile| !tile.small).map(|tile| tile.id.clone()).collect())
}

#[gpui::test]
fn whoever_has_a_large_place_is_sent_whole(cx: &mut TestAppContext) {
    let (stage, cx, mut talk) = film(cx);
    stage.update(cx, |stage, _| stage.tiles.iter_mut().for_each(|tile| tile.track = Some("camera".into())));
    let sent = |cx: &mut VisualTestContext| {
        large(&stage, cx);
        stage.read_with(cx, |stage, _| stage.tiles.iter().map(|tile| tile.view).collect::<Vec<_>>())
    };
    talk("ben", 20, cx);
    assert_eq!(sent(cx), [call::View::Whole, call::View::Small, call::View::Small]);
    // Two who answer each other leave one, who is as large as they are.
    talk("priya", 3, cx);
    talk("ben", 3, cx);
    assert_eq!(large(&stage, cx).len(), 2);
    assert_eq!(sent(cx), [call::View::Whole; 3]);
}

#[gpui::test]
fn a_block_stands_clear_of_those_in_front(cx: &mut TestAppContext) {
    let (stage, cx, _) = film(cx);
    stage.update(cx, |stage, _| stage.tiles.iter_mut().for_each(|tile| tile.camera_off = true));
    // As narrow as with the chat open: one above, two under them.
    cx.simulate_resize(size(px(680.), px(600.)));
    assert_eq!(large(&stage, cx).len(), 3);
    let tile = stage.read_with(cx, |stage, _| stage.tiles[1].motion.unwrap().goal());
    place("block ben", cx);
    let block = cx.debug_bounds("block ben").unwrap();
    // Its name is under it.
    let name = px(26.);
    assert!(block.size.height + name <= tile.size.height, "{block:?} in {tile:?}");
    assert!(block.bottom() + name <= px(600.) - px(44.), "{block:?}");
}

#[gpui::test]
fn a_picture_that_stands_still_for_long_makes_way(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    // Asks macOS which app is in front.
    stage.update(cx, |stage, _| stage.looking = None);
    let away = |who: &[&str]| call::Event::Away(who.iter().map(|id| id.to_string()).collect());
    let wait = |seconds, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(seconds));
        cx.run_until_parked();
    };
    let covered = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.tiles[0].gone.is_some_and(|gone| gone.at(Instant::now() + FADE_BLOCK) == 1.));
    happens(away(&["ana", ""]), &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.me.away.is_some()), "ours says so too");
    wait(9, cx);
    assert!(!covered(cx));
    // It came back for a moment, so the time starts anew.
    happens(away(&[""]), &stage, cx);
    happens(away(&["ana", ""]), &stage, cx);
    wait(9, cx);
    assert!(!covered(cx));
    wait(1, cx);
    assert!(covered(cx));
    assert!(stage.read_with(cx, |stage, _| stage.me.gone.is_none()), "ours goes on moving");
    happens(away(&[]), &stage, cx);
    assert!(!covered(cx));
}

#[gpui::test]
fn when_the_talk_moves_two_change_places(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let ids = ["ana", "ben", "priya", "maya", "theo", "kofi", "lena"];
    for id in ids {
        happens(call::Event::ParticipantJoined { id: id.into(), name: id.into(), host: false }, &stage, cx);
    }
    let mut now = Instant::now();
    stage.update(cx, |stage, cx| {
        stage.set_film(true, cx);
        stage.directing = None;
        stage.director = director::Director::new(now);
        stage.direct(now, cx);
    });
    for window in [size(px(1728.), px(1080.)), size(px(1200.), px(750.))] {
        cx.simulate_resize(window);
        cx.run_until_parked();
        let seats = |cx: &mut VisualTestContext| {
            stage.read_with(cx, |stage, _| {
                let mut seats: Vec<_> = stage.tiles.iter().map(|tile| (tile.id.clone(), tile.motion.unwrap().goal(), tile.small)).collect();
                seats.sort_by(|a, b| a.0.cmp(&b.0));
                seats
            })
        };
        let (mut changes, mut moves, mut most) = (0, 0, 0);
        // Thirty seconds, each talking for two and a half, as the guests of the pictures do.
        for turn in 0..12 {
            let before = seats(cx);
            for id in ids {
                happens(call::Event::Voice { id: id.into(), step: if id == ids[turn * 3 % 7] { TALKING } else { 0 } }, &stage, cx);
            }
            for _ in 0..25 {
                now += director::TICK;
                stage.update(cx, |stage, cx| stage.direct(now, cx));
            }
            cx.run_until_parked();
            let after = seats(cx);
            let moved = before.iter().zip(&after).filter(|(a, b)| a.1 != b.1).count();
            changes += (moved > 0) as usize;
            moves += moved;
            let large = |seats: &[(String, Bounds<Pixels>, bool)]| seats.iter().filter(|seat| !seat.2).count();
            let came = before.iter().zip(&after).filter(|(a, b)| a.2 && !b.2).count();
            // Each who comes changes places with one who goes.
            if large(&before) == large(&after) && moved > 2 * came {
                most += 1;
            }
        }
        eprintln!("moves {window:?}: {moves} in {changes} changes, {most} of them with more than two for each who came");
        assert_eq!(most, 0);
        assert!(changes > 3, "the talk moved");
    }
}

#[gpui::test]
fn a_film_shows_whoever_talks(cx: &mut TestAppContext) {
    let (stage, cx, mut talk) = film(cx);
    assert_eq!(large(&stage, cx), ["ana", "ben", "priya"], "nobody has said anything");
    talk("ben", 3, cx);
    assert_eq!(large(&stage, cx), ["ben"]);
    let slot = |id: &str, cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.tiles.iter().find(|tile| tile.id == id).unwrap().motion.unwrap().goal());
    let quiet = slot("ana", cx);
    talk("ana", 1, cx);
    assert_eq!(large(&stage, cx), ["ben"], "not for one word");
    assert_eq!(slot("ana", cx), quiet, "her foot says so, and nobody moves");
    talk("ana", 4, cx);
    assert_eq!(large(&stage, cx), ["ben", "ana"], "an answer, and he stays where he is");
    talk("ana", 6, cx);
    assert_eq!(large(&stage, cx), ["ana"]);
    happens(call::Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    talk("", 1, cx);
    assert_eq!(large(&stage, cx), ["ben", "priya"], "with two there is nothing to pick");
}

#[gpui::test]
fn why_someone_is_not_seen_fits_a_small_picture(cx: &mut TestAppContext) {
    let (stage, cx, mut talk) = film(cx);
    talk("ben", 3, cx);
    happens(call::Event::Locked { id: "priya".into(), lock: Some(call::Lock::Key) }, &stage, cx);
    place("why locked", cx);
    let (why, foot) = (cx.debug_bounds("why locked").unwrap(), cx.debug_bounds("foot priya").unwrap());
    let room = stage.read_with(cx, |stage, _| stage.tiles.iter().find(|tile| tile.id == "priya").unwrap().motion.unwrap().goal().size);
    assert!(why.size.width < room.width && why.size.height < room.height - foot.size.height && why.bottom() <= foot.top(), "{why:?} in {room:?} over {foot:?}");
}

#[gpui::test]
fn words_are_with_whoever_said_them(cx: &mut TestAppContext) {
    let (stage, cx, mut talk) = film(cx);
    let bar = place("chat", cx);
    let said = |id: &str, text: &str| call::Event::Told { id: id.into(), phrase: call::Phrase { text: text.into(), ..Default::default() } };
    let past = |stage: &Entity<Stage>, cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.words.told());
    talk("ben", 3, cx);
    happens(said("ana", "one moment, i am not ready"), &stage, cx);
    place("foot ana", cx);
    let feet: Vec<_> = ["foot ana", "foot priya"].map(|foot| cx.debug_bounds(foot).unwrap()).into();
    let words = cx.debug_bounds("words ana").unwrap();
    assert!(feet[0].contains(&words.center()) && words.left() > feet[0].left(), "in her foot, after her name");
    assert_eq!(feet[0].size.height, feet[1].size.height, "and the foot is as high as her neighbor's");
    happens(said("ben", "shall we start with the numbers"), &stage, cx);
    place("foot ben", cx);
    assert!(cx.debug_bounds("foot ben").unwrap().contains(&cx.debug_bounds("words ben").unwrap().center()), "in his foot");
    assert!(place_of("words ana", cx).is_some(), "and hers stay under her");
    happens(said("priya", "yeah"), &stage, cx);
    assert_eq!(past(&stage, cx), ["Ana: one moment, i am not ready", "Ben: shall we start with the numbers", "Priya: yeah"]);

    // Ours never show on our own picture.
    let hear = |stage: &Entity<Stage>, cx: &mut VisualTestContext| {
        stage.update(cx, |stage, cx| {
            stage.writing = true;
            stage.heard(words::Heard::Bit { text: "can you hear me".into(), done: true, late: 1. }, Instant::now(), cx);
        });
    };
    hear(&stage, cx);
    assert_eq!(past(&stage, cx)[3], "you: can you hear me");
    assert_eq!(place("chat", cx), bar, "the bar held still");
    assert_eq!(place_of("words ", cx), None);
    click("missed", cx);
    assert!(place_of("missed that", cx).is_some());

    stage.update(cx, |stage, cx| stage.set_film(false, cx));
    happens(said("priya", "i can start if nobody else wants to"), &stage, cx);
    place("words priya", cx);
    let words = cx.debug_bounds("words priya").unwrap();
    assert!(cx.debug_bounds("foot priya").unwrap().contains(&words.center()), "in her foot in a grid");
}

#[gpui::test]
fn a_film_can_be_held_and_put_away(cx: &mut TestAppContext) {
    let (stage, cx, mut talk) = film(cx);
    talk("ben", 3, cx);
    large(&stage, cx);
    click("tile ana", cx);
    assert_eq!(large(&stage, cx), ["ana"]);
    talk("priya", 8, cx);
    assert_eq!(large(&stage, cx), ["ana"], "she is held");
    click("tile ana", cx);
    assert_eq!(large(&stage, cx), ["priya"]);

    click("everyone", cx);
    assert_eq!(large(&stage, cx).len(), 3, "a grid");
    assert!(stage.read_with(cx, |stage, _| stage.kept().grid), "and next time too");
    click("everyone", cx);
    assert_eq!(large(&stage, cx), ["priya"]);

    let me = stage.read_with(cx, |stage, _| stage.me.motion.unwrap().goal().center());
    cx.simulate_mouse_move(me + point(px(0.), px(36.)), None, Modifiers::default());
    click("hide me", cx);
    assert!(stage.read_with(cx, |stage, _| stage.held.is_none()), "not whoever is behind it");
    large(&stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.me.motion.is_none()));
    click("show me", cx);
    large(&stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.me.motion.is_some()));

    // Written down once it is over, and only if asked.
    let calls = Theme::path().with_file_name("calls");
    let written = || std::fs::read_dir(&calls).into_iter().flatten().map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap()).collect::<Vec<_>>();
    assert!(written().is_empty());
    stage.update(cx, |stage, _| stage.noting = true);
    talk("ben", 3, cx);

    // Someone held who leaves is let go.
    click("tile ana", cx);
    happens(call::Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.held.is_none()));

    happens(call::Event::State(call::State::Ended(call::Reason::HungUp)), &stage, cx);
    let [notes] = &written()[..] else { panic!("one call") };
    assert!(notes.contains("talks p2 0") && notes.contains("end 2.9") && !notes.contains("ana"), "{notes}");
}

#[gpui::test]
fn whoever_talks_has_a_tile(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let first = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.tiles[..stage.shown()].iter().map(|tile| tile.id.clone()).collect::<Vec<_>>());
    for i in 1..=9 {
        happens(call::Event::ParticipantJoined { id: i.to_string(), name: i.to_string(), host: false }, &stage, cx);
    }
    let talks = |id: &str, cx: &mut VisualTestContext| happens(call::Event::Voice { id: id.into(), step: TALKING }, &stage, cx);
    talks("7", cx);
    assert_eq!(first(cx), ["ana", "1", "2", "3", "4", "5", "6", "7"]);
    talks("8", cx);
    assert_eq!(first(cx), ["ana", "1", "2", "3", "4", "5", "8", "7"]);
    click("more", cx);
    assert_eq!(first(cx)[..3], ["6", "9", "ana"], "everyone else in turn");
}

#[gpui::test]
fn the_background_is_offered_while_macos_can_change_it(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let mut offers = |camera, effects| {
        let choice = call::Choice { id: "a".into(), keep: "a".into(), name: "a".into(), used: true, effects };
        stage.update(cx, |stage, cx| {
            stage.camera = camera;
            stage.picker = Some(picker::Picker::new(picker::Kind::Camera));
            stage.apply(call::Event::Devices { mics: vec![], cameras: vec![choice], speakers: vec![] }, cx);
        });
        place_of("background", cx).is_some()
    };
    assert!(offers(Device::On, true));
    assert!(!offers(Device::Off, true));
    assert!(!offers(Device::On, false));
}

#[gpui::test]
fn the_door_checks_the_microphone_and_speaker(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = door(cx);
    let choice = |id: &str, used| call::Choice { id: id.into(), keep: id.into(), name: format!("system default ({id})"), used, effects: false };
    let devices = |used: &str| Event::Devices {
        mics: ["one", "two"].map(|id| choice(id, id == used)).into(),
        cameras: vec![],
        speakers: vec![choice("three", true)],
    };
    let audible = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.audible);
    happens(devices("one"), &stage, cx);
    happens(Event::OwnVoice { step: 1 }, &stage, cx);
    assert!(!audible(cx));
    happens(Event::OwnVoice { step: 4 }, &stage, cx);
    happens(Event::OwnVoice { step: 0 }, &stage, cx);
    happens(devices("one"), &stage, cx);
    assert!(audible(cx), "and it stays said");
    happens(devices("two"), &stage, cx);
    assert!(!audible(cx), "not by this one yet");
    // Each list is under its own.
    for (id, there, not) in [("pick mic", "mic 1", "speaker 0"), ("pick speaker", "speaker 0", "mic 0")] {
        click(id, cx);
        happens(devices("two"), &stage, cx);
        assert!(place_of(there, cx).is_some() && place_of(not, cx).is_none(), "{id}");
        click(there, cx);
    }
    assert!(place_of("ring", cx).is_some() && place_of("allow mic", cx).is_none());
    happens(Event::MicUnavailable, &stage, cx);
    assert!(place_of("ring", cx).is_none() && place_of("allow mic", cx).is_some());
}

#[gpui::test]
fn the_mic_menu_remembers_how_we_sound(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    for (id, original) in [("original sound", true), ("voice", false)] {
        click("pick mic", cx);
        happens(call::Event::Devices { mics: vec![], cameras: vec![], speakers: vec![] }, &stage, cx);
        click(id, cx);
        let kept = stage.read_with(cx, |stage, _| stage.kept());
        assert_eq!(kept.original, original);
        assert!(place_of(id, cx).is_none(), "closed again");
    }
}

#[gpui::test]
fn the_door_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    cx.simulate_resize(size(px(720.), px(480.)));
    for mic in [Device::On, Device::Unavailable] {
        stage.update(cx, |stage, _| {
            stage.theme = theme::Style { text: Some(15.), ..Default::default() }.theme();
            stage.mic = mic;
        });
        for id in ["enter", "paste", "camera"] {
            place(id, cx);
            let at = cx.debug_bounds(id).unwrap();
            assert!(at.left() >= px(0.) && at.right() <= px(720.) && at.bottom() <= px(480.), "{id} {at:?}");
        }
    }
}

#[gpui::test]
fn home_keeps_the_way_back_to_calls(cx: &mut TestAppContext) {
    use call::{Event, State};
    let (stage, cx) = door(cx);
    // Other tests share the file.
    stage.update(cx, |stage, _| stage.recent.clear());
    // Going there for real starts a thread that would wake the test up.
    let home = |cx: &mut VisualTestContext| {
        stage.update(cx, |stage, _| {
            stage.state = State::Waiting;
            stage.home = true;
        })
    };
    let mut theirs = Link::fresh("localhost:1");
    theirs.secret = None;
    // One we started counts too, but not the link that is always ours.
    for link in [&Link::mine(&host()).unwrap(), &theirs, &Link::fresh(&host())] {
        home(cx);
        assert!(place_of("new call", cx).is_some());
        stage.update(cx, |stage, _| stage.recent.truncate(1));
        stage.update(cx, |stage, _| {
            stage.home = false;
            stage.invite = Some(link.clone());
        });
        happens(Event::State(State::Connected), &stage, cx);
        happens(Event::ParticipantJoined { id: "ana".into(), name: "Ana".into(), host: false }, &stage, cx);
        happens(Event::State(State::Ended(call::Reason::HungUp)), &stage, cx);
    }
    home(cx);
    assert!(place_of("recent 1", cx).is_some() && place_of("recent 2", cx).is_none());
    // Keys for the microphone and camera do nothing here.
    assert!(stage.read_with(cx, |stage, _| !stage.live() && !stage.in_call()));
    click("forget 1", cx);
    click("forget 0", cx);
    assert!(place_of("recent 0", cx).is_none());
    assert!(stage.read_with(cx, |stage, _| stage.home), "only forgotten");
}

#[gpui::test]
fn a_space_is_made_timed_and_started_from_home(cx: &mut TestAppContext) {
    use call::{Event, State};
    let (stage, cx) = door(cx);
    stage.update(cx, |stage, _| {
        stage.home = true;
        stage.spaces.clear();
    });
    click("new space", cx);
    cx.simulate_input("piano");
    cx.simulate_keystrokes("enter");
    assert_eq!(stage.read_with(cx, |stage, _| stage.space), Some(0));
    click("space calendar", cx);
    click("weekly", cx);
    click("pick length", cx);
    click("pick length 2", cx);
    click("open calendar", cx);
    let words = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.spaces[0].when.as_ref().unwrap().words());
    assert!(words(cx).starts_with("every ") && words(cx).ends_with(", for 45 minutes"), "{}", words(cx));
    assert!(cx.opened_url().unwrap().ends_with(".ics"));
    click("start", cx);
    let link = stage.read_with(cx, |stage, _| stage.spaces[0].link());
    assert!(stage.read_with(cx, |stage, _| !stage.home && stage.space.is_none() && stage.invite.as_ref() == Some(&link)));
    happens(Event::State(State::Connected), &stage, cx);
    stage.update(cx, |stage, _| stage.recent.clear());
    happens(Event::ParticipantJoined { id: "ana".into(), name: "Ana".into(), host: false }, &stage, cx);
    happens(Event::State(State::Ended(call::Reason::HungUp)), &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.recent.is_empty()), "it has its own place");
    let kept = space::load().unwrap();
    assert_eq!(kept, stage.read_with(cx, |stage, _| stage.spaces.clone()));
    // An event's link opens it with us as its host.
    let sent = link.web();
    stage.update_in(cx, |stage, window, cx| {
        stage.invite = None;
        stage.visit(&sent, window, cx);
    });
    assert_eq!(stage.read_with(cx, |stage, _| stage.invite.clone()), Some(link));
}

#[gpui::test]
fn home_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    cx.simulate_resize(size(px(720.), px(480.)));
    for text in [None, Some(15.)] {
        stage.update_in(cx, |stage, window, cx| {
            stage.home = true;
            stage.go_home(window, cx);
            assert!(stage.invite.is_some(), "home has the personal link");
            stage.theme = theme::Style { text, ..Default::default() }.theme();
            stage.recent = (0..recent::CALLS).map(|_| recent::Recent::of(&Link::fresh("localhost:1"))).collect();
            // Many of them scroll.
            stage.spaces = (0..6).map(|_| space::Space::new("piano", "localhost:1")).collect();
        });
        for id in ["new call", "paste", "link", "yours", "new space", "start space 0", "settings"] {
            place(id, cx);
            let at = cx.debug_bounds(id).unwrap();
            assert!(at.left() >= px(0.) && at.top() >= px(0.) && at.right() <= px(720.) && at.bottom() <= px(480.), "{id} {at:?}");
        }
        let title = cx.debug_bounds("home title").unwrap();
        let actions = cx.debug_bounds("home actions").unwrap();
        let saved = cx.debug_bounds("personal link").unwrap();
        let link = cx.debug_bounds("link").unwrap();
        assert!(title.bottom() < actions.top() && actions.bottom() < saved.top(), "{title:?} {actions:?} {saved:?}");
        assert!(saved.left() <= link.left() && link.right() <= saved.right(), "{saved:?} {link:?}");
        assert!(saved.bottom() <= px(480.), "{saved:?}");
    }
}

#[gpui::test]
fn home_grows_with_the_window(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    stage.update_in(cx, |stage, window, cx| {
        stage.home = true;
        stage.go_home(window, cx);
        stage.recent = (0..recent::CALLS).map(|_| recent::Recent::of(&Link::fresh("localhost:1"))).collect();
        stage.spaces = (0..5).map(|_| space::Space::new("piano", "localhost:1")).collect();
    });
    let mut wide = px(0.);
    for (width, height) in [(960., 600.), (1470., 900.), (1920., 1080.)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.run_until_parked();
        let link = cx.debug_bounds("link").unwrap();
        assert!(link.size.width > wide, "{width}: {link:?}");
        wide = link.size.width;
        let picture = cx.debug_bounds("picture").unwrap();
        assert!(picture.left() > link.right() && picture.right() < px(width), "{width}: {picture:?}");
        // Where ours starts from as the door opens.
        let tile = stage.read_with(cx, |stage, _| ended::tile(size(px(width), px(height - stage.theme.header)), 5, &stage.theme));
        assert!((picture.left() - tile.left()).abs() < px(1.), "{width}: {picture:?} {tile:?}");
    }
    assert_eq!(stage.read_with(cx, |stage, _| stage.theme.size), 1.);
}

#[gpui::test]
fn the_door_grows_with_the_window(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    let (mut wide, mut seen) = (px(0.), px(0.));
    for (width, height) in [(720., 480.), (1144., 715.), (1470., 900.)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.run_until_parked();
        let mirror = layout::mirror(size(px(width), px(height - stage.read_with(cx, |stage, _| stage.theme.header))));
        let enter = cx.debug_bounds("enter").unwrap();
        assert!(mirror.size.width > wide && enter.size.width >= seen, "{width}: {mirror:?} {enter:?}");
        assert!(enter.left() > mirror.right() && enter.right() < px(width) && enter.bottom() < px(height), "{width}: {enter:?}");
        (wide, seen) = (mirror.size.width, enter.size.width);
    }
}

#[gpui::test]
fn home_keeps_new_calls_available_when_the_saved_link_fails(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    stage.update_in(cx, |stage, window, cx| {
        stage.home = true;
        stage.go_home(window, cx);
        assert!(stage.invite.is_some());
        stage.use_personal_link(Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "test: damaged saved link")));
        assert!(stage.invite.is_none() && stage.trouble.is_some());
        cx.notify();
    });
    assert!(place_of("link", cx).is_none());
    assert!(place_of("personal link", cx).is_none());
    assert!(place_of("yours", cx).is_none());
    assert!(place_of("new call", cx).is_some());
    assert!(place_of("paste", cx).is_some());
    click("new call", cx);
    assert!(stage.read_with(cx, |stage, _| !stage.home && stage.invite.is_some()));
}

#[gpui::test]
fn the_calendar_form_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    cx.simulate_resize(size(px(720.), px(480.)));
    stage.update(cx, |stage, _| {
        stage.home = true;
        stage.spaces = vec![space::Space::new("piano", "localhost:1")];
        stage.space = Some(0);
        stage.theme = theme::Style { text: Some(15.), ..Default::default() }.theme();
    });
    click("space calendar", cx);
    click("weekly", cx);
    for id in ["close form", "pick day", "pick end", "open calendar"] {
        place(id, cx);
        let at = cx.debug_bounds(id).unwrap();
        assert!(at.top() >= px(0.) && at.bottom() <= px(480.), "{id} {at:?}");
    }
}

#[gpui::test]
fn settings_change_what_they_say(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    let main = cx.update(|window, _| window.window_handle());
    stage.update(cx, |stage, _| {
        stage.window = Some(main);
        stage.recent = vec![recent::Recent::of(&Link::fresh("localhost:1"))];
    });
    cx.update(|_, cx| settings::open(stage.clone(), cx));
    cx.run_until_parked();
    let window = stage.read_with(cx, |stage, _| stage.settings).unwrap();
    let cx = &mut VisualTestContext::from_window(window, cx);
    // As narrow as it gets, and tall enough that nothing has to be scrolled to.
    cx.simulate_resize(size(px(900.), px(1200.)));
    for id in ["start muted", "start unseen", "fold", "film", "chime", "look", "ember", "large", "clear"] {
        click(id, cx);
    }
    let kept = stage.read_with(cx, |stage, _| stage.kept());
    assert!(kept.muted && kept.unseen && kept.stay && kept.quiet && kept.grid);
    assert_eq!(kept.style, theme::Style { colors: Some("ember".into()), clear: true, text: Some(15.), ..Default::default() });
    stage.read_with(cx, |stage, _| {
        assert_eq!((stage.mic, stage.camera), (Device::Off, Device::Off), "before a call it goes for that one too");
        assert!(stage.theme.base == kept.style.theme().base && stage.theme.text == 15.);
    });
    // None is cut off, also with the large text it has now.
    stage.update(cx, |stage, cx| {
        stage.able = words::Able::Yes;
        cx.notify();
    });
    for (part, all) in [
        ("look", vec!["clear", "blush", "own", "own color"]),
        ("bar", vec!["bar leave", "usual bar", "shelf", "bare", "top"]),
        ("calls", vec!["start unseen", "fold", "waits", "film", "words", "chime", "renew link", "clear recent"]),
    ] {
        click(part, cx);
        for id in all {
            place(id, cx);
            let at = cx.debug_bounds(id).unwrap();
            let page = cx.debug_bounds("page").unwrap();
            assert!(at.left() >= page.left() + px(20.) && at.right() <= page.right() - px(20.), "{id} {at:?} {page:?}");
        }
    }
    // Any color picked keeps the words readable, and both are kept as they were picked.
    click("look", cx);
    click("own background", cx);
    let kept = stage.read_with(cx, |stage, _| stage.kept().style);
    assert_eq!((kept.colors.as_deref(), kept.base.as_deref(), kept.accent.as_deref()), (Some("own"), Some("#203e46"), Some("#e0457b")));
    click("paper", cx);
    assert!(stage.read_with(cx, |stage, _| stage.theme.base == gpui::rgb(0xf1f3f6) && stage.kept().style.base == kept.base));
    // Pointing at a theme only shows it.
    let grape = place("grape", cx);
    cx.simulate_mouse_move(grape, None, Modifiers::default());
    assert!(stage.read_with(cx, |stage, _| stage.pointed == Some("grape") && stage.kept().style.colors.as_deref() == Some("paper")));
    // Another key is picked from the keyboard, and one that is taken asks first.
    let key = |name: &str, cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| keys::Key::named(name).now(&stage.keys).map(|key| keys::show(&key)));
    click("keys", cx);
    click("key mute", cx);
    click("letter j", cx);
    assert_eq!(key("mute", cx).as_deref(), Some("⌘J"));
    click("key mute", cx);
    click("letter q", cx);
    assert!(stage.read_with(cx, |stage, _| stage.learning.as_ref().unwrap().no.is_some()));
    click("letter e", cx);
    click("take key", cx);
    assert_eq!((key("mute", cx).as_deref(), key("camera", cx)), (Some("⌘E"), None));
    click("while you draw", cx);
    click("letter p", cx);
    cx.simulate_keystrokes("k");
    assert_eq!(key("pen", cx).as_deref(), Some("K"));
    click("usual keys", cx);
    assert_eq!((key("mute", cx).as_deref(), key("pen", cx).as_deref()), (Some("⌘D"), Some("P")));
    // The bar can be put in another order from here too.
    cx.update(|_, cx| cx.set_reduce_motion(true));
    click("bar", cx);
    let (from, to) = (place("bar record", cx), place("bar leave", cx));
    carry(from, to + point(px(20.), px(0.)), cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.bar[2].clone()), [bar::Item::Invite, bar::Item::Leave, bar::Item::Record]);
    // A part that was emptied can be filled again.
    for id in ["bar share", "bar hand", "bar everyone", "bar missed that", "bar chat"] {
        let (from, to) = (place(id, cx), place("bar mute", cx));
        carry(from, to, cx);
    }
    assert!(stage.read_with(cx, |stage, _| stage.bar[1].is_empty()));
    let (from, to) = (place("bar chat", cx), place("part 1", cx));
    carry(from, to, cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.bar[1].clone()), [bar::Item::Chat]);
    // What isn't used can be put away under it and taken out again, but not what a call needs.
    for id in ["bar record", "bar leave", "bar hand"] {
        let (from, to) = (place(id, cx), place("shelf", cx));
        carry(from, to, cx);
    }
    let (from, to) = (place("bar record", cx), place("part 1", cx));
    carry(from, to, cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.bar[1..].to_vec()), [vec![bar::Item::Record, bar::Item::Chat], vec![bar::Item::Invite, bar::Item::Leave], vec![bar::Item::Hand]]);
    assert_eq!(stage.read_with(cx, |stage, _| bar::read(stage.kept().bar)), stage.read_with(cx, |stage, _| stage.bar.clone()));
    click("bare", cx);
    click("top", cx);
    assert!(stage.read_with(cx, |stage, _| stage.kept().bare && stage.kept().style.top && stage.theme.bar_at == theme::Edge::Top));
    assert!(place("small bar", cx).y < place("shelf", cx).y - px(150.), "the picture has it on top too");
    click("usual bar", cx);
    assert_eq!(stage.read_with(cx, |stage, _| (stage.bar.clone(), stage.kept().bar, stage.bare, stage.theme.bar_at)), (bar::usual(), None, false, theme::Edge::Bottom));
    click("calls", cx);
    // In a call it is about the next one.
    stage.update(cx, |stage, _| stage.state = call::State::Connected);
    click("start muted", cx);
    assert_eq!(stage.read_with(cx, |stage, _| (stage.muted, stage.mic)), (false, Device::Off));
    stage.update(cx, |stage, _| stage.state = call::State::Waiting);

    click("clear recent", cx);
    cx.simulate_prompt_answer("Clear");
    cx.run_until_parked();
    assert!(stage.read_with(cx, |stage, _| stage.recent.is_empty()));
}

#[gpui::test]
fn large_text_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let (stage, cx) = call(true, cx);
    cx.simulate_resize(size(px(720.), px(480.)));
    let fits = |cx: &mut VisualTestContext, ids: [&'static str; 2]| {
        for id in ids {
            place(id, cx);
            let at = cx.debug_bounds(id).unwrap();
            assert!(at.left() >= px(0.) && at.right() <= px(720.) && at.bottom() <= px(480.), "{id} {at:?}");
        }
    };
    stage.update(cx, |stage, _| {
        stage.theme = theme::Style { text: Some(15.), ..Default::default() }.theme();
        stage.camera = Device::Off;
    });
    happens(call::Event::ParticipantJoined { id: "ben".into(), name: "Ben".into(), host: false }, &stage, cx);
    stage.update(cx, |stage, _| stage.invite = Some(Link::fresh("localhost:1")));
    assert!(stage.read_with(cx, |stage, _| stage.hosting()));
    fits(cx, ["mic", "leave"]);
    // As small as it gets with every word.
    for text in [13., 15.] {
        let width = px(text * 88.);
        stage.update(cx, |stage, _| stage.theme = theme::Style { text: Some(text), ..Default::default() }.theme());
        cx.simulate_resize(size(width, px(480.)));
        assert!(place("mic", cx).x > px(0.) && place("leave", cx).x < width);
        let (first, last) = (cx.debug_bounds("mic").unwrap(), cx.debug_bounds("leave").unwrap());
        assert!(first.left() >= px(0.) && last.right() <= width, "{text} {first:?} {last:?}");
    }
    cx.simulate_resize(size(px(720.), px(480.)));
    stage.update(cx, |stage, _| stage.state = call::State::Waiting);
    fits(cx, ["paste", "enter"]);
}

#[gpui::test]
fn the_blocks_at_home_look_at_the_mouse(cx: &mut TestAppContext) {
    let (stage, cx) = door(cx);
    stage.update(cx, |stage, _| stage.home = true);
    let gaze = |cx: &mut VisualTestContext| {
        place("new call", cx);
        stage.read_with(cx, |stage, _| stage.gaze.map(|gaze| gaze.bounds().origin.x))
    };
    let look = |x: f32, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(point(px(x), px(300.)), None, Modifiers::default());
    };
    look(100., cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    stage.update(cx, |stage, _| (stage.gaze, stage.gazed) = (None, None));
    assert_eq!(gaze(cx), Some(px(100.)));
    look(700., cx);
    gaze(cx);
    std::thread::sleep(std::time::Duration::from_millis(30));
    let on_the_way = gaze(cx).unwrap();
    assert!(on_the_way > px(100.) && on_the_way < px(700.), "{on_the_way:?}");
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(gaze(cx), Some(px(700.)));
    assert!(stage.read_with(cx, |stage, _| stage.gazed.is_none()), "at rest, nothing is drawn");
    cx.update(|_, cx| cx.set_reduce_motion(true));
    assert_eq!(gaze(cx), None);
}

fn signs(id: &str, sign: call::Sign, stage: &Entity<Stage>, cx: &mut VisualTestContext) {
    happens(call::Event::Signed { id: id.into(), sign }, stage, cx);
}

/// Whose turn someone's tag says it is. None without a hand up.
fn turn(id: &str, stage: &Entity<Stage>, cx: &mut VisualTestContext) -> Option<Option<usize>> {
    stage.read_with(cx, |stage, _| {
        let tile = stage.tiles.iter().chain([&stage.me]).find(|tile| tile.id == id)?;
        stage.sign_of(tile).map(|(_, turn)| turn)
    })
}

#[gpui::test]
fn whoever_comes_again_is_answered_at_once(cx: &mut TestAppContext) {
    use call::Event;
    let (stage, cx) = call(false, cx);
    click("hand", cx);
    happens(Event::Asked("ana".into()), &stage, cx);
    signs("ana", call::Sign::Ask, &stage, cx);
    let waits = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| (stage.drawing.answered("ana"), stage.told.contains_key("ana")));
    assert_eq!(waits(cx), (true, true), "not twice in a row");
    happens(Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    assert_eq!(waits(cx), (false, false), "but again once she is back");
}

#[gpui::test]
fn hands_go_up_and_keep_their_place(cx: &mut TestAppContext) {
    use call::Sign::{Down, Up};
    let (stage, cx) = call(false, cx);
    happens(call::Event::ParticipantJoined { id: "ben".into(), name: "Ben".into(), host: false }, &stage, cx);
    happens(call::Event::Us("me".into()), &stage, cx);
    signs("ana", Up(7), &stage, cx);
    assert!(place_of("sign ana", cx).is_some() && place_of("sign ben", cx).is_none());
    assert_eq!(turn("ana", &stage, cx), Some(None), "alone it needs no number");
    signs("ben", Up(5), &stage, cx);
    assert_eq!((turn("ana", &stage, cx), turn("ben", &stage, cx)), (Some(Some(2)), Some(Some(1))), "whoever was first");

    let spots = |cx: &mut VisualTestContext| ["mic", "camera", "share", "chat", "leave"].map(|id| place(id, cx));
    let before = spots(cx);
    click("hand", cx);
    assert_eq!(turn("", &stage, cx), Some(Some(3)));
    assert!(stage.read_with(cx, |stage, _| stage.busy()), "our own isn't forgotten");
    assert_eq!(spots(cx), before, "the bar holds still");

    // Cut off and back, the others may have changed theirs. They don't answer us twice within a few
    // seconds, so until they would, their hands stay, also if our line is lost twice.
    stage.update(cx, |stage, _| stage.looking = None);
    assert!(stage.read_with(cx, |stage, _| stage.asked_hands.is_some()), "on the way in we ask at once");
    for _ in 0..2 {
        happens(call::Event::State(call::State::Reconnecting), &stage, cx);
        happens(call::Event::State(call::State::Connected), &stage, cx);
        assert_eq!(turn("ana", &stage, cx), Some(Some(2)));
    }
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert_eq!((turn("ana", &stage, cx), turn("", &stage, cx)), (None, Some(None)), "asked again");

    signs("ana", Up(7), &stage, cx);
    signs("ana", Down, &stage, cx);
    assert!(place_of("sign ana", cx).is_none());
    signs("ana", Up(7), &stage, cx);
    happens(call::Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    assert_eq!(turn("", &stage, cx), Some(None), "it left with them");
    signs("nobody", Up(7), &stage, cx);
    assert_eq!(stage.read_with(cx, |stage, _| stage.tiles.len()), 1);
}

#[gpui::test]
fn our_hand_goes_down_once_we_had_our_turn(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let now = Instant::now();
    stage.update(cx, |stage, _| {
        stage.toggle_hand();
        for _ in 0..29 {
            stage.tend(now, true);
            stage.tend(now, false);
        }
        assert!(stage.me.hand.is_some());
        assert!(stage.tend(now, true));
        assert!(stage.me.hand.is_none());
        stage.toggle_hand();
        stage.tend(now, true);
        assert!(stage.me.hand.is_some(), "it counts from the start again");
    });
}

#[gpui::test]
fn reactions_show_for_a_moment(cx: &mut TestAppContext) {
    use call::{React, Sign};
    let (stage, cx) = call(false, cx);
    let now = Instant::now();
    let shown = |stage: &Stage| stage.tiles[0].react.map(|(react, _)| react);
    stage.update(cx, |stage, _| {
        let at = |ms| now + Duration::from_millis(ms);
        stage.signed("ana".into(), Sign::React(React::Heart), now);
        stage.signed("ana".into(), Sign::React(React::Yes), at(500));
        assert_eq!(shown(stage), Some(React::Heart), "not so fast");
        stage.signed("ana".into(), Sign::React(React::Yes), at(1000));
        assert_eq!(shown(stage), Some(React::Yes));
        assert!(!stage.tend(at(4900), false) && stage.tend(at(5000), false));
        assert_eq!(shown(stage), None);
    });
    let leave = place("leave", cx);
    click("react", cx);
    assert_eq!(place("leave", cx), leave);
    click("react heart", cx);
    assert!(stage.read_with(cx, |stage, _| stage.me.react.is_some() && !stage.reacting));
    assert!(place_of("sign ", cx).is_some());
}

#[gpui::test]
fn the_whole_bar_fits_the_smallest_window(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    happens(call::Event::ParticipantJoined { id: "ben".into(), name: "Ben".into(), host: false }, &stage, cx);
    stage.update(cx, |stage, _| {
        stage.invite = Some(Link::fresh("localhost:1"));
        stage.toggle_mic();
    });
    happens(call::Event::Told { id: "ben".into(), phrase: call::Phrase { text: "hello there".into(), ..Default::default() } }, &stage, cx);
    for sharing in [false, true] {
        happens(call::Event::Sharing(sharing), &stage, cx);
        for width in (720..1300).step_by(20) {
            cx.simulate_resize(size(px(width as f32), px(600.)));
            place("leave", cx);
            let (mic, leave) = (cx.debug_bounds("mic").unwrap(), cx.debug_bounds("leave").unwrap());
            assert_eq!((mic.left(), leave.right()), (px(8.), px(width as f32 - 8.)), "{width} {sharing}");
        }
    }
}

#[gpui::test]
fn whoever_wants_to_talk_has_a_tile(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    for i in 1..=12 {
        happens(call::Event::ParticipantJoined { id: i.to_string(), name: i.to_string(), host: false }, &stage, cx);
    }
    signs("12", call::Sign::Up(1), &stage, cx);
    for i in 1..=11 {
        happens(call::Event::Voice { id: i.to_string(), step: TALKING }, &stage, cx);
        let first = stage.read_with(cx, |stage, _| stage.tiles[..stage.shown()].iter().any(|tile| tile.id == "12"));
        assert!(first, "after {i} talked");
    }
}

#[gpui::test]
fn a_call_goes_into_a_calendar(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let mut link = Link::fresh("localhost:1");
    link.secret = None;
    let whole = link.web();
    stage.update(cx, |stage, _| stage.invite = Some(link));
    click("invite", cx);
    click("calendar", cx);
    let opened = cx.opened_url().unwrap();
    let file = opened.strip_prefix("file://").unwrap();
    assert!(std::fs::read_to_string(file).unwrap().contains(&format!("\r\nLOCATION:{whole}\r\n")));
    assert!(stage.read_with(cx, |stage, _| !stage.inviting && stage.in_call()));
}

/// A window nobody can see takes no video, and takes it again once it shows.
#[gpui::test]
fn a_covered_window_takes_no_video(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| stage.tiles[0].track = Some("camera".into()));
    cx.simulate_visibility_change(gpui::WindowVisibility::Hidden);
    assert_eq!(stage.read_with(cx, |stage, _| stage.tiles[0].view), call::View::Off);
    cx.simulate_visibility_change(gpui::WindowVisibility::Visible);
    assert_eq!(stage.read_with(cx, |stage, _| stage.tiles[0].view), call::View::Whole);
}


#[gpui::test]
fn a_silent_guest_appears_in_bubbles_without_a_video_track(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| { stage.folded = true; stage.away = true; });
    happens(call::Event::ParticipantJoined { id: "quiet".into(), name: "Quiet".into(), host: false }, &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.bubbled.iter().any(|id| id == "quiet")));
}

#[gpui::test]
fn bubble_controls_do_not_restore_the_main_window(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| { stage.folded = true; stage.away = true; });
    let (_, popup) = cx.add_window_view(|_, _| bubbles::Bubbles { stage: stage.clone() });
    // The previous press may have ended outside the popup.
    stage.update(popup, |stage, _| stage.pressed = Some(point(px(2.), px(2.))));
    click("small camera", popup);
    assert_eq!(stage.read_with(popup, |stage, _| stage.camera), Device::Off);
    assert_eq!(stage.read_with(popup, |stage, _| stage.pressed), None);
    click("small mic", popup);
    assert_eq!(stage.read_with(popup, |stage, _| stage.mic), Device::Off);
    assert_eq!(stage.read_with(popup, |stage, _| stage.pressed), None);
    assert!(stage.read_with(popup, |stage, _| stage.folded));
}

#[gpui::test]
fn an_occluded_bubble_takes_no_video(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| {
        stage.folded = true;
        stage.away = true;
        stage.tiles[0].track = Some("camera".into());
        stage.watch();
    });
    let (_, popup) = cx.add_window_view(|window, cx| {
        stage.update(cx, |stage, _| stage.bubbles = Some(window.window_handle()));
        bubbles::follow_visibility(&stage, window);
        bubbles::Bubbles { stage: stage.clone() }
    });
    assert_eq!(stage.read_with(popup, |stage, _| stage.tiles[0].view), call::View::Small);
    popup.simulate_visibility_change(gpui::WindowVisibility::Hidden);
    assert_eq!(stage.read_with(popup, |stage, _| stage.tiles[0].view), call::View::Off);
    popup.simulate_visibility_change(gpui::WindowVisibility::Visible);
    assert_eq!(stage.read_with(popup, |stage, _| stage.tiles[0].view), call::View::Small);
    stage.update(popup, |stage, _| stage.bubbles = None);
    popup.simulate_visibility_change(gpui::WindowVisibility::Hidden);
    assert_eq!(stage.read_with(popup, |stage, _| stage.tiles[0].view), call::View::Small,
        "a closing popup must not change the current window's video");
}

#[gpui::test]
fn a_pinned_bubble_survives_switching_to_one_picture(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    for id in ["ben", "cara", "dan"] {
        happens(call::Event::ParticipantJoined { id: id.into(), name: id.into(), host: false }, &stage, cx);
    }
    stage.update(cx, |stage, _| { stage.folded = true; stage.away = true; });
    let (_, popup) = cx.add_window_view(|_, _| bubbles::Bubbles { stage: stage.clone() });
    click("bubbles expanded", popup);
    assert_eq!(stage.read_with(popup, |stage, _| stage.bubbled.len()), 4);
    click("pin bubble dan", popup);
    click("bubbles compact", popup);
    assert_eq!(stage.read_with(popup, |stage, _| stage.bubbled.clone()), vec!["dan".to_owned()]);
    assert_eq!(stage.read_with(popup, |stage, _| stage.bubble_pin.clone()), Some("dan".to_owned()));
    click("pin bubble dan", popup);
    assert!(stage.read_with(popup, |stage, _| stage.bubble_pin.is_none()));
    click("bubbles comfortable", popup);
    assert_eq!(stage.read_with(popup, |stage, _| stage.bubbled.len()), 2);
    assert!(stage.read_with(popup, |stage, _| stage.folded));
}

/// Someone's recording, with who said yes to it.
fn rec(by: &str, at: call::At, yes: &[&str]) -> call::Event {
    let keep = call::Keep { chat: true, ..Default::default() };
    let yes = yes.iter().map(|id| id.to_string()).collect();
    call::Event::Recording(Some(call::Rec { by: by.into(), n: 1, keep, at, ms: 0, yes, turn: 0 }))
}

/// Lets the question come or go.
fn slid(cx: &mut VisualTestContext) {
    place("chat", cx);
    std::thread::sleep(FADE_IN * 2);
    place("chat", cx);
}

#[gpui::test]
fn recording_asks_and_the_call_makes_room(cx: &mut TestAppContext) {
    use call::{At, Event};
    let (stage, cx) = call(false, cx);
    happens(Event::Us("us".into()), &stage, cx);
    assert!(place_of("record", cx).is_none(), "only the host can");
    let room = |cx: &mut VisualTestContext| {
        slid(cx);
        stage.read_with(cx, |stage, _| stage.room.0.height)
    };
    let before = room(cx);
    happens(rec("ana", At::Asking, &["ana"]), &stage, cx);
    assert!(room(cx) < before - px(80.));
    assert!(place_of("recording", cx).is_none(), "nothing runs yet");
    place("say yes", cx);
    click("say no", cx);
    assert_eq!(room(cx), before, "it isn't asked twice");
    happens(Event::Recording(None), &stage, cx);
    happens(rec("ana", At::On, &["ana", "us"]), &stage, cx);
    assert_eq!(room(cx), before);
    click("recording", cx);
    click("take back", cx);
    assert!(place_of("take back", cx).is_none());
}

#[gpui::test]
fn a_recorded_call_ends_with_its_folder(cx: &mut TestAppContext) {
    use call::{At, Event, Reason, State};
    for recorded in [true, false] {
        let mut cx = cx.clone();
        let (stage, cx) = call(false, &mut cx);
        happens(Event::Us("us".into()), &stage, cx);
        if recorded {
            stage.update(cx, |stage, _| stage.tape.folder = Some(crate::folder::Folder::new("Piano lessons", Default::default())));
            happens(rec("us", At::On, &["us", "ana"]), &stage, cx);
            happens(Event::Recorded { ms: 5000, trouble: None }, &stage, cx);
        }
        happens(Event::State(State::Ended(Reason::HungUp)), &stage, cx);
        place("home", cx);
        assert_eq!(place_of("kept", cx).is_some(), recorded);
        if recorded {
            cx.simulate_resize(size(px(720.), px(480.)));
            stage.update(cx, |stage, _| stage.theme = theme::Style { text: Some(15.), ..Default::default() }.theme());
            for button in ["open folder", "export", "delete", "again", "home"] {
                place(button, cx);
                let at = cx.debug_bounds(button).unwrap();
                assert!(at.top() >= px(36.) && at.right() <= px(720.) && at.bottom() <= px(480.), "{button} {at:?}");
            }
        }
    }
}

#[gpui::test]
fn another_link_lets_a_recording_end_first(cx: &mut TestAppContext) {
    use call::{At, Event, Reason, State};
    let (stage, cx) = call(false, cx);
    happens(Event::Us("us".into()), &stage, cx);
    stage.update(cx, |stage, _| stage.tape.folder = Some(crate::folder::Folder::new("Piano lessons", Default::default())));
    happens(rec("us", At::On, &["us", "ana"]), &stage, cx);
    let other = Link::fresh("localhost:1");
    stage.update_in(cx, |stage, window, cx| stage.visit(&other.web(), window, cx));
    cx.simulate_prompt_answer("Leave");
    cx.run_until_parked();
    assert!(stage.read_with(cx, |stage, _| stage.tape.folder.is_some()), "still being written");
    happens(Event::Recorded { ms: 5000, trouble: None }, &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.tape.folder.is_none() && stage.tape.done.len() == 1), "it is whole");
    happens(Event::State(State::Ended(Reason::HungUp)), &stage, cx);
    cx.run_until_parked();
    assert!(stage.read_with(cx, |stage, _| stage.invite.as_ref().is_some_and(|link| link.same(&other))));
}

#[gpui::test]
fn bubbles_ask_and_say_that_it_records(cx: &mut TestAppContext) {
    use call::{At, Event};
    let (stage, cx) = call(false, cx);
    happens(Event::Us("us".into()), &stage, cx);
    stage.update(cx, |stage, _| { stage.folded = true; stage.away = true; });
    let (_, popup) = cx.add_window_view(|_, _| bubbles::Bubbles { stage: stage.clone() });
    for (at, yes, asks) in [(At::Asking, &["ana"][..], true), (At::On, &["us", "ana"], false)] {
        happens(rec("ana", at, yes), &stage, popup);
        assert_eq!(place_of("small question", popup).is_some(), asks);
    }
    assert_eq!(stage.read_with(popup, |stage, _| stage.dot_words()), Some("0:00".into()));
}

#[gpui::test]
fn whoever_records_sees_who_it_waits_for(cx: &mut TestAppContext) {
    use call::{At, Event};
    let (stage, cx) = call(false, cx);
    stage.update(cx, |stage, _| stage.invite = Some(Link::fresh("localhost:1")));
    happens(Event::Us("us".into()), &stage, cx);
    click("record", cx);
    click("keep words", cx);
    assert!(stage.read_with(cx, |stage, _| stage.kept().film_words));
    click("ask", cx);
    assert!(place_of("ask", cx).is_none());
    happens(rec("us", At::Asking, &["us"]), &stage, cx);
    slid(cx);
    place("stop asking", cx);
    happens(rec("us", At::On, &["us", "ana"]), &stage, cx);
    slid(cx);
    assert!(place_of("stop asking", cx).is_none());
    happens(Event::Recording(None), &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.failed.is_some()), "it wasn't us who ended it");
    happens(rec("us", At::On, &["us", "ana"]), &stage, cx);
    stage.update(cx, |stage, _| stage.failed = None);
    click("record", cx);
    happens(Event::Recording(None), &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.failed.is_none()));
}

/// Stand-in for a subscribed video stream that has no more pictures. Its
/// reader should be released without ever resolving the pending future.
struct PendingVideo(Arc<AtomicU64>);
impl Drop for PendingVideo {
    fn drop(&mut self) {
        self.0.fetch_add(1, Relaxed);
    }
}

fn pending_video(stage: &Entity<Stage>, cx: &mut VisualTestContext,
                 participant: &str, track: &str, screen: bool, dropped: &Arc<AtomicU64>) {
    let sink = PendingVideo(dropped.clone());
    stage.update(cx, |stage, cx| {
        stage.attach_video(participant, track, screen, "", cx);
        let task = cx.spawn(async move |_, _| {
            std::future::pending::<()>().await;
            drop(sink);
        });
        stage.videos.insert(track.into(), task);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn unsubscribe_releases_a_reader_without_waiting_for_another_frame(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let dropped = Arc::new(AtomicU64::new(0));
    for index in 0..32 {
        let track = format!("camera-{index}");
        pending_video(&stage, cx, "ana", &track, false, &dropped);
        assert_eq!(dropped.load(Relaxed), index);
        happens(call::Event::VideoRemoved { participant: "ana".into(), track }, &stage, cx);
        cx.run_until_parked();
        assert_eq!(dropped.load(Relaxed), index + 1);
        assert!(stage.read_with(cx, |stage, _| stage.videos.is_empty()));
    }
}

#[gpui::test]
fn replacement_and_departure_cancel_only_the_right_video_readers(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let dropped = Arc::new(AtomicU64::new(0));
    pending_video(&stage, cx, "ana", "camera-a", false, &dropped);
    pending_video(&stage, cx, "ana", "camera-b", false, &dropped);
    assert_eq!(dropped.load(Relaxed), 1);
    happens(call::Event::VideoRemoved { participant: "ana".into(), track: "camera-a".into() }, &stage, cx);
    assert!(stage.read_with(cx, |stage, _| stage.videos.contains_key("camera-b")));
    assert_eq!(dropped.load(Relaxed), 1);

    // A duplicate subscribe for the same screen SID replaces its reader,
    // not the visible screen tile or another participant's reader.
    pending_video(&stage, cx, "ana", "screen-a", true, &dropped);
    pending_video(&stage, cx, "ana", "screen-a", true, &dropped);
    assert_eq!(dropped.load(Relaxed), 2);
    assert_eq!(stage.read_with(cx, |stage, _| stage.shares.len()), 1);
    pending_video(&stage, cx, "ben", "camera-c", false, &dropped);
    happens(call::Event::ParticipantLeft { id: "ana".into() }, &stage, cx);
    cx.run_until_parked();
    assert_eq!(dropped.load(Relaxed), 4);
    assert!(stage.read_with(cx, |stage, _| stage.videos.len() == 1 && stage.videos.contains_key("camera-c")));
    assert!(stage.read_with(cx, |stage, _| stage.shares.is_empty()));
}

#[gpui::test]
fn ending_call_releases_all_pending_video_readers(cx: &mut TestAppContext) {
    let (stage, cx) = call(false, cx);
    let dropped = Arc::new(AtomicU64::new(0));
    pending_video(&stage, cx, "ana", "camera-a", false, &dropped);
    pending_video(&stage, cx, "ana", "screen-a", true, &dropped);
    happens(call::Event::State(call::State::Ended(call::Reason::HungUp)), &stage, cx);
    cx.run_until_parked();
    assert_eq!(dropped.load(Relaxed), 2);
    assert!(stage.read_with(cx, |stage, _| stage.videos.is_empty()));
}

/// Picks up what is at `from` and lets go of it at `to`.
fn carry(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    let (left, none) = (MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_down(from, left, none);
    cx.simulate_mouse_move(from + point(px(6.), px(0.)), left, none);
    cx.simulate_mouse_move(to, left, none);
    cx.simulate_mouse_up(to, left, none);
}

#[gpui::test]
fn the_bar_is_in_the_order_you_put_it(cx: &mut TestAppContext) {
    use bar::Item::*;
    let (stage, cx) = call(false, cx);
    // Or they'd still be on their way.
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let order = |cx: &mut VisualTestContext| stage.read_with(cx, |stage, _| stage.bar.clone());
    let (mic, camera, chat, leave) = (place("mic", cx), place("camera", cx), place("chat", cx), place("leave", cx));
    carry(chat, mic - point(px(30.), px(0.)), cx);
    assert_eq!(order(cx)[0], [Chat, Mic, Camera]);
    assert!(place("chat", cx).x < place("mic", cx).x && place("mic", cx).x < camera.x);
    assert!(stage.read_with(cx, |stage, _| stage.carry.is_none() && !stage.chat.open && stage.mic == Device::On), "it wasn't a click");
    assert_eq!(bar::read(stage.read_with(cx, |stage, _| stage.kept().bar)), order(cx));
    click("chat", cx);
    assert!(stage.read_with(cx, |stage, _| stage.chat.open), "it still does what it did");
    click("chat", cx);
    // A hand that slips a little still clicks.
    let (left, none) = (MouseButton::Left, Modifiers::default());
    let mic = place("mic", cx);
    cx.simulate_mouse_down(mic, left, none);
    cx.simulate_mouse_move(mic + point(px(4.), px(0.)), left, none);
    cx.simulate_mouse_up(mic + point(px(4.), px(0.)), left, none);
    assert!(stage.read_with(cx, |stage, _| stage.mic == Device::Off));
    // Past the end, out of the window, and off the bar.
    let was = order(cx);
    carry(leave, mic, cx);
    assert!(order(cx)[0].contains(&Leave));
    let from = place("leave", cx);
    carry(from, point(px(5000.), leave.y), cx);
    assert_eq!(order(cx), was);
    carry(leave, mic - point(px(0.), px(200.)), cx);
    assert_eq!(order(cx), was);
    // Escape puts it back, and letting go after that does nothing.
    let from = place("leave", cx);
    cx.simulate_mouse_down(from, left, none);
    cx.simulate_mouse_move(mic, left, none);
    assert!(order(cx)[0].contains(&Leave));
    cx.simulate_keystrokes("escape");
    assert_eq!(order(cx), was);
    cx.simulate_mouse_move(mic + point(px(9.), px(0.)), left, none);
    cx.simulate_mouse_up(mic, left, none);
    assert_eq!((order(cx), stage.read_with(cx, |stage, _| stage.mic == Device::Off)), (was, true));
    let at = place("chat", cx) + point(px(60.), px(0.));
    cx.simulate_mouse_down(at, MouseButton::Right, none);
    click("reset bar", cx);
    assert_eq!(order(cx), bar::usual());
    // A right click on a button takes that one out, and it comes back to where it usually is.
    let right = |id: &'static str, cx: &mut VisualTestContext| {
        let at = place(id, cx);
        cx.simulate_mouse_down(at, MouseButton::Right, none);
    };
    right("hand", cx);
    click("take out", cx);
    assert!(place_of("hand", cx).is_none() && order(cx)[bar::SHELF] == [Hand]);
    assert_eq!(bar::read(stage.read_with(cx, |stage, _| stage.kept().bar)), order(cx));
    stage.update(cx, |stage, cx| { stage.toggle_hand(); cx.notify() });
    assert!(place_of("hand", cx).is_some(), "while it is up there has to be a way to take it down");
    stage.update(cx, |stage, cx| { stage.toggle_hand(); cx.notify() });
    assert!(place_of("hand", cx).is_none());
    right("chat", cx);
    click("take out", cx);
    assert!(place_of("chat", cx).is_none());
    stage.update(cx, |stage, cx| { stage.chat.unread = 1; cx.notify() });
    assert!(place_of("chat", cx).is_some(), "someone wrote");
    stage.update(cx, |stage, cx| { stage.chat.unread = 0; cx.notify() });
    right("mic", cx);
    assert!(place_of("take out", cx).is_none(), "a call needs that one");
    click("back chat", cx);
    right("mic", cx);
    click("back hand", cx);
    assert_eq!(order(cx), bar::usual());
    // No words, also where there is room for them.
    cx.simulate_resize(size(px(1300.), px(600.)));
    place("share", cx);
    let wide = cx.debug_bounds("share").unwrap().size.width;
    right("mic", cx);
    click("bare bar", cx);
    place("share", cx);
    assert!(cx.debug_bounds("share").unwrap().size.width < wide && stage.read_with(cx, |stage, _| stage.kept().bare));
    right("mic", cx);
    click("top bar", cx);
    assert!(place("mic", cx).y < px(100.) && stage.read_with(cx, |stage, _| stage.kept().style.top));
    right("mic", cx);
    click("reset bar", cx);
    assert!(place("mic", cx).y > px(500.) && !stage.read_with(cx, |stage, _| stage.bare));
}
