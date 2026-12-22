//! Joins a call without a window and prints one line per event, for scripted tests.
//!
//! AEROGEL_TOKEN=... cargo run -p call --example headless
//! AEROGEL_NO_AUDIO=1 opens no audio device, so remote audio isn't played.
//! AEROGEL_LEAVE_AFTER=<seconds> leaves the call after that long.

fn main() {
    let url = std::env::var("AEROGEL_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let token = std::env::var("AEROGEL_TOKEN").expect("set AEROGEL_TOKEN");
    let key = std::env::var("AEROGEL_KEY").ok();
    let (call, mut events) = call::join(call::Join {
        url,
        token,
        key,
        mic: true,
        camera: true,
    });
    if let Ok(seconds) = std::env::var("AEROGEL_LEAVE_AFTER") {
        let seconds = seconds.parse().expect("AEROGEL_LEAVE_AFTER in seconds");
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
            call.leave();
            // Keep the call alive until the leave is handled; dropping it would also leave.
            std::thread::park();
        });
    }
    while let Some(event) = events.blocking_recv() {
        match event {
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
            call::Event::ParticipantJoined { id, name } => println!("joined {id} {name:?}"),
            call::Event::Voice { id, step } => {
                let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
                println!("{now} voice {id} step {step}")
            }
            call::Event::MicUnavailable => println!("mic unavailable"),
            call::Event::CameraUnavailable => println!("camera unavailable"),
            call::Event::ParticipantLeft { id } => println!("left {id}"),
            call::Event::Muted { id, mic, camera } => {
                println!("muted {id} mic {mic} camera {camera}")
            }
        }
    }
}
