#!/usr/bin/env bash
# Builds dist/Aerogel-<version>.dmg, signed and notarized, for Apple silicon and macOS 15 or later.
# AEROGEL_HOST: the server new calls are on, e.g. "call.example.com".
# SIGN_IDENTITY: "Developer ID Application: ...".
# NOTARY_PROFILE: what `xcrun notarytool store-credentials` saved. Without it nothing is sent
# to Apple, and other Macs will refuse to open the result.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${AEROGEL_HOST:?set it to the server new calls are on}"
export AEROGEL_HOST
# Without a real signature, asks for the camera and mic again after an update. bundle.sh avoids
# that by trusting the name alone, which is for your own Mac.
export SIGN_IDENTITY="${SIGN_IDENTITY:--}"
# Errors name the file they come from, which would tell everyone what your home folder is called.
export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="--remap-path-prefix=$HOME=~"
PROFILE=release scripts/bundle.sh

version=$(plutil -extract CFBundleShortVersionString raw dist/Aerogel.app/Contents/Info.plist)
dmg=dist/Aerogel-$version.dmg
folder=$(mktemp -d)
cp -R dist/Aerogel.app "$folder"
ln -s /Applications "$folder/Applications"
hdiutil create -quiet -ov -volname Aerogel -srcfolder "$folder" -format ULFO "$dmg"
codesign --force --sign "$SIGN_IDENTITY" "$dmg"

if [ -n "${NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --wait
  xcrun stapler staple "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose "$dmg"
else
  echo "not notarized" >&2
fi
du -h "$dmg"
