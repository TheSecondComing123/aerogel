# What is Aerogel?

Aerogel is a native Mac video call app that gets out of your way. It opens instantly, stays light on battery, and keeps the screen on faces instead of features.

Zoom grew into a suite of chat, whiteboards and AI summaries, and the call itself got buried. Aerogel does the call, and only the call, very well.

- Calls that stay out of the way: the window collapses to small floating bubbles when you switch apps
- Guests by link: anyone joins from Safari or Chrome, no install
- Speaking shown in type: the speaker's name gets heavier as they talk, instead of a ring around their face
- Bring your own theme: colors live in a config file, reloaded the moment you save
- Fast by design: it only receives the video you can actually see, at the size you see it

It leaves out chat, whiteboards, recording and AI.

Under the hood: a Rust client built on GPUI, media through LiveKit, an Elixir Phoenix backend, and end-to-end encryption. It is an open-source portfolio project, currently in planning.

Licensed under GPL-3.0.

## Development

```bash
docker run --rm -p 7880:7880 -p 7881:7881 -p 7882:7882/udp -v "$PWD/dev/livekit.yaml:/livekit.yaml" livekit/livekit-server --dev --config /livekit.yaml --bind 0.0.0.0
```

`web` is the page guests join from. It also lets the app into calls, so it has to be running:

```bash
cd web && cp .env.example .env && pnpm install && pnpm dev
```

```bash
cargo run -p aerogel
```
