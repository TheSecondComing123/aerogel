# Building Aerogel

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

`scripts/install.sh` builds the app and puts it in Applications. `scripts/bundle.sh` only makes
`dist/Aerogel.app` (ad-hoc signed for local builds).

To make a disk image for others, set `AEROGEL_HOST`, `SIGN_IDENTITY` (a
`Developer ID Application: ...` identity in your keychain), and `NOTARY_PROFILE` (from
`xcrun notarytool store-credentials`), then run `scripts/release.sh`. It publishes a disk image
only after signing, Apple notarization, and Gatekeeper assessment succeed; a failure leaves any
previous release image untouched. Run its portable failure-path tests with
`python3 scripts/test-release.py`. Existing downloads aren't changed by this script: publish a
newly signed and notarized release before removing the Gatekeeper warning in the install instructions.
