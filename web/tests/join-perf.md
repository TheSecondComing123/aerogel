# Join latency measurement

This is a local two-browser measurement of an actively publishing participant, not a navigation benchmark or a physical camera/speaker test. Run it on a machine whose OS allows browser WebRTC and official LiveKit (for example GitHub-hosted Ubuntu, using the browser and SFU setup already in `.github/workflows/ci.yml`). Use a release build for comparable numbers. Never target a production service.

Start the two existing development servers described in the repository README. For more representative web performance, run a production build of the web app with the same local LiveKit credentials:

```sh
# In the repo root, with Node 24, pnpm 12.30.1, and Chrome.
cp web/.env.example web/.env
# Use explicit loopback for reliable address selection in CI.
sed -i 's|ws://localhost:7880|ws://127.0.0.1:7880|' web/.env   # Linux
pnpm -C web install --frozen-lockfile
pnpm -C web build
livekit-server --dev --config dev/livekit.yaml --bind 127.0.0.1
# In a separate shell: source the public dev configuration, never production keys.
cd web
set -a; . ./.env; set +a
HOST=127.0.0.1 PORT=5173 ORIGIN=http://127.0.0.1:5173 node build/index.js
# In a third shell (web/ directory):
SITE=http://127.0.0.1:5173 SFU=http://127.0.0.1:7880 COUNT=20 node tests/join-perf.ts > join.jsonl
```

- Both peers are the real app, with the pinned LiveKit SDK. The publishing participant uses Chrome's synthetic camera and microphone in a fresh isolated dev room, with the receiver in a fresh browser context each trial. No webcam, mic, screen or production service is accessed.
- The sender's camera and microphone must actually be published with GCM encryption (checked against the local SFU). A separate wrong-key participant's signaling connection succeeds but must not decode either medium, and the existing publisher must report the link mismatch.
- The receiver's actual form submit starts a monotonic in-page timer. UI entry means the call toolbar appears. First remote picture means an attached remote video presents its first nonempty frame to the compositor, and the receiver must report decoded H.264. Audio timing uses inbound RTP stats observed at 25 ms intervals: emitted, nonconcealed samples and positive audio energy, not an RTP packet arrival, rendered waveform, or audible output at a physical speaker. Chrome is run with output muted. Both camera and audio must advance during a further two-second sample. First-frame presentation can be later than first decoder output.
- Retains every trial and failure in JSONL. Final row contains successful samples' nearest-rank p50/p95/min/max and failure count; a nonzero failure count fails the command. The output contains only synthetic identities, timestamps and media counters, not tokens, keys or captured frames. `COUNT=3` is useful as a CI smoke test; it cannot support a reliable p95. For a performance claim use at least 20 completed trials, multiple independent runs, and report failures as well as the distribution. Even 20 trials estimate a noisy tail.
- Inspect frame counts, dimensions, jitter/buffer/emitted samples, lost packets and bytes at first and last snapshots. Calculate deltas only within the same stat ID with a positive timestamp difference. On the loopback test sender/receiver share the same host; no internet route, hardware Mac acceleration, other calling product, or human microphone/speaker latency is evaluated. For a portable comparison preserve CPU/browser/server versions, dimensions, output profile and concurrent workload; record whether a CI runner is noisy.
- `CHROME=/path/to/chrome` selects the executable instead of Chrome's Playwright channel. `STEADY_MS=5000` gives a longer post-join sample. No app source changes or instrumentation in production; the peer trace is read-only and injected into test pages.

`node tests/join-perf.ts --probe` checks the monitor on a synthetic form and local canvas/video, as well as percentile calculations, without touching the SFU. It cannot measure media performance. On a constrained sandbox, if authenticated `RoomServiceClient.listRooms()` fails, the full benchmark exits immediately rather than reporting a false latency.
