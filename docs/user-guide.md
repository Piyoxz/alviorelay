# Panduan Pengguna & Operator AlvioRelay

> Panduan ringkas untuk self-hoster tanpa perlu menulis kode Rust. Untuk panduan lengkap fitur meeting, SDK, WHIP/WHEP, dan `alvio-core`, lihat **[PANDUAN_INDONESIA.md](PANDUAN_INDONESIA.md)**.

---

## 1. Apa itu AlvioRelay?

AlvioRelay adalah **server WebRTC SFU self-hosted** (seperti mesin di balik Zoom/Google Meet) yang:
1. Berjalan di server kamu sendiri (tanpa vendor lock-in).
2. **Zero Mandatory Database** — tidak perlu PostgreSQL, MySQL, atau Redis.
3. Ditulis **100% pure Rust** (`str0m` Sans-I/O) dengan konsumsi RAM sangat hemat.

## 2. Jalankan dalam 60 Detik

### Docker Compose (Server + Prometheus + Grafana)
```bash
docker compose up -d
curl http://localhost:7880/health
```

### Dari Source (Cargo)
```bash
cargo run -p alvio-relay -- doctor
cargo run -p alvio-relay -- check
cargo run -p alvio-relay -- start
```

## 3. File `alvio-relay.toml` Minimal

```toml
[server]
node_id = "alvio-node-01"
bind_address = "0.0.0.0"
http_port = 7880
ws_port = 7880
log_level = "info"

[rtc]
udp_port = 7882
use_external_ip = false
# external_ip = "203.0.113.45" # aktifkan jika di VPS/cloud
ice_servers = [{ urls = ["stun:stun.l.google.com:19302"] }]

[auth]
provider = "no_auth" # ubah ke "jwt" atau "api_key" untuk produksi

[egress]
enabled = false
storage_backend = "local"
local_storage_dir = "./recordings"

[ingress]
enabled = false
whip_port = 7885
```

> **Firewall VPS**: buka **TCP `7880`** (HTTP/WS/API/WHIP/WHEP) dan **UDP `7882`** (WebRTC media).

## 4. Coba Demo Web UI

```bash
python -m http.server 3000 --directory clients/web/demo
```

Buka `http://localhost:3000` di browser.

## 5. Langkah Berikutnya
- Panduan lengkap Bahasa Indonesia: **[PANDUAN_INDONESIA.md](PANDUAN_INDONESIA.md)**
- Referensi semua endpoint & WebSocket: **[API_REFERENCE.md](API_REFERENCE.md)**
- Pasang TLS/HTTPS (Caddy/Nginx): **[deployment.md](deployment.md)**
- Monitoring Grafana & Prometheus: **[observability.md](observability.md)**
- Solusi masalah umum: **[troubleshooting.md](troubleshooting.md)**
