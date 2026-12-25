//! Joins a call without a window and prints one line per event, for scripted tests.
//!
//! AEROGEL_TOKEN=... cargo run -p call --example headless
//! AEROGEL_NO_AUDIO=1 opens no audio device, so remote audio isn't played.
//! AEROGEL_LIST_DEVICES=1 prints the microphones and cameras.
//! AEROGEL_RECORD=<file.mp4> asks to record into it.
//! AEROGEL_LEAVE_AFTER=<seconds> leaves the call after that long.

fn main() {
    let url = std::env::var("AEROGEL_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let token = std::env::var("AEROGEL_TOKEN").expect("set AEROGEL_TOKEN");
    let key = std::env::var("AEROGEL_KEY").ok();
    let (call, mut events) = call::join(call::Join {
        idle: false,
        entry: Some(call::Entry { door: call::Door::Token { url, token }, key }),
        mic: true,
        camera: true,
        mic_device: None,
        speaker_device: None,
        camera_device: None,
        original: false,
    });
    let call = std::sync::Arc::new(call);
    if std::env::var_os("AEROGEL_LIST_DEVICES").is_some() {
        call.list_devices();
    }
    if let Ok(seconds) = std::env::var("AEROGEL_LEAVE_AFTER") {
        let seconds = seconds.parse().expect("AEROGEL_LEAVE_AFTER in seconds");
        let call = call.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
            call.leave();
        });
    }
    while let Some(event) = events.blocking_recv() {
        match event {
            call::Event::Us(_) if let Some(file) = std::env::var_os("AEROGEL_RECORD") => {
                let keep = call::Keep { chat: true, ..Default::default() };
                call.record(keep, move || Ok(file.into()));
            }
            call::Event::State(state) => {
                println!("state {state:?}");
                if matches!(state, call::State::Ended(_)) {
                    return;
                }
            }
            call::Event::VideoAdded {
                participant, track, ..
            } => println!("video added {participant} {track}"),
            call::Event::VideoRemoved { participant, track } => {
                println!("video removed {participant} {track}")
            }
            call::Event::Cohost { id, on } => println!("cohost {id} {on}"),
            call::Event::ParticipantJoined { id, name, host } => println!("joined {id} {name:?} host {host}"),
            call::Event::Voice { id, step } => {
                let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
                println!("{now} voice {id} step {step}")
            }
            call::Event::Devices { mics, cameras, .. } => {
                for device in mics.iter().chain(&cameras) {
                    println!("device {:?} {} used {}", device.name, device.id, device.used);
                }
            }
            call::Event::OwnVoice { step } => {
                let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
                println!("{now} own voice step {step}")
            }
            call::Event::Sharing(sharing) => println!("sharing {sharing}"),
            call::Event::Said { id, text } => println!("said {id:?} {text:?}"),
            call::Event::Signed { id, sign } => println!("signed {id} {sign:?}"),
            call::Event::Told { id, phrase } => println!("told {id} {phrase:?}"),
            call::Event::Drawn(mark) => println!("drawn {mark:?}"),
            call::Event::Cut { by, on, cut } => println!("cut {by} {on:?} {cut:?}"),
            call::Event::Asked(by) => println!("asked {by}"),
            call::Event::Us(id) => println!("us {id}"),
            call::Event::Unsaid(text) => println!("unsaid {text:?}"),
            call::Event::FileOffered { .. } | call::Event::FileReceived { .. }
            | call::Event::FileTransferFailed { .. } | call::Event::FileExpired { .. } => {},
            call::Event::Crowd { crowd, .. } => println!("{crowd:?}"),
            call::Event::Recording(rec) => println!("recording {rec:?}"),
            call::Event::Recorded { ms, trouble } => println!("recorded {ms} ms {trouble:?}"),
            call::Event::Shut(shut) => println!("shut {shut}"),
            call::Event::ShareSound(on) => println!("share sound {on}"),
            call::Event::Show(who) => println!("show {who}"),
            call::Event::Held(held) => println!("held {held}"),
            call::Event::Queue(queue) => println!("queue {queue:?}"),
            call::Event::Failed(what) => println!("failed {what}"),
            call::Event::Locked { id, lock } => println!("locked {id} {lock:?}"),
            call::Event::Weak(weak) => println!("weak {weak}"),
            call::Event::MicUnavailable => println!("mic unavailable"),
            call::Event::CameraUnavailable => println!("camera unavailable"),
            call::Event::ParticipantLeft { id } => println!("left {id}"),
            call::Event::Muted { id, mic, camera } => {
                println!("muted {id} mic {mic} camera {camera}")
            }
        }
    }
}
