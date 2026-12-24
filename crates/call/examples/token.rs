// Prints a token for the local dev server (keys devkey / secret).
// Usage: cargo run -p call --example token -- <identity> [room] [host]
use livekit_api::access_token::{AccessToken, VideoGrants};

fn main() {
    let mut args = std::env::args().skip(1);
    let identity = args.next().expect("usage: token <identity> [room]");
    let room = args.next().unwrap_or_else(|| "spike".into());

    let token = AccessToken::with_api_key("devkey", "secret")
        .with_identity(&identity)
        .with_attributes(args.next().map(|host| (host, "1".to_string())))
        .with_grants(VideoGrants {
            room_join: true,
            room,
            ..Default::default()
        })
        .to_jwt()
        .unwrap();
    println!("{token}");
}
