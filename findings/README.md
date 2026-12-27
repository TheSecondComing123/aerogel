# Bug hunt, 26 December 2026

Everything here is about `2bb9ec7`. Nothing is fixed in this change.

Each bug has a receipt:

- **ran**: a script in [receipts](receipts) runs the repo's code, or a verbatim copy of the function where it can't run alone, and prints the wrong result. `receipts/run.sh` runs them all.
- **traced**: it needs GPUI, a real call or a real browser, so it was read from the click to the wrong result and not run. Every step is given with its line.

The web call receipts use the real `call.svelte.ts` and the real patched LiveKit tracks. The browser's devices and the room are fakes. No finding was reproduced in a live call.

45 bugs: 5 high, 17 medium, 15 low, 8 in scripts. Then 26 notes on code, tests and docs.

## High

**1. web: your camera turns back on after you left the call.** ran, `web-call/camera-after-leave.mjs`

- Unplug the camera in a call, leave, plug it back in on the "you left" page.
- `#stop()` never clears `#unplugged` ([call.svelte.ts:556](../web/src/lib/call.svelte.ts#L556), [1687](../web/src/lib/call.svelte.ts#L1687)), so `findDevices` unmutes the old track. `camera` is already undefined, so nothing shows it or can stop it, not even `close()`.

```
left, stage: you left | live: []
camera plugged in after leaving, live: [ 'video:cam1' ] | call.camera = undefined | stage: you left
after close() (link changed), live: [ 'video:cam1' ]
```

- Fix: `this.#unplugged.clear()` in `#stop()`. The microphone goes the same way, but only the camera was run.

**2. web: a paused screen share goes live again after a full reconnect.** ran, `web-call/pause-reconnect.mjs`

- Share, pause, then lose the connection long enough for a full reconnect.
- The still picture is put in with `sender.replaceTrack` ([call.svelte.ts:763](../web/src/lib/call.svelte.ts#L763)), which the SDK doesn't know of. Its `republishAllTracks` publishes the real screen again, and `#look` sees no share for a moment and calls `#goOn()` ([1620](../web/src/lib/call.svelte.ts#L1620)).

```
paused: sharePaused = true | others get: STILL-PICTURE
after reconnect: sharing = true sharePaused = false | others get: SCREEN
```

- Fix: keep the pause over a reconnect and put the still picture on the new sender before anything is sent.

**3. mac: the chat's list button can crash the app.** ran, `mac/bullet.rs`

- Type `a😀`, shift-enter, `b`. Select all, click list. Go to the start, shift-down, click list again.
- `bullet` clamps the end of the selection to the first line's start and not the last one's ([field.rs:230](../crates/app/src/field.rs#L230)). The cursor lands inside the emoji, and drawing the buttons slices there. With plain letters it is only two places off.

```
text="a😀\nb" anchor=0 cursor=4 boundary=false
start byte index 4 is not a char boundary; it is inside '😀' (bytes 1..5 of string)
```

- Fix: count what was taken away before the selection's end, as is done for its start.

**4. mac: opening another link while recording orphans the recording.** traced

- Record, open another call's link, choose Leave.
- `visit` calls `wait_at` ([door.rs:164](../crates/app/src/door.rs#L164)), whose `clear` runs `tape.over()` and drops the folder ([record.rs:73](../crates/app/src/record.rs#L73)). `start` then replaces the listener ([main.rs:727](../crates/app/src/main.rs#L727)), so `Recorded` ([main.rs:994](../crates/app/src/main.rs#L994)) never comes and the folder is never finished. The next launch says it was cut short.
- Fix: wait for the end of the call before `clear`, as quitting does.

**5. mac: a received file is lost if the call ends while its save dialog is open.** traced

- `save_file` takes the bytes out of the message, then waits for the dialog. `reset_files` changes `generation` when the call ends ([chat.rs:184](../crates/app/src/chat.rs#L184)), and after the dialog `if !current { return; }` ([chat.rs:518](../crates/app/src/chat.rs#L518)) drops them. They picked a place, nothing was written, and nothing says so.
- Fix: write the file whatever the generation. Only what is shown depends on it.

## Medium

**6. both: after your own reconnect, files others offered are gone for good.** ran on the site, `web-call/reconnect.mjs`; traced on the Mac

- A full reconnect reports everyone as gone and then back. `files.left` takes that as leaving ([call.svelte.ts:1204](../web/src/lib/call.svelte.ts#L1204), [lib.rs:1154](../crates/call/src/lib.rs#L1154)), and an offer is sent only once. The Mac's own comment says "Offers survive a temporary reconnect" ([files.rs:419](../crates/call/src/files.rs#L419)).

```
before: notes.pdf available
after our own reconnect, ann still here: ann | file: expired | join sounds: 1
```

- Fix: don't call `left` for people who go because we dropped.

**7. web: your camera is on for you and off for everyone else.** ran, `web-call/dup.mjs`

- Stop the camera, unplug it, press start (it fails), plug one in and pick it in the menu.
- `#drop` stops the track but doesn't unpublish it ([call.svelte.ts:648](../web/src/lib/call.svelte.ts#L648)), so a second one is published and others read the first, muted one.

```
we show: cameraOn = true
camera publications: [ { muted: true, state: 'ended' }, { muted: false, state: 'live' } ]
what others read, getTrackPublication(camera).isMuted = true
```

- Fix: unpublish in `#drop`.

**8. web: the "no camera" button does nothing after an unplug at the door.** ran, `web-call/dead-button.mjs`

- `#drop` doesn't set `missing`, and `retry` returns without it ([call.svelte.ts:532](../web/src/lib/call.svelte.ts#L532)). The menu beside it still works.

```
at the door, plugged back in: camera = false starting = false missing = undefined
after pressing "no camera": camera = false cameraOn = false live: [ 'audio:mic1' ]
```

- Fix: call `#lookForMissing()` in `#drop`.

**9. web: a file dropped beside the message box leaves the call.** traced

- The form in [Chat.svelte:266](../web/src/lib/Chat.svelte#L266) is the only thing in `web/src` that handles a drop, and nothing uses `beforeunload`. Anywhere else the browser does what it does by default, which is to open the file in this tab.
- Fix: cancel `dragover` and `drop` on the window during a call.

**10. mac: one lost connection can turn into a full reconnect.** traced

- Our change to the SDK gives each of the two peer connections its own two second timer ([rtc_session.rs:1864](../vendor/livekit/src/rtc_engine/rtc_session.rs#L1864)). The first starts a resume. The second counts as a new failure during it, since `concurrent_failure_escalates` is true for all but a closed signal, and sets `full_reconnect` ([mod.rs:1099](../vendor/livekit/src/rtc_engine/mod.rs#L1099)). That stays set until a full one succeeds.
- A full reconnect is slower and is what sets off 6.
- Fix: the timer does nothing if a reconnect is already going on.

**11. mac: "Get a New Link" on a space's page puts your own link there.** traced

- `if this.home { this.invite = Some(link)` ([door.rs:76](../crates/app/src/door.rs#L76)) also runs on a space's page, where `home` is true, and its link box shows and copies `invite`. Guests go to the wrong call.
- Fix: leave `invite` alone while a space is open.

**12. mac: the "someone is at your link" popup opens the wrong door.** traced

- On a space's page the popup counts who is at the space, but a click goes to `Link::current_mine` ([before.rs:162](../crates/app/src/before.rs#L162)).
- Fix: go to `stage.invite`.

**13. mac: a monthly space made in another time zone shows the wrong days.** ran, `mac/month.rs`

- The shift in days is worked out for the next call and then added to the first one's day ([calendar.rs:131](../crates/app/src/calendar.rs#L131)). It takes a day at the edge of a month and a zone across midnight. The calendar file is right.

```
app says: day 28 of every month at 8:00 pm
really 31 march 8:00 pm  | app shows 28 march 8:00 pm
```

- Fix: for monthly ones, find the next call where it was made and convert that.

**14. mac: Chinese and Japanese captions in a recording last a third of a second.** ran, `mac/cap.rs`

- Length is counted in words between spaces ([words.rs:156](../crates/app/src/words.rs#L156)), so a whole sentence is one word. This takes it that Apple's transcriber writes no spaces there, which was not run.

```
chars=39 recorded_cue=330.000013ms on_screen=2.5s
```

- Fix: count letters for those, or use the time range the transcriber gives.

**15. web: a bad call makes the next one start small.** ran, `parity/rules-leak.mjs`

- The rules live in one global in the wasm ([rules lib.rs:14](../crates/rules/src/lib.rs#L14)) and the site always calls its camera `camera`. The app starts fresh for each room.

```
call 1 broke up 4 times | camera published before first tick: 0.5s small, 14.5s middle, 34.5s whole
```

- It is fine after a single breakup, or if a tick comes before the camera. Fix: a reset called when a call starts.

**16. web: after a weak spell the camera sends sizes nobody asked for.** ran, `parity/layers.mjs`

- `#hold` lets go by turning on every size ([call.svelte.ts:1465](../web/src/lib/call.svelte.ts#L1465)), also those LiveKit had turned off. The Mac keeps the two apart.

```
dynacast: the only viewer wants LOW                  q=ON h=off f=off
#hold: line recovered, released                      q=ON h=ON f=ON
```

- How long it lasts depends on when the server next says what it wants, which was not tested. Fix: remember what was on.

**17. both: if asking who waits fails once, the host doesn't see them.** traced

- `#knocks` is stored before the request ([call.svelte.ts:1494](../web/src/lib/call.svelte.ts#L1494)) and a failure is only logged ([438](../web/src/lib/call.svelte.ts#L438)). The app does the same ([lib.rs:1087](../crates/call/src/lib.rs#L1087), [1519](../crates/call/src/lib.rs#L1519)). Nothing asks again until someone else comes or goes.
- Fix: try again after a second.

**18. mac: your picture says "picture paused" in the next call.** traced

- Leave while your own picture is held back. `clear` doesn't reset `me.away` ([main.rs:1195](../crates/app/src/main.rs#L1195)), and the next call sends no `Away` while its line is good, since it only tells changes ([spare.rs:65](../crates/call/src/spare.rs#L65)).
- Fix: reset `me.away` and `me.gone` in `clear`.

**19. mac: after "hide me", going to everyone and back leaves you on top of the picture.** traced

- The grid gives your tile a motion again ([main.rs:1303](../crates/app/src/main.rs#L1303)). Back in the film, `if !self.unshown` only skips moving it ([film.rs:88](../crates/app/src/film.rs#L88)), and it is drawn as long as it has one.
- Fix: `else { self.me.motion = None }`.

**20. mac: bubbles that fail to open once stay off.** traced

- A failure sets `folds = false` ([bubbles.rs:257](../crates/app/src/bubbles.rs#L257), [273](../crates/app/src/bubbles.rs#L273)), and the next save of the settings writes that as their choice ([picker.rs:84](../crates/app/src/picker.rs#L84)).
- Fix: a flag of its own that isn't saved.

**21. web: the menu on a person opens partly off the screen.** ran, `web-ui/menu.mjs`

- For the host, on the right column. `offer` doesn't clamp ([Tile.svelte:90](../web/src/lib/Tile.svelte#L90)), as the other menus do. The numbers are for its full 260 px, which takes a long name.

```
phone 375x600 tile 1 x 188 w 187 menu right edge 456 > window 375
```

**22. mac: muting drops the last thing you said from the captions.** traced

- `scribing` is cleared before the last phrase comes ([words.rs:293](../crates/app/src/words.rs#L293), [318](../crates/app/src/words.rs#L318)). `words.swift` says "What was said up to now still comes."
- Fix: take phrases until it says it is done.

## Low

| | What goes wrong | Where | Receipt |
|---|---|---|---|
| 23 | both: a link with brackets in it, as Wikipedia has, is cut at the first `)` | [rich.rs:60](../crates/rules/src/rich.rs#L60) | ran, `web-ui/chat.mjs`: `A_(b` and a stray `)` |
| 24 | mac: close the share bar, leave while sharing, and it stays away for the next call's first share | only reset on `Sharing(false)`, [main.rs:972](../crates/app/src/main.rs#L972) | traced |
| 25 | mac: after a call of three, your block at the next door is drawn small | `me.small` is not reset in `clear`, set at [film.rs:87](../crates/app/src/film.rs#L87) | traced |
| 26 | mac: a space's past calls miss those ended by quitting or by another link | `space_over` is only called at [main.rs:865](../crates/app/src/main.rs#L865) | traced |
| 27 | mac: "getting your camera ready" shows at once after a while on the first screen | the wait already counts there, [main.rs:1637](../crates/app/src/main.rs#L1637) | traced |
| 28 | mac: change "how you sound" while talking and your name stays loud until you talk again | the new mic starts at 0 and only tells changes, [lib.rs:1750](../crates/call/src/lib.rs#L1750) | ran, `mac/voice.rs`: `0 events, app still shows step 6` |
| 29 | mac: someone let in before is told to wait while they go straight in | `enter` goes by `asks()` alone, [door.rs:200](../crates/app/src/door.rs#L200); the server lets them in, [entry.ts:23](../web/src/lib/entry.ts#L23) | traced |
| 30 | mac: a drawing kept with a recording can be replaced by a later one | pages are numbered by counting files, [folder.rs:145](../crates/app/src/folder.rs#L145) | ran, `mac/pages.rs`: `overwrites: true` |
| 31 | mac: a damaged `kept.toml` or `recent.toml` is read as empty, and the next save replaces it | [kept.rs:47](../crates/app/src/kept.rs#L47), [recent.rs:42](../crates/app/src/recent.rs#L42) | traced |
| 32 | mac: a file offered in the moment someone else leaves is dropped | `left` changes the `epoch` for all, [files.rs:403](../crates/call/src/files.rs#L403), [351](../crates/call/src/files.rs#L351) | traced |
| 33 | web: with seven or more, some blocks in the recording question are black | there is no `--person-6`, [Record.svelte:53](../web/src/lib/Record.svelte#L53); tiles use `color()` | ran, `web-ui/tint.mjs` |
| 34 | web: space on "who can share" turns your microphone on instead of opening it | `wanted` knows `button, a` and not `summary`, [+page.svelte:182](../web/src/routes/r/%5Broom%5D/+page.svelte#L182) | traced |
| 35 | web: links in chat are hard to read | `--accent` on a message, [Chat.svelte:405](../web/src/lib/Chat.svelte#L405) | ran, `web-ui/contrast.mjs` |
| 36 | web: after your own reconnect the join sound plays for people who never left | the SDK holds `ParticipantConnected` back until after `Reconnected`, [call.svelte.ts:1200](../web/src/lib/call.svelte.ts#L1200) | ran, `web-call/reconnect.mjs` |
| 37 | web: "turn on sound" can stay after joining again, and pressing it does nothing | `silent` is not reset in `#stop()`, [call.svelte.ts:1687](../web/src/lib/call.svelte.ts#L1687) | ran, `web-call/stale.mjs`; that the button stays was traced |

## Scripts

**38. The benchmark relay mixes up the order of packets.** ran, `scripts/relay-udp.mjs`

This one skews measurements. [relay.mjs:28](../scripts/versus/relay.mjs#L28) says "Late, but in order", but each packet has its own `setTimeout`, and those don't fire in order when the delays differ. It touches every line with jitter: 250k, 100k, 10% lost, 20% lost and after 100k. With no jitter it is right.

```
delay 20 jitter 0, 3 packets every 1 ms: got 1500, late after a later one 0
delay 20 jitter 5, 3 packets every 1 ms: got 1500, late after a later one 149
delay 20 jitter 5, 1 packets every 4 ms: got 1500, late after a later one 20
```

Fix: a queue for each direction with one timer. Numbers from those lines are worth measuring again.

| | What goes wrong | Where | Receipt |
|---|---|---|---|
| 39 | the relay can swap TCP data when the delay drops | [relay.mjs:61](../scripts/versus/relay.mjs#L61) | ran, `scripts/relay-tcp.mjs`: got `second,first,` |
| 40 | `soak.sh` can't pass its "stop" runs: it waits 45 s for an end that now takes 120 s | [soak.sh:36](../scripts/soak.sh#L36), [lib.rs:1065](../crates/call/src/lib.rs#L1065) | traced |
| 41 | `soak.sh` passes "restart" and "freeze" when the app never noticed | the result of `wait_for` is not used, [soak.sh:17](../scripts/soak.sh#L17) | ran, `scripts/soak.zsh` |
| 42 | `line.sh` leaves out ports on IPv6 addresses, so that media keeps its good line | [line.sh:10](../scripts/versus/line.sh#L10) | ran, `scripts/line-ports.mjs` |
| 43 | `wifi.sh` runs the call server for the whole Wi-Fi with the published `devkey` and `secret`, so anyone on it can list calls and remove people meanwhile | [wifi.sh:13](../scripts/wifi.sh#L13) | traced |
| 44 | a failed `versus` run leaves its pages in the call, and they share the line with the next one | contexts close only when it goes well, [run.mjs:91](../scripts/versus/run.mjs#L91) | traced |
| 45 | `bench.swift` counts an app that wouldn't quit as opening at once | [bench.swift:161](../scripts/bench.swift#L161) | traced |

## Code

In order of what they give for the work.

1. `main.rs` holds the screenshot harness, [294 lines from 2529](../crates/app/src/main.rs#L2529). Move it to `shot.rs`.
2. `kept.rs` and `door.rs` write files by hand ([kept.rs:57](../crates/app/src/kept.rs#L57), [door.rs:491](../crates/app/src/door.rs#L491)). `link::keep` does it without ever leaving half a file. Using it also closes one way into 31.
3. Three comments are wrong: "with its TLS" sits on `regex` and means `reqwest` ([Cargo.toml:26](../crates/call/Cargo.toml#L26)), `join` says sound plays on the default speaker ([lib.rs:659](../crates/call/src/lib.rs#L659)), and a dev switch "goes when the app gets real settings", which it has ([lib.rs:684](../crates/call/src/lib.rs#L684)).
4. The same popup options are written out in `bubbles.rs`, `strip.rs`, `before.rs` and `draw.rs`. One `fn popup()` saves about 15 lines.
5. `note.rs` is the plate over a button and `notes.rs` a log of who made sound. Rename the second.
6. All of the app's data is found through `Theme::path().with_file_name(..)`, so `AEROGEL_THEME` moves the host secrets too. [theme.rs:176](../crates/app/src/theme.rs#L176) should say so.
7. `call.svelte.ts` has 1725 lines. Saving the line (about 150, from [1352](../web/src/lib/call.svelte.ts#L1352)) can be its own file, made anew for each call.
8. `crates/call/src/lib.rs` has 2298 lines, and `run` about 600 of them. The microphone, publishing a share and the host's orders can move out as they are, about 400 lines.

Good as it is: no dead code or needless dependency turned up, the pairs in Rust and TypeScript point at each other, and `contracts/call.json` is read by both.

## Tests and CI

1. CI doesn't check that `rules.wasm` is made from `crates/rules`. It is today: 340,000 random inputs gave the same answers. But it was built with Rust 1.94 and the repo pins 1.100, so a plain `git diff` after building would fail until it is made again.
2. The four tests of a Mac with a browser never run in CI ([calls.test.ts:1712](../web/tests/calls.test.ts#L1712)), and nothing says how to run them.
3. No test covers the Mac turning away unencrypted chat or media ([lib.rs:1903](../crates/call/src/lib.rs#L1903), [1934](../crates/call/src/lib.rs#L1934)). The site's side has them.
4. No test covers how the Mac reads the host's rules ([lib.rs:1462](../crates/call/src/lib.rs#L1462)). A `door` part in `contracts/call.json` could serve both.
5. The tests added to `vendor/livekit` can't be run, as `vendor` is left out of the workspace.
6. Development pulls `livekit/livekit-server` without a version ([CONTRIBUTING.md:4](../CONTRIBUTING.md#L4), [wifi.sh:14](../scripts/wifi.sh#L14)). CI and the server use 1.14.1.
7. `Cargo.toml` names two changes to the vendored SDK. 16 files in `livekit` and 4 in `libwebrtc` differ from the released ones. It should point at `git log -p -- vendor`.
8. `scripts/bundle.sh` first runs at a release. CI could run it.

## Docs

1. **PRIVACY.md leaves out who gets looked up.** It says "how often the app looks whether someone is at your link". The app also asks about your recent calls and spaces every 20 s ([door.rs:102](../crates/app/src/door.rs#L102)), and the site about three recent calls ([Recents.svelte:15](../web/src/lib/Recents.svelte#L15)). The server can tie your address to calls you only keep.
2. README says "nobody can listen in, not even the server." PRIVACY.md adds that a guest in a browser has to trust the page the server sends. README should too.
3. A calendar event holds the whole link with its key ([calendar.ts:20](../web/src/lib/calendar.ts#L20)), so whoever keeps your calendar has it. No document says so.
4. CONTRIBUTING says to keep the first call server running and start `wifi.sh`. Both want port 7880, so that should fail. It was not run.
5. CONTRIBUTING doesn't say that `install.sh` needs `AEROGEL_HOST` or `deploy/.env`. Without it the app only knows `localhost:5173` ([main.rs:2843](../crates/app/src/main.rs#L2843)).
6. CONTRIBUTING doesn't list what you need: Xcode, rustup, Docker, Node 24 and pnpm, Chrome for the call tests, `qrencode` for `wifi.sh`.
7. A call holds 12 people ([livekit.yaml:16](../deploy/livekit.yaml#L16)). That is written nowhere else.
8. The site's download button doesn't say it takes Apple silicon and macOS 15.
9. `web/tests/share-perf.md` says the app shares at 15 fps with software conversion. It is 60 now ([share.rs:37](../crates/call/src/share.rs#L37)).
10. `dev/publish.html` is used by nothing.

## Not covered

Real phones and Windows, a live server, screen readers, and anything that needs the Mac app running. `cargo test` and the browser tests were not run for this.
