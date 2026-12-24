# Aerogel optical screen-share benchmark

An offline measurement fixture, not a new app feature. It timestamps pixels, so it works on any screen-sharing service and does not depend on clocks being synchronized across machines.

## Real measurement (two desks, one camera)

1. On the Mac sending its screen, open `marker.html` directly in Chrome or Safari. Keep the window visible. Click Start scrolling text for a moving editor-like workload. Do not resize the window during a run.
2. Share the marker window to the other Mac. Keep both copies of the 30-bar strip visible.
3. Film **both displays in the same video** with a stationary camera, preferably at 120 or 240 fps. The first and last bars on each display must be visible. Avoid glare, motion blur, and strongly tilted perspective. Capture baseline and at least three 20-30 second stable samples per app.
4. Extract a frame at the original pixel orientation to find the first and last **centers** of the black/white bars on each display:

   ```sh
   ffmpeg -noautorotate -i sample.mp4 -frames:v 1 reference.png
   ```

   Coordinates are in the extracted image, with origin top-left. Example numbers are illustrative:

   ```sh
   python3 analyze.py sample.mp4 \
     --source 130,210,660,210 \
     --receiver 920,232,1450,232 \
     --csv sample.csv
   ```

   If available, sample smaller radius `--radius 1` for narrow but legible bars. The script rejects sampling configurations where adjacent bars are closer than its sample diameter.

5. Keep every raw CSV and your build/version, date, sender/receiver hardware, monitor refresh, camera frame rate, connection, round-trip time, and selected share resolution. Report median and p95 delay, decoded-frame coverage, negative values, and run failures separately. Do not select only the fastest run.

Python 3, ffmpeg and ffprobe are required to analyze footage; the fixture itself needs no dependency or internet. With Homebrew: `brew install ffmpeg` if they aren't installed.

### What is being measured?

The source and receiver strips encode the same sender-generated monotonic millisecond timestamp and four checksum bits. The camera samples both copies at once; their timestamp difference estimates visual source-to-display delay without cross-machine clock synchronization. The strip is refreshed on the browser's animation frames, so the quantization is limited by source display refresh. Camera exposure, rolling shutter, and the two screens' refresh schedules add uncertainty: this is not sub-millisecond instrumentation. A marker's timestamp wraps after 17.5 minutes; the decoder handles this.

Decoding separately rejects low marker contrast, incorrect anchor cells, and inconsistent checksum. Invalid measurements remain blank in CSV and are reflected in coverage. A 4-bit CRC detects many errors but not every possible multibit error, and high coverage is necessary but not sufficient for quality. If the sample has low coverage, negatives, large unexplained delays, or two numbers from different runs, inspect the clip and repeat. A 75% coverage threshold returns nonzero; aim closer to 95% or better. The number of observed receiver updates is a lower bound, not encoder FPS.

## Cross-product comparison

- First compare Aerogel native host to native peer with Tuple, then larger meeting products such as Zoom and Meet.
- Use the same sender/receiver hardware, camera, connection, 1080p or matching available share resolution, workload, and duration. Measure native-to-native and guest-to-browser separately.
- Record time from join action until remote audio is audible and remote video first appears; separately record share confirmation to first readable frame. Do not count app-window startup as call readiness.
- For steady-state visual delay, use the marker fixture. Record actual quality, text legibility, dropped/frozen frames and audio interruptions; latency alone can reward a poor low-quality stream.
- Use repeatable bandwidth caps or a dedicated network shaper for constrained cases, not airplane Wi-Fi. Test clean, slow and recovered conditions; do not confuse throughput separation with decoded resolution selection.
- Use an external power meter or validated system measurement for energy on physical Macs instead of treating CPU percentage or memory residency as battery consumption.

## Validation performed in the cloud

```sh
python3 analyze.py --self-test
python3 test_clip.py
python3 analyze.py synthetic-test.mp4 --source 30,27,610,27 \
    --receiver 30,82,610,82 --csv synthetic.csv
```

The synthetic fixture encoded a known **150 ms** delayed copy, crossed timestamp wraparound, and intentionally obscured three receiver frames. The analyzer recovered **150 ms median and p95, 177/180 frames decoded (98.3%)**, rejecting all three corrupted samples. A Node check of the exact HTML marker code independently matched the Python encoder's bits.

That verifies the measurement tool. It measures no actual Aerogel latency until we film a real call. The optical test is silent and doesn't capture or store microphone audio.
