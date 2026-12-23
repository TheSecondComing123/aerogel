#!/usr/bin/env bash
# Builds Aerogel and puts it in /Applications, where Spotlight and Raycast find it.
set -euo pipefail
cd "$(dirname "$0")/.."

if pgrep -xq aerogel; then
  echo "Aerogel is open. Quit it first." >&2
  exit 1
fi
# New calls are on your own server, once deploy/.env says where it is.
[ ! -f deploy/.env ] || export AEROGEL_HOST="${AEROGEL_HOST:-$(sed -n 's/^DOMAIN=//p' deploy/.env)}"
PROFILE=release scripts/bundle.sh
# Moved, not copied, or a search would find two.
rm -rf /Applications/Aerogel.app
mv dist/Aerogel.app /Applications/
echo /Applications/Aerogel.app
