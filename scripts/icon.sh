#!/usr/bin/env bash
# Redraws bundle/Aerogel.icns and web/static/icon.svg from bundle/icon.svg. Needs rsvg-convert (brew install librsvg).
set -euo pipefail
cd "$(dirname "$0")/../bundle"

set=$(mktemp -d)/Aerogel.iconset
mkdir "$set"
for size in 16 32 128 256 512; do
  rsvg-convert -w $size icon.svg -o "$set/icon_${size}x$size.png"
  rsvg-convert -w $((size * 2)) icon.svg -o "$set/icon_${size}x$size@2x.png"
done
iconutil -c icns "$set" -o Aerogel.icns

# The site's: the same without the room Apple wants around it.
sed 's/viewBox="0 0 1024 1024"/viewBox="100 100 824 824"/' icon.svg > ../web/static/icon.svg
