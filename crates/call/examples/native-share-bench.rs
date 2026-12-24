//! Synthetic publisher for the remote-screen benchmark. Never opens real devices.
//! Commands on stdin: start, switch, stop, leave.
#[cfg(not(feature = "fake-camera"))]
fn main() {
    panic!("build with --features fake-camera");
}

#[cfg(feature = "fake-camera")]
fn main() {
    use std::io::{BufRead, Write};

    for (name, value) in [
        ("AEROGEL_FAKE_SHARE", "scroll"),
        ("AEROGEL_NO_AUDIO", "1"),
        ("AEROGEL_NO_CAMERA", "1"),
    ] {
        assert_eq!(std::env::var(name).as_deref().ok(), Some(value), "{name} must be {value}");
    }
    assert!(std::env::var_os("AEROGEL_FAKE_MIC").is_none());
    let url = std::env::var("AEROGEL_URL").expect("local SFU URL");
    assert_eq!(url, "ws://127.0.0.1:7880", "local development SFU only");
    let key = std::env::var("AEROGEL_KEY").expect("encrypted synthetic call");
    assert!(key.len() >= 22);
    let token = std::env::var("AEROGEL_TOKEN").expect("local token");

    let (call, mut events) = call::join(call::Join {
        idle: false,
        entry: Some(call::Entry {
            door: call::Door::Token { url, token },
            key: Some(key),
        }),
        mic: false,
        camera: false,
        mic_device: None,
        speaker_device: None,
        camera_device: None,
    });
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            match line.trim() {
                "start" => call.share(true),
                "switch" => call.share_other(),
                "stop" => call.share(false),
                "leave" => break,
                other => panic!("unknown command: {other}"),
            }
        }
        call.leave();
        // Keep Call alive until its leave is processed.
        std::thread::park();
    });

    while let Some(event) = events.blocking_recv() {
        match event {
            call::Event::State(call::State::Ended(reason)) => {
                println!("ended {reason:?}");
                std::io::stdout().flush().unwrap();
                assert!(matches!(reason, call::Reason::HungUp), "the call ended unexpectedly");
                return;
            }
            call::Event::State(state) => println!("state {state:?}"),
            call::Event::Sharing(value) => println!("sharing {value}"),
            _ => continue,
        }
        std::io::stdout().flush().unwrap();
    }
    panic!("call thread disappeared without an end event");
}
