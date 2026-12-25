# What is Aerogel?

The world's fastest and lightest video call platform. Open it and you're in: no account, no install for your guests, and nobody can listen in, not even the server.

- Calls that stay out of the way: the window folds into small floating bubbles when you switch apps
- Guests by link: anyone joins from Safari or Chrome, no install
- See how many people are in a call before you join it
- Start a call from the browser too, and lock it or remove people as its host
- A link of your own that stays the same, so people can keep it, until you get a new one
- Whoever is talking is what you see, and everyone at once is one button away (in the app)
- Speaking shown in type: the speaker's name gets heavier as they talk, instead of a ring around their face
- Blur or change what's behind you, with macOS's own effects (in the app, on Macs that have them)
- Get back to the last few calls you were in, and see how many people are there now; the list stays on your device
- Share a screen or a window, sharp enough to read, with a small bar over your other apps to mute, change it or stop, and draw on it together: pen, highlighter, arrows and boxes that fade by themselves, or stay until you clear them
- Raise a hand, and everyone sees who was first; it goes down once you've had your turn. Or react: a thumb, a heart, a laugh
- Put a call in your calendar. The event holds the whole link, so whoever can see it can join
- Chat that lasts as long as the call, with LaTeX
- What people say as text, next to whoever said it. Each Mac writes down only its own microphone, without sending the sound anywhere, and only if you turn it on. The last two minutes can be read again; nothing is saved, unless everyone says yes to a recording that keeps it (in the app, on macOS 26 and Apple silicon; guests in a browser can read along)
- When someone is waiting at your link, they show at the edge of your screen
- Whoever starts a call can lock it, remove people, say who may share a screen, and make someone a co-host
- Spaces: calls that come back, each with its own link and a time for your calendar. People can wait there until you let them in
- Share what a window or a tab sounds like too, or pause what others see of your screen
- Original sound, for music
- Record a call to a folder on the host's Mac, once everyone in it has said yes. It pauses when someone new comes in, and one no ends it. What it saves are ordinary files: whoever can open that folder can play them
- Four color themes to pick from, or bring your own: colors live in a config file, reloaded the moment you save
- Made for bad wifi too: when someone's sound has gaps it waits a little longer for what got lost, and it says so when the weak connection is yours
- Fast by design: it only receives the people it has room to show, and small pictures for the bubbles

It leaves out whiteboards, and recording anyone who hasn't said yes.

On an M5 MacBook the window is on screen 0.20 seconds after you open the app (FaceTime takes 0.50 and Zoom 2.12; `scripts/bench.swift` measures them all), and a call on a local server connects about 0.35 seconds after you press join.

Under the hood: a Rust client built on GPUI, media through LiveKit, and a small SvelteKit site for guests. Licensed under GPL-3.0.

## What the server can see

Audio, video, shared screens, drawings, chat, raised hands, reactions and what is said as text are encrypted between the people in a call. The key is in the part of the link after `#`, which browsers and the app never send.

| Who | Sees and hears the call | Knows anyway |
| --- | --- | --- |
| Anyone with the whole link | yes | everything |
| Anyone with the part before `#`, like a chat app making a preview | no | how many people are in the call, and whether it's locked. By joining, also who is in it, but then everyone sees them there |
| Whoever runs the server | no | who is in which call and when, names, addresses, who is talking, muted or sharing, and when someone writes, draws, raises a hand, reacts, has a sentence written down or is asked about a recording, and while one is made, that it is. Also how often the app looks whether someone is at your link |
| Someone watching the network | no | that there is a call, and how big it is |

A few limits. A guest in a browser trusts the site to send an honest page, since that page holds the key; the app doesn't have that problem. And removing someone keeps them out while the call is locked, but doesn't change its key: once you unlock it, they can come back as someone new. Your own link stays the same from call to call, so anyone who ever had it can come by; get a new one if it got around. A link that lasts also lets whoever runs the server see which calls were in the same room.

And everyone in a call has the same key, so nothing sent with it proves who sent it. Whoever runs the server can't read or make up a message, but could send an old one again or say it came from someone else in the call.

To run your own server, see [deploy](deploy/README.md).

## Development

```bash
docker run --rm -p 127.0.0.1:7880:7880 -p 127.0.0.1:7881:7881 -p 127.0.0.1:7882:7882/udp -v "$PWD/dev/livekit.yaml:/livekit.yaml" livekit/livekit-server --dev --config /livekit.yaml --bind 0.0.0.0
```

`web` is the page guests join from. It also lets the app into calls, so it has to be running:

```bash
cd web && cp .env.example .env && pnpm install && pnpm dev
```

The app is built on [GPUI](https://github.com/zed-industries/gpui) with [two small changes](https://github.com/TheSecondComing123/gpui/tree/aerogel), which cargo gets by itself.

```bash
cargo run -p aerogel
```

To join from a phone on the same Wi-Fi, keep those running and start this too. It prints a code to scan. The phone will warn about the address, since nobody but this Mac vouches for it.

```bash
scripts/wifi.sh
```

The tests are `cargo test`, `pnpm test`, and with both servers running, `pnpm test:calls`: guests in Chrome doing what people do in a call.

`scripts/install.sh` builds the app and puts it in Applications. `scripts/bundle.sh` only makes `dist/Aerogel.app`, and `scripts/release.sh` a disk image to give to others.
