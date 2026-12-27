#!/usr/bin/env bash
# Lets phones and computers on this Wi-Fi join calls on this Mac, until ctrl-c.
# Needs Docker, pnpm and qrencode. Ends any call that is going on.
set -euo pipefail
cd "$(dirname "$0")/.."

ip=$(ipconfig getifaddr "$(route -n get default | awk '/interface:/ { print $2 }')")
host=$ip:8443

# The call server has to tell people where to send their video. Everyone knows the usual key, so not that one on a Wi-Fi.
password=$(openssl rand -hex 32)
livekit() {
  docker rm -f aerogel-livekit > /dev/null 2>&1 || true
  docker run -d --name aerogel-livekit -p "$2:7880:7880" -p "$2:7881:7881" -p "$2:7882:7882/udp" \
    -e LIVEKIT_KEYS="$3" -e LIVEKIT_CONFIG="$(sed "s/node_ip: .*/node_ip: $1/" dev/livekit.yaml)" livekit/livekit-server \
    --dev --bind 0.0.0.0 > /dev/null
}
stop() {
  docker rm -f aerogel-wifi > /dev/null 2>&1 || true
  livekit 127.0.0.1 127.0.0.1 "devkey: secret"
}

(cd web && pnpm build > /dev/null)
trap stop EXIT
livekit "$ip" 0.0.0.0 "wifi: $password"

# Browsers only give a camera to https. Nobody signs an address like this one, so Caddy does.
docker rm -f aerogel-wifi > /dev/null 2>&1 || true
docker run -d --name aerogel-wifi -p 8443:8443 -v aerogel-wifi:/data -e CADDYFILE="{
  default_sni $ip
  skip_install_trust
}
https://$host {
  tls internal
  @calls path /rtc* /twirp*
  reverse_proxy @calls host.docker.internal:7880
  reverse_proxy host.docker.internal:4173
}" caddy:2-alpine sh -c 'echo "$CADDYFILE" | caddy run --adapter caddyfile --config -' > /dev/null
root=$(mktemp)
until docker cp aerogel-wifi:/data/caddy/pki/authorities/local/root.crt "$root" > /dev/null 2>&1; do sleep 0.2; done

echo "https://$host"
# The app's own link, but at this address.
mine=~/.config/aerogel/mine
if [ -f "$mine" ]; then
  { read -r _ secret; read -r key || true; } < "$mine"
  room=$(printf %s "$secret" | shasum -a 256 | cut -c1-20)
  echo "scan this to join the call the app starts:"
  qrencode -t UTF8 "https://$host/r/$room#$key"
fi

set -a
. web/.env
set +a
export SHUTDOWN_TIMEOUT=1 LIVEKIT_URL=wss://$host LIVEKIT_API_KEY=wifi LIVEKIT_API_SECRET=$password ORIGIN=https://$host HOST=127.0.0.1 PORT=4173 NODE_EXTRA_CA_CERTS=$root
node web/build
