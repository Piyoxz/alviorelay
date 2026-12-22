# Observability & Monitoring Guide

AlvioRelay (`alvio-observe`) exposes lock-free atomic Prometheus metrics, live SFU stats JSON, and Kubernetes-ready health probes out of the box.

---

## 1. Endpoints

| Endpoint | Method | Auth | Format |
| :--- | :--- | :--- | :--- |
| `/health` | `GET` | Public | JSON liveness status |
| `/ready` | `GET` | Public | JSON readiness status (`503` while draining) |
| `/metrics` | `GET` | Admin when auth enabled | Prometheus OpenMetrics text (`text/plain; version=0.0.4`) |
| `/api/sfu/stats` | `GET` | Admin when auth enabled | Live SFU engine stats JSON |

When `auth.provider` is `"jwt"` or `"api_key"`, scrape `/metrics` with `Authorization: Bearer <token>` (or `?token=...`). For JWT auth, the token must carry `host` or `moderator` role.

---

## 2. Prometheus Metric Catalog (Exact Exported Names)

### Counters
| Metric | Description |
| :--- | :--- |
| `alvio_packets_in_total` | Total incoming media RTP packets received |
| `alvio_packets_out_total` | Total media RTP packets forwarded to subscribers |
| `alvio_packets_dropped_total` | Total media packets dropped due to buffer limits or congestion |
| `alvio_bytes_in_total` | Total incoming media bytes received |
| `alvio_bytes_out_total` | Total outgoing media bytes forwarded |
| `alvio_nack_requests_total` | Total NACK packet retransmission requests handled |
| `alvio_pli_requests_total` | Total Picture Loss Indication (PLI) keyframe requests handled |
| `alvio_data_packets_total` | Total WebRTC DataChannel packets routed |
| `alvio_webhooks_dispatched_total` | Total outbound webhook notifications dispatched |
| `alvio_webhooks_delivered_total` | Total outbound webhook notifications successfully delivered |

### Gauges
| Metric | Description |
| :--- | :--- |
| `alvio_rooms_active` | Number of active media rooms currently in memory |
| `alvio_peers_active` | Number of active connected peers across all rooms |
| `alvio_tracks_active` | Number of active media tracks currently published |
| `alvio_recordings_active` | Number of egress recording sessions currently active |
| `alvio_whip_sessions_active` | Number of WHIP broadcast sessions currently publishing |

---

## 3. Grafana Dashboard

Template path:

```text
deploy/grafana/dashboards/alvio-overview.json
```

When running `docker compose up -d`, Grafana starts at `http://localhost:3001` with the dashboard pre-loaded.

---

## 4. Recommended Alerting Rules

```yaml
groups:
  - name: alvio_relay_alerts
    rules:
      - alert: AlvioPacketDropRateHigh
        expr: |
          rate(alvio_packets_dropped_total[2m])
          /
          clamp_min(rate(alvio_packets_in_total[2m]), 1) > 0.05
        for: 2m
        labels:
          severity: warning
        annotations:
          summary: "Elevated packet drop ratio on {{ $labels.instance }}"
          description: "Dropped RTP packet ratio exceeded 5% for 2 minutes."

      - alert: AlvioNodeDown
        expr: up{job="alvio-relay"} == 0
        for: 30s
        labels:
          severity: critical
        annotations:
          summary: "AlvioRelay server is down"
```
