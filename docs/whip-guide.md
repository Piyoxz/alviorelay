# WHIP Ingest & WHEP Playback Guide

AlvioRelay (`alvio-ingress`) includes built-in support for both:
- **WHIP** (WebRTC-HTTP Ingestion Protocol) — push live streams from OBS Studio, vMix, or FFmpeg directly into a room.
- **WHEP** (WebRTC-HTTP Egress Protocol) — sub-second WebRTC Viewer playback directly from a room.

---

## 1. Enable Ingress in `alvio-relay.toml`

```toml
[ingress]
enabled = true
whip_port = 7885
# bearer_token = "replace-with-secret-token"
```

When `ingress.enabled = true`, `alvio-relay` mounts `/whip/*` and `/whep/*` on the main HTTP server port (`7880` by default).
If `ingress.bearer_token` is unset and `auth.provider = "api_key"`, `auth.secret_key` is used as the bearer token.

---

## 2. Endpoints

| Protocol | Method | Path | Content-Type | Response |
| :--- | :--- | :--- | :--- | :--- |
| **WHIP** | `POST` | `/whip/{room_id}` | `application/sdp` | `201 Created`, SDP Answer, `Location: /whip/resource/{id}`, `ETag` |
| **WHIP** | `PATCH` | `/whip/resource/{resource_id}` | `application/trickle-ice-sdpfrag` | `204 No Content` |
| **WHIP** | `DELETE` | `/whip/resource/{resource_id}` | — | Ends session & removes publisher |
| **WHEP** | `POST` | `/whep/{room_id}` | `application/sdp` | `201 Created`, SDP Answer (Viewer role), `Location: /whep/resource/{id}`, `ETag` |
| **WHEP** | `PATCH` | `/whep/resource/{resource_id}` | `application/trickle-ice-sdpfrag` | `204 No Content` |
| **WHEP** | `DELETE` | `/whep/resource/{resource_id}` | — | Ends viewer session |

---

## 3. OBS Studio Setup (WHIP)

1. Open **OBS Studio 30+** → **Settings** → **Stream**.
2. **Service**: `WHIP`.
3. **Server**: `http://localhost:7880/whip/live-stage` *(or `https://relay.yourdomain.com/whip/live-stage` in production)*.
4. **Bearer Token**: Your `ingress.bearer_token` (blank if disabled).
5. **Output**: CBR, `2500–6000 Kbps`, **Keyframe Interval `1s` or `2s`**, Tune `Low Latency` / `Zero Latency`.
6. Click **Start Streaming**.

---

## 4. Programmatic Curl Examples

### Publish via WHIP
```bash
curl -i -X POST "http://localhost:7880/whip/live-stage" \
  -H "Content-Type: application/sdp" \
  -H "Authorization: Bearer my-secret-token" \
  --data-binary @offer.sdp
```

### Play Back via WHEP
```bash
curl -i -X POST "http://localhost:7880/whep/live-stage" \
  -H "Content-Type: application/sdp" \
  -H "Authorization: Bearer my-secret-token" \
  --data-binary @viewer_offer.sdp
```

### Teardown Session
Use the `Location` header returned by `POST`:
```bash
curl -X DELETE "http://localhost:7880/whip/resource/{resource_id}" \
  -H "Authorization: Bearer my-secret-token"
```
