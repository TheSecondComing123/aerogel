# Running your own server

One small Linux server is enough: 1 CPU and 1 GB of memory, with Docker installed and its own public address.

1. Point two names at the server's address: `call.example.com` and `turn.call.example.com`.
2. Open these ports:

   | Port | For |
   | --- | --- |
   | 80, 443 tcp | the page, joining, and calls on networks that only let https through |
   | 7882 udp | calls |
   | 7881 tcp | calls where udp is blocked |
   | 3478 udp | calls behind strict routers |

3. Give calls a bigger network buffer, which Linux keeps small by default:

   ```bash
   echo net.core.rmem_max=5000000 | sudo tee /etc/sysctl.d/99-aerogel.conf && sudo sysctl --system
   ```

4. Get this repository onto the server and go to its `deploy` folder.

5. Put your domain and a new secret in `deploy/.env`:

   ```bash
   cp .env.example .env && openssl rand -hex 32
   ```

6. Start it. It gets its own certificates, which takes a minute the first time:

   ```bash
   docker compose up -d --build
   ```

The web server uses the private loopback LiveKit endpoint for room administration; clients still connect through the public domain. For other deployments, set `LIVEKIT_INTERNAL_URL` to where the web server can reach the SFU directly: Caddy doesn't pass `/twirp` on from the internet, so the public URL won't do.

If anyone can find your server, put `MAX_CALLS` and `MAX_PEOPLE` in `deploy/.env`. Past either one, whoever comes is told that the server is full. With `MAX_CALLS=0` no new calls start and those that run go on, which is handy before an update. Run `docker compose up -d` after a change.

`/api/health` answers `ok`, or 503 while the call server is down.

Browsers that have been to your domain only use https with it for a year after, on any port.

Then point the app at it:

```bash
AEROGEL_HOST=call.example.com cargo run -p aerogel
```

To see whether calls get through a strict network, join from one and look for a `relay` pair over tls in `chrome://webrtc-internals`.

The server sees who is in which call and when, their names and addresses, and who is talking. It can't see, hear or read any of it: the key is in the part of the link after `#`, which never leaves your devices.
