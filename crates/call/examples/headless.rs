//! Joins a call without a window and prints one line per event, for scripted tests.
//!
//! AEROGEL_TOKEN=... cargo run -p call --example headless
//! AEROGEL_NO_AUDIO=1 opens no audio device, so remote audio isn't played.
//! AEROGEL_LIST_DEVICES=1 prints the microphones and cameras.
//! AEROGEL_RECORD=<file.mp4> asks to record into it.
//! AEROGEL_OFFER=<file> offers it to everyone once someone is there.
//! AEROGEL_FETCH=<folder> downloads every file offered into it.
//! AEROGEL_LEAVE_AFTER=<seconds> leaves the call after that long.
//! AEROGEL_CAMERA_OFF_AFTER=<seconds> turns the camera off after that long.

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
    if let Ok(seconds) = std::env::var("AEROGEL_CAMERA_OFF_AFTER") {
        let seconds = seconds.parse().expect("AEROGEL_CAMERA_OFF_AFTER in seconds");
        let call = call.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
            call.set_camera(false);
        });
    }
    let mut offering = std::env::var_os("AEROGEL_OFFER").map(std::path::PathBuf::from);
    let mut us = String::new();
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
            call::Event::ParticipantJoined { id, name, host } => {
                println!("joined {id} {name:?} host {host}");
                if let Some(file) = offering.take() {
                    // They only hear it once their own side is ready.
                    let call = call.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(3));
                        let name = file.file_name().unwrap().to_string_lossy().into_owned();
                        call.offer_file(name, "application/octet-stream".into(), std::fs::read(file).unwrap());
                    });
                }
            }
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
            call::Event::Paged { on, page } => println!("paged {on} {page}"),
            call::Event::Us(id) => {
                println!("us {id}");
                us = id;
            }
            call::Event::Unsaid(text) => println!("unsaid {text:?}"),
            call::Event::FileOffered { by, offer } => {
                println!("offered {by} {:?} {}", offer.name, offer.size);
                if by != us && std::env::var_os("AEROGEL_FETCH").is_some() {
                    call.request_file(by, offer.id);
                }
            }
            call::Event::FileReceived { id, data, .. } => {
                let folder = std::path::PathBuf::from(std::env::var_os("AEROGEL_FETCH").unwrap());
                println!("received {id} {}", data.len());
                std::fs::write(folder.join(id), data).unwrap();
            }
            call::Event::FileTransferFailed { id, message, .. } => println!("file failed {id} {message}"),
            call::Event::FileExpired { id, .. } => println!("file expired {id}"),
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
            call::Event::Away(away) => println!("paused {away:?}"),
            call::Event::Unheard => println!("talking while muted"),
            call::Event::Weak { id, weak } => println!("weak {} {weak}", id.as_deref().unwrap_or("us")),
            call::Event::MicUnavailable => println!("mic unavailable"),
            // As the app does.
            call::Event::CameraUnavailable => {
                println!("camera unavailable");
                call.set_camera(false);
            }
            call::Event::CameraFound => {
                println!("camera found");
                call.set_camera(true);
            }
            call::Event::ParticipantLeft { id } => println!("left {id}"),
            call::Event::Muted { id, mic, camera } => {
                println!("muted {id} mic {mic} camera {camera}")
            }
        }
    }
}
