//! Joins a call without a window and prints one line per event, for scripted tests.
//!
//! AEROGEL_TOKEN=... cargo run -p call --example headless

fn main() {
    let url = std::env::var("AEROGEL_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let token = std::env::var("AEROGEL_TOKEN").expect("set AEROGEL_TOKEN");
    let key = std::env::var("AEROGEL_KEY").ok();
    let mut events = call::join(url, token, key);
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
        }
    }
}
