#!/usr/bin/env bash
# Builds dist/Aerogel-<version>.dmg, signed and notarized, for Apple silicon and macOS 15 or later.
# AEROGEL_HOST: the server new calls are on, e.g. "call.example.com".
# SIGN_IDENTITY: "Developer ID Application: ...".
# NOTARY_PROFILE: what `xcrun notarytool store-credentials` saved.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${AEROGEL_HOST:?set it to the server new calls are on}"
: "${SIGN_IDENTITY:?set a Developer ID Application signing identity}"
: "${NOTARY_PROFILE:?set a notarytool keychain profile}"
if [[ "$SIGN_IDENTITY" != 'Developer ID Application: '* ]]; then
  echo 'SIGN_IDENTITY must be a Developer ID Application identity' >&2
  exit 1
fi
export AEROGEL_HOST SIGN_IDENTITY
# Errors name the file they come from, which would tell everyone what your home folder is called.
export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="--remap-path-prefix=$HOME=~"
PROFILE=release scripts/bundle.sh

version=$(plutil -extract CFBundleShortVersionString raw dist/Aerogel.app/Contents/Info.plist)
dmg=dist/Aerogel-$version.dmg
pending=dist/.Aerogel-$version.dmg
folder=$(mktemp -d)
trap 'rm -rf "$folder"; rm -f "$pending"' EXIT
cp -R dist/Aerogel.app "$folder"
ln -s /Applications "$folder/Applications"
hdiutil create -quiet -ov -volname Aerogel -srcfolder "$folder" -format ULFO "$pending"
codesign --force --sign "$SIGN_IDENTITY" "$pending"
codesign --verify --strict "$pending"

result=$(xcrun notarytool submit "$pending" --keychain-profile "$NOTARY_PROFILE" --wait --output-format json)
if ! printf '%s' "$result" | python3 -c 'import json, sys; status = json.load(sys.stdin).get("status"); print("notarization status: " + str(status), file=sys.stderr); sys.exit(status != "Accepted")'; then
  echo 'Apple did not accept this disk image; no release artifact was published' >&2
  exit 1
fi
xcrun stapler staple "$pending"
spctl --assess --type open --context context:primary-signature --verbose "$pending"
mv -f "$pending" "$dmg"
du -h "$dmg"
