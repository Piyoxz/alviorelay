# AlvioRelay Documentation Hub

Welcome to the official documentation hub for **AlvioRelay**.

> **Baru mulai (Bahasa Indonesia)?** Langsung buka **[PANDUAN_INDONESIA.md](PANDUAN_INDONESIA.md)**.
> **New here (English)?** Start with **[GETTING_STARTED.md](GETTING_STARTED.md)**.

---

## Start Here

| Guide | Audience | Summary |
| :--- | :--- | :--- |
| **[GETTING_STARTED.md](GETTING_STARTED.md)** | Everyone | Zero-to-live: run `alvio-relay`, run `doctor`, demo UI, Web SDK, JWT, recording, WHIP/WHEP |
| **[PANDUAN_INDONESIA.md](PANDUAN_INDONESIA.md)** | Pemula / Indonesia | Panduan lengkap berbahasa Indonesia (termasuk beda `alvio-core` vs `alvio-relay`) |
| **[CRATES_GUIDE.md](CRATES_GUIDE.md)** | Rust Developers | Decision tree & working examples for all 14 Cargo workspace crates |
| **[API_REFERENCE.md](API_REFERENCE.md)** | Integrators | Complete CLI, REST (`/api/*`), WHIP/WHEP, and WebSocket `SignalMessage` reference |

---

## Self-Hosting & Operations

| Guide | Summary |
| :--- | :--- |
| **[user-guide.md](user-guide.md)** | Non-technical self-hosting overview (Bahasa Indonesia) |
| **[deployment.md](deployment.md)** | Docker Compose, systemd, Caddy/Nginx TLS, firewall & NAT |
| **[observability.md](observability.md)** | Exact Prometheus `/metrics`, Grafana dashboard, `/health`, `/ready`, alerts |
| **[troubleshooting.md](troubleshooting.md)** | `alvio-relay doctor`, Linux `sysctl` UDP tuning, ICE/NAT & WebSocket debugging |

---

## Protocols, Media & Security

| Guide | Summary |
| :--- | :--- |
| **[protocol-spec.md](protocol-spec.md)** | JSON v1 WebSocket signaling envelope, all C→S and S→C messages |
| **[data-channels.md](data-channels.md)** | Messaging (`data_message`, reliable/unreliable), reactions, raise hand, E2EE chat |
| **[whip-guide.md](whip-guide.md)** | OBS/FFmpeg WHIP ingest (`/whip/*`) & sub-second WHEP playback (`/whep/*`) |
| **[webhooks-guide.md](webhooks-guide.md)** | Async events, `Alvio-Signature` (`sha256=HMAC("{ts}.{body}")`), replay defense |
| **[architecture.md](architecture.md)** | Control plane, Sans-I/O `str0m` hot path, hybrid egress, SVC, multi-node `RoomPipe` |
| **[status.md](status.md)** | Complete v0.4.0 feature matrix |

---

## Client SDK Guides

| Platform | Guide |
| :--- | :--- |
| **Web (TypeScript / JS)** | **[clients/web.md](clients/web.md)** |
| **Windows Desktop** | **[clients/windows.md](clients/windows.md)** |
| **macOS & Linux Desktop** | **[clients/desktop-unix.md](clients/desktop-unix.md)** |
| **Android** | **[clients/android.md](clients/android.md)** |
| **iOS** | **[clients/ios.md](clients/ios.md)** |
| **Flutter** | **[clients/flutter.md](clients/flutter.md)** |
| **React Native** | **[clients/react-native.md](clients/react-native.md)** |

---

## Try the Interactive Web Demo

```bash
python -m http.server 3000 --directory clients/web/demo
```

Open `http://localhost:3000`. It connects to `ws://localhost:7880/ws` if `alvio-relay` is running, or falls back to Interactive Demo Mode automatically.
