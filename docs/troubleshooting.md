# Troubleshooting & Performance Tuning Guide

Start with the built-in diagnostic command:

```bash
cargo run -p alvio-relay -- doctor
```

It checks config validity, logical CPU cores, TCP `7880` & UDP `7882` availability, `ffmpeg`/`ffprobe`, and prints active endpoint URLs.

---

## 1. Linux Kernel UDP Tuning (`sysctl`)

Add to `/etc/sysctl.d/99-alvio-sfu.conf`:

```ini
net.core.rmem_max = 33554432
net.core.rmem_default = 1048576
net.core.wmem_max = 33554432
net.core.wmem_default = 1048576
net.core.netdev_max_backlog = 10000
net.ipv4.udp_mem = 262144 524288 1048576
fs.file-max = 2097152
```

Apply without rebooting:

```bash
sudo sysctl --system
```

Increase file descriptor limits in `/etc/security/limits.d/99-alvio.conf`:

```text
alvio soft nofile 1048576
alvio hard nofile 1048576
```

---

## 2. Common Issues

### Video is Black / Audio Silent (ICE Failed)
- Open **UDP port `7882`** on firewall / Docker (`"7882:7882/udp"`).
- Behind cloud NAT (AWS/GCP/VPS), configure public IP in `alvio-relay.toml`:
  ```toml
  [rtc]
  use_external_ip = true
  external_ip = "203.0.113.45"
  ```
- Inspect `chrome://webrtc-internals` for `candidate-pair` state.

### `401 Unauthorized` or `403 Forbidden` on `/api/*` or `/metrics`
- When `auth.provider` is `"jwt"` or `"api_key"`, send `Authorization: Bearer <token>` (or `?token=...`).
- For JWT auth, admin endpoints require `role` = `host` or `moderator`.

### `ffmpeg not found` in `alvio-relay doctor`
- Single-stream `webm` (`engine: "native_webm"`) works **without FFmpeg**.
- Install FFmpeg only if you need `mp4`, `hls`, `rtmp`, or `grid`/`speaker` layouts.

### Browser Blocks Camera / Microphone
- `getUserMedia` requires a Secure Context (`https://` or `http://localhost`). Put `alvio-relay` behind Caddy or Nginx TLS in production.

### WebSocket Upgrade Fails Behind Nginx
```nginx
proxy_http_version 1.1;
proxy_set_header Upgrade $http_upgrade;
proxy_set_header Connection "upgrade";
```

---

## 3. Useful Diagnostic Commands

```bash
# Validate config
cargo run -p alvio-relay -- check

# Dump redacted resolved config
cargo run -p alvio-relay -- config

# Check live Prometheus packet & room counters
curl -s http://localhost:7880/metrics | grep -E "alvio_packets|alvio_rooms_active|alvio_peers_active"
```
