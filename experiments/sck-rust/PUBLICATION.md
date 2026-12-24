# Native screen publication lease proof

**Research only.** Base is PR8's exact tree `5368d35ad75db155b7b9dbf9c2fe5652d2f8f6d9` (remote commit `ebede8d884d9b4fb2d5c542f63bbc99a77de33ec`; local equivalent `4ad7d92f55b7ddb086a94b8dbf2db8761100ffd1`). The adapter is behind the existing default-off `sck-proof` module. The current call event loop, existing screen picker, permissions, camera, normal share, and app UI have not changed. There is no connection or actual capture in the tests.

## Why a lease, not a SID

- `local_video_track.rs` creates a UUID for the RTC track, which survives clones. SDK `RoomEvent::LocalTrackRepublished` preserves the underlying track/source but changes the server SID (`vendor/livekit/src/room/mod.rs`, reconnect implementation).
- SDK `publish_track` calls AddTrack before awaiting sender creation (`local_participant.rs`). Aborting the future after AddTrack, or assuming any publish error proves the server has no track, is unsafe. The proof detaches publication and deliberately awaits its actual completion, with room closure as the conservative response to an ambiguous error.
- `unpublish_track` removes local publication before removing the sender. A “track not found” result can race an automatic republish. Successful removal of an older SID must never settle a new one. An ambiguous outcome for the latest SID fails closed, rather than silently opening a replacement.
- Tombstones remain for a room's stable RTC identities and successfully removed SIDs. They do not keep a successfully removed track or native source alive. A late republish of a revoked old generation is muted/disabled and unpublished without changing the currently authorized generation.

## Host contract (not wired to production)

1. The existing prototype must require explicit selection, successful asynchronous native start, and a valid first frame. The owner passes that exact generation's `NativeVideoSource`, `Mode` and `Latest<Picture>` gate to `Host::begin`. A rejected begin requires the owner to stop that selection; it does not touch a potentially unrelated existing gate.
2. The actual LiveKit `LocalVideoTrack` starts muted and disabled, before invoking `publish_track`. The asynchronous publish task remains independently alive; it reasserts mute/disable before reporting completion. Dropping the receiver/host triggers best-effort removal of the track's latest SID and room closure.
3. Forward every `Completion` to `Host::completion`. Always deliver `Notice::PublicationFinished { generation, success, .. }` to the native control's actual publication acknowledgement, even after Stop. Only a matching `Notice::Ready` whose native generation is still Live/authorized may call `Host::grant`. Existing `Prototype::published` returns whether unpublish is needed, not a grant token; the eventual host must explicitly check its native state, not infer authorization merely from `false`.
4. `grant` un-mutes only the matching approved generation, RTC ID, actual publication and active gate. The returned `(generation, stable RTC ID)` is the static replay acknowledgement. A gate revoked during grant is immediately re-muted/revoked. There is no refresh or capture restart for stale events.
5. On native Stop/revoke/Leave, run `Host::revoke` or `Host::leave` **before awaiting** anything: the policy orders capture gate revocation before track mute/disable, unpublish, or room close. Native control must still acknowledge the SCK stop/start completion separately; the adapter only gates future SDK ingress, not the operating system's stream. `Notice::Settled { generation, id }` indicates successful removal of the latest SID and all pending removals for that generation, so the native controller may acknowledge unpublish. No new capture selection should start until both native capture and publication teardown have settled.
6. Forward `RoomEvent::LocalTrackRepublished` to `Host::room_event` for all known experimental screen RTC track identities, *including tombstones*. The adapter resolves the latest SID from the same stable track object, mutes revoked entries and schedules removal. No unrelated local track is affected; only screenshare publications known to this room-scoped proof are routed.
7. Future static replay can use `Host::authorized(generation,id)` and its exact track identity for subscription event filtering. The cache/refresh workstream is independent. The source gate must also be checked immediately before handing a frame to the SDK.
8. `Notice::Closing` signals fail-closed room closure after an ambiguous publication/unpublication failure. No replacement is authorized. `Notice::Closed(false)` requires the eventual host to keep capture revoked and treat the call as failed; the proof does not implement retry or UI. The SDK calls cannot retract media accepted/published before revocation.

## Verification

Portable policy test runs directly with Rust without the Apple framework or SDK:

```sh
# from this repo root
printf '#[path="%s/crates/call/src/sck_lease.rs"] mod lease;\n' "$PWD" >/tmp/aerogel-lease-check.rs
rustc --edition=2024 --test /tmp/aerogel-lease-check.rs -o /tmp/aerogel-lease-check
/tmp/aerogel-lease-check
```

The eight tests exercise late success and failure, actual removal before replacement, publication error with capture-revoke ordering, republish before original completion, a delayed revoked-track republish during replacement, old SID failures, latest SID failure and the order of capture revoke/mute/room close. The feature-gated native test creates one synthetic `NativeVideoSource`/local track, verifies muted+disabled and stable clone identity, and never publishes, joins a room, accesses a microphone, or invokes the system picker. It is part of the existing branch-restricted macOS SCK workflow, which needs to compile/run on CI.

Cloud verification here: all eight portable tests passed and the new Rust files parse. The actual typed SDK adapter/native test is source-checked against the vendored LiveKit APIs but has **not** been compiled for macOS or exercised against real connections. Event order under ICE reconnect, SDK failure and actual native stream shutdown remains a separate real-host validation requirement. No measurements of audio/video quality, latency, capture frame rate, or privacy in a live call are claimed. No normal-host integration exists.
