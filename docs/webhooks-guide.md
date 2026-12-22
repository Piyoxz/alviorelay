# Webhook & Security Guide

AlvioRelay delivers asynchronous room, peer, track, and egress recording events using `alvio-hooks` with bounded queueing, concurrency limiting (`Semaphore(16)`), exponential backoff retries (up to 3 attempts on 5xx/network errors), and HMAC-SHA256 signing.

---

## 1. Configuration (`alvio-relay.toml`)

```toml
[webhooks]
enabled = true
endpoint_url = "https://api.yourcompany.com/webhooks/alvio"
secret = "super-secret-hmac-key-change-in-production"
```

Environment variable overrides:
- `ALVIO_WEBHOOKS_ENABLED=true`
- `ALVIO_WEBHOOK_URL=https://api.yourcompany.com/webhooks/alvio`
- `ALVIO_WEBHOOK_SECRET=super-secret-hmac-key-change-in-production`

*(Note: `url` is also accepted as a TOML alias for `endpoint_url`.)*

---

## 2. HTTP Headers & Signature Formula

Every webhook `POST` request sends:

| Header | Example / Format |
| :--- | :--- |
| `Content-Type` | `application/json` |
| `User-Agent` | `AlvioRelay-Webhooks/0.4.0` |
| `Alvio-Event-Id` | `evt_0193abcdef...` |
| `Alvio-Timestamp` | Unix epoch seconds, e.g. `1774003200` |
| `Alvio-Signature` | `sha256=<lowercase_hex>` |

Signature formula (`WebhookSigner::sign`):

```text
HMAC-SHA256(secret, "{Alvio-Timestamp}.{raw_utf8_request_body}")
```

Formatted as `sha256={hex_digest}`.

Always reject timestamps where `abs(now_unix_secs - Number(Alvio-Timestamp)) > 300` (5 minutes) to prevent replay attacks.

---

## 3. Verification Examples

### Node.js / TypeScript (Express)

```typescript
import crypto from 'crypto';
import express from 'express';

const app = express();
app.use(express.raw({ type: 'application/json' }));

const WEBHOOK_SECRET = process.env.ALVIO_WEBHOOK_SECRET || '';

app.post('/webhooks/alvio', (req, res) => {
  const sigHeader = String(req.headers['alvio-signature'] || '');
  const timestamp = String(req.headers['alvio-timestamp'] || '');

  if (!sigHeader.startsWith('sha256=') || !timestamp) {
    return res.status(401).send('Missing security headers');
  }

  const now = Math.floor(Date.now() / 1000);
  if (Math.abs(now - Number(timestamp)) > 300) {
    return res.status(401).send('Timestamp expired');
  }

  const hmac = crypto.createHmac('sha256', WEBHOOK_SECRET);
  hmac.update(`${timestamp}.`);
  hmac.update(req.body);
  const expected = hmac.digest('hex');
  const provided = sigHeader.slice('sha256='.length);

  const a = Buffer.from(provided, 'hex');
  const b = Buffer.from(expected, 'hex');
  if (a.length !== b.length || !crypto.timingSafeEqual(a, b)) {
    return res.status(403).send('Invalid HMAC signature');
  }

  const event = JSON.parse(req.body.toString('utf8'));
  console.log('Verified event:', event.id, event.event, event.payload);
  res.status(200).json({ received: true });
});
```

### Python (FastAPI)

```python
import hashlib
import hmac
import time
from fastapi import FastAPI, HTTPException, Request

app = FastAPI()
WEBHOOK_SECRET = b"super-secret-hmac-key-change-in-production"

@app.post("/webhooks/alvio")
async def handle_alvio_webhook(request: Request):
    sig_header = request.headers.get("alvio-signature", "")
    timestamp = request.headers.get("alvio-timestamp", "")

    if not sig_header.startswith("sha256=") or not timestamp:
        raise HTTPException(status_code=401, detail="Missing security headers")

    if abs(time.time() - int(timestamp)) > 300:
        raise HTTPException(status_code=401, detail="Timestamp expired")

    raw_body = await request.body()
    signed_payload = timestamp.encode("utf-8") + b"." + raw_body
    expected = "sha256=" + hmac.new(WEBHOOK_SECRET, signed_payload, hashlib.sha256).hexdigest()

    if not hmac.compare_digest(sig_header, expected):
        raise HTTPException(status_code=403, detail="Invalid HMAC signature")

    event = await request.json()
    return {"status": "ok", "id": event.get("id"), "event": event.get("event")}
```

### Rust (`alvio-hooks`)

```rust
use alvio_hooks::WebhookSigner;

let signer = WebhookSigner::new("super-secret-hmac-key-change-in-production")?;
signer.verify(timestamp, raw_body, sig_header, Some(WebhookSigner::DEFAULT_TOLERANCE_SECS))?;
```

---

## 4. Event Envelope & Event Types

Envelope schema (`WebhookEvent`):

```json
{
  "id": "evt_71932a1",
  "event": "recording_completed",
  "timestamp": 1774006800,
  "payload": {
    "session_id": "rec_123",
    "room_id": "classroom-101",
    "duration_secs": 3600,
    "bytes_captured": 451920384,
    "packets_captured": 192341
  }
}
```

Supported `event` values (`WebhookEventType`):
- `room_created` (`room_id`)
- `room_destroyed` (`room_id`, `duration_secs`)
- `peer_joined` (`room_id`, `peer_id`, `name`, `metadata`)
- `peer_left` (`room_id`, `peer_id`, `duration_secs`, `reason`)
- `track_published` (`room_id`, `peer_id`, `track_id`, `kind`)
- `track_unpublished` (`room_id`, `peer_id`, `track_id`)
- `recording_started` (`session_id`, `room_id`, `destination_path`)
- `recording_completed` (`session_id`, `room_id`, `duration_secs`, `bytes_captured`, `packets_captured`)
- `egress_failed` (`session_id`, `room_id`, `reason`)
