# Native app bridge: smallest safe next integration

Scope: the opt-in #10 developer harness and hardened follow-up, not the normal app.
This is a local design plus portable tests of the two existing control policies.
No production feature or invocation is added. **Do not switch the app to SCK
until physical picker/capture, encryption, revocation, and static refresh are
verified.** A successful hosted compile/portable suite does not pass these gates.

## What the current app already has

- `crates/app/src/main.rs`: `Stage::start` replaces its `Arc<Call>`, then
  `listen` consumes that call's events via `cx.spawn`. The event callback
  updates the stage on the GPUI thread. `toggle_share` (around line 1787)
  sends `Call::share(!sharing)`; toolbar, menu, and floating strip already call
  the same path.
- `crates/call/src/lib.rs`: `join` creates the async call worker with its
  command and event channels. `run` owns the already joined
  `Arc<Room>`, connects with GCM iff `entry.key` exists, and receives
  `RoomEvent`s. `Command::Share`, `ShareOther` and `share.source.recv()`
  are the three existing routing points; `publish_share` owns a detached
  publication whose cleanup uses today's track SID.
- `crates/call/src/share.rs`: legacy capturer asks for a source, polls at
  15 fps, copies BGRA/compares whole frames and converts I420; it keeps a
  static refresh cadence. `share::start` also calls `place::watch()`.
- `crates/call/src/sck_ingress.rs` already owns `Prototype`/main-thread
  stream/control and native ingress. `sck_control.rs` has the asynchronous
  start/publish/stop barriers; `sck_livekit::Host`/ `sck_lease::Book`
  own actual muted publication, grant, stable RTC identity, revoke and
  republish handling. Do not add a third lifecycle engine or port the
  standalone AppKit event loop into GPUI.

## Critical differences from legacy

1. Current `Sharing(true)` is sent when a source first appears, before
   the track is successfully published. Stage also sets `sharing=false`
   immediately on its toggle, before the asynchronous removal; while
   pending, the button is still Share and repeated clicking is not Cancel.
   The native adapter must distinguish Picking/Starting, Granted, and
   Stopping in the UI, with the strip/indicator retained during Stopping.
   A capture callback or SDK Ready acknowledgement alone never means Live.
2. `place::watch()` is process-global and leaks an observer intentionally.
   It writes annotation geometry on any SCK picker callback. Native
   `ScopedPicker` is intentionally one fresh nil-stream selection per
   process; a delayed nil-stream result cannot identify which newer picker
   request it belongs to. Do not run both picker backends in the same process,
   or claim repeated native selection is safe based on portable IDs alone.
3. Normal calls can be unsealed; the developer host intentionally rejects
   non-GCM. Keep that property. A feature-selected native path in an unsealed
   room must visibly refuse screen share instead of silently falling back.
4. Existing leave/sleep/give-up branches await room closure before dropping
   legacy share. Native must revoke the ingress gate and mute track
   before waiting for network or OS stop completion. Keep close bounded.
   A failed SDK publish/unpublish is ambiguous; retain the existing Host
   fail-closed room termination rather than claiming the share settled.
5. Current `ShareOther` intentionally keeps the previous source live while
   selecting a new one. The native controller does not support this seamless
   replacement. First opt-in native UI must remove/hide Change Screen until
   Stop → native stop ack + publication removal ack → new explicit selection
   is proven. Likewise, annotation overlay must be unavailable for native
   until source geometry is bound to the exact selected generation. It is
   safer to omit these functions from an experiment than present stale scopes.

## Wiring, after physical proof

- Add a genuinely explicit developer-only mode for the **entire** call/app
  session. Default build invokes exactly the existing legacy path; keep
  ordinary calls and their encryption semantics intact. Opt-in only on a
  supported OS with an already joined GCM room. Never change the backend
  while a process could still have old picker callbacks. Do not install a
  background capture or choose a source by enumeration.
- Extract the existing picker/Prototype owner from the standalone developer
  event loop without changing its policy. The owner is created on the GPUI
  thread and pumped by existing `Stage::listen`/main-thread tasks; no
  unchecked Send of a selected Objective-C filter or nested `NSApplication`
  runloop. Only explicit Share opens the system picker. A successful
  selection leaves a Prepared phase; the user's explicit Start authorizes
  that exact generation. For the first app experiment, one selection per
  process remains acceptable; a later real-device repeated-pick test must
  demonstrate the safety of relaxing it. No auto-restart, replacement, or
  fallback when picker/capture fails or OS scope changes.
- The existing call worker instantiates `Host::new(room.clone(), ...)` in
  native mode; it does not call `HarnessWorker::Join`, create a second room,
  obtain another token/key or set up an additional network port. Add only
  generation-tagged Begin/Grant/Revoke commands, and transport notices to the
  existing command/event channels. Commands hold Send-safe source/gate and
  identifiers; filter, SCStream and picker stay on main. Use the existing
  `Prototype::source_ready`, `Host::begin`, `Host::completion` and
  `Host::grant` ordering. The successful Grant (not
  `Control::live`/PublicationFinished/Ready) emits the native Sharing(true).
  Ensure the current selection and allowed room are still active at Grant.
- In `run`'s existing select, service native Host completions and route
  native LocalTrackRepublished events through `Host::room_event`, ahead of
  the broad legacy republish cleanup. Route only the known stable RTC track
  ID; retain tombstones across generations. A revoked old SID can be replaced
  by the SDK while the next share is active. Never route old cleanup by
  merely comparing `share.is_some()` or the current SID.
- Stop from any UI surface immediately revokes and dispatches capture Stop
  and host Revoke. Retain a conservative Stopping indicator until both
  completion barriers settle, with a clear failure state if they cannot.
  Revocation is not merely a flag in the UI. On actual connection loss,
  leave, sleep, room replacement, or terminal picker/delegate error, the
  same revoke path runs. Initial native experiment may stop sharing on
  reconnect and require fresh consent; late SDK republish must still be
  muted/removed. Do not silently carry a previously selected scope into a
  new room. Track async completions through shutdown and do not drop the
  session owner before it has revoked its gate.
- Keep native messages scoped to their originating Call object, not only
  generation numbers. Generation starts over with a new controller and
  room. The GPUI consumer should pair the per-call event receiver with
  the originating `Arc<Call>` (or identity token) and reject updates after
  `Stage::start` replaced it; stop the previous native owner before the
  replacement. Keep source geometry/annotations unbound in the first build.

## Verification

Run portable control/lease cross-boundary tests without a Mac:
```sh
rustc --edition=2024 --test experiments/sck-rust/bridge_contract.rs -o /tmp/aerogel-bridge-contract
/tmp/aerogel-bridge-contract
```

The test file includes the actual policy modules, not reimplementations.
Five new contract cases cover both teardown barriers, Ready vs Grant, stale
republish identity, ambiguous publication failure, and revoke before close.
Together with the 15 existing component tests: **20 pass**. These are
permission/data/lifecycle state tests, not an implementation of the GPUI bridge
or evidence of SDK, picker, latency, or E2EE behavior on device.

First integration acceptance on a consented personal test fixture:

| Scenario | Required observable result |
|---|---|
| Click Share, cancel picker | No capture, publication, indicator falsely claiming Live, or fallback |
| Select then cancel before Start | No capture or publication; stale selection discarded |
| Start and wait for actual Grant | Only then Sharing(true); selected image remotely decoded |
| Stop during Start/Publish/Ready | Immediate revoke, no resurrection; wait for both stop/removal; no plaintext track |
| Stop from menu or floating strip | Same ordering and indicator; no new source until settlement |
| Network disconnect/reconnect, leave, sleep or replace room | No new frames or sharing restart after revocation; late republish muted/removed by original RTC identity |
| Wrong key, unsealed room, GCM metadata missing | No readable video or silent fallback; visible error |
| Move or scope-change picker, old callback delivered | Fail closed; no other content or stale annotation location |
| Static A→B then Idle; late subscriber | Remote observes B/current authorized copy; PR #9 static policy must be integrated and tested first |
| Repeated share selection | Not enabled until physical picker callbacks/teardown verified across multiple cycles |

Hosted Mac CI should build both default (existing app unaffected) and opt-in
artifact before any runtime test. Then use a deliberately nonsensitive source
and compare actual presented distinct frames, first picture and p95 latency,
CPU/energy, static readability, and recovery. The 1080p60 target is not
satisfied by 60 native callbacks or sender submissions. The standalone probe
uses loopback; any second device/Aerogel-vs-Zoom experiment needs a separate
consented private-network setup and matching quality/encryption mode.

Do not treat this as launch-ready. The useful work now is proving the existing
native path and resolving the repeated-picker/static-rendering/teardown gates,
then wiring the small existing-room transport into GPUI without a second
meeting runtime.
