#!/usr/bin/env bash
# Builds dist/Aerogel.app and signs it.
# SIGN_IDENTITY: a codesign identity, e.g. "Apple Development: ...". Defaults to ad-hoc ("-").
set -euo pipefail
cd "$(dirname "$0")/.."

profile="${PROFILE:-debug}"
cargo build -p aerogel $([ "$profile" = release ] && echo --release)

rm -rf dist/Aerogel.app
mkdir -p dist/Aerogel.app/Contents/{MacOS,Resources}
cp bundle/Info.plist dist/Aerogel.app/Contents/
cp bundle/Aerogel.icns dist/Aerogel.app/Contents/Resources/
cp "${CARGO_TARGET_DIR:-target}/$profile/aerogel" dist/Aerogel.app/Contents/MacOS/
scripts/licenses.py > dist/Aerogel.app/Contents/Resources/licenses.txt

sign=(--sign "${SIGN_IDENTITY:--}")
if [ -z "${SIGN_IDENTITY:-}" ]; then
  # Ad-hoc, macOS knows an app by its exact build and asks for the camera and mic again after
  # each one. By name it doesn't, but any app signed with this name passes for ours.
  sign+=(--requirements '=designated => identifier "dev.aerogel.Aerogel"')
fi
codesign --force --options runtime --entitlements bundle/Aerogel.entitlements \
  "${sign[@]}" dist/Aerogel.app
codesign --verify --strict dist/Aerogel.app
echo dist/Aerogel.app
