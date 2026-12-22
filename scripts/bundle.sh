#!/usr/bin/env bash
# Builds dist/Aerogel.app and signs it.
# SIGN_IDENTITY: a codesign identity, e.g. "Apple Development: ...". Defaults to ad-hoc ("-"),
# which macOS treats as a new app on every build, so camera and mic prompts come back.
set -euo pipefail
cd "$(dirname "$0")/.."

profile="${PROFILE:-debug}"
cargo build -p aerogel $([ "$profile" = release ] && echo --release)

rm -rf dist/Aerogel.app
mkdir -p dist/Aerogel.app/Contents/{MacOS,Resources}
cp bundle/Info.plist dist/Aerogel.app/Contents/
cp bundle/Aerogel.icns dist/Aerogel.app/Contents/Resources/
cp "target/$profile/aerogel" dist/Aerogel.app/Contents/MacOS/

codesign --force --options runtime --entitlements bundle/Aerogel.entitlements \
  --sign "${SIGN_IDENTITY:--}" dist/Aerogel.app
codesign --verify --strict dist/Aerogel.app
echo dist/Aerogel.app
