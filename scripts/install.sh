#!/usr/bin/env bash
# Builds Aerogel and puts it in /Applications, where Spotlight and Raycast find it.
set -euo pipefail
cd "$(dirname "$0")/.."

if pgrep -xq aerogel; then
  echo "Aerogel is open. Quit it first." >&2
  exit 1
fi
env -u AEROGEL_HOST PROFILE=release scripts/bundle.sh
# Moved, not copied, or a search would find two.
rm -rf /Applications/Aerogel.app
mv dist/Aerogel.app /Applications/
echo /Applications/Aerogel.app
