"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.SignalingClient = void 0;
class SignalingClient {
    ws = null;
    url = '';
    token;
    clientVersion = 'web-0.4.0';
    listeners = new Map();
    pingIntervalTimer = null;
    reconnectTimer = null;
    isIntentionalClose = false;
    reconnectAttempts = 0;
    maxReconnectAttempts = 5;
    constructor() { }
    on(event, handler) {
        if (!this.listeners.has(event)) {
            this.listeners.set(event, new Set());
        }
        this.listeners.get(event).add(handler);
    }
    off(event, handler) {
        const set = this.listeners.get(event);
        if (set) {
            set.delete(handler);
        }
    }
    emit(event, data) {
        const handlers = this.listeners.get(event);
        if (handlers) {
            for (const h of handlers) {
                try {
                    h(data);
                }
                catch (err) {
                    console.error(`[SignalingClient] Handler error on '${event}':`, err);
                }
            }
        }
    }
    async connect(url, token, clientVersion = 'web-0.4.0') {
        this.url = url;
        this.token = token;
        this.clientVersion = clientVersion;
        this.isIntentionalClose = false;
        this.clearReconnectTimer();
        if (this.ws) {
            const prev = this.ws;
            prev.onopen = null;
            prev.onmessage = null;
            prev.onerror = null;
            prev.onclose = null;
            try {
                prev.close();
            }
            catch {
            }
            this.ws = null;
        }
        return new Promise((resolve, reject) => {
            let settled = false;
            let ws;
            try {
                ws = new WebSocket(url);
                this.ws = ws;
            }
            catch (err) {
                return reject(err);
            }
            ws.onopen = () => {
                if (this.ws !== ws)
                    return;
                settled = true;
                this.reconnectAttempts = 0;
                this.startHeartbeat();
                this.send('connect', {
                    token: this.token,
                    client_version: this.clientVersion,
                });
                this.emit('open');
                resolve();
            };
            ws.onmessage = (event) => {
                if (this.ws !== ws)
                    return;
                try {
                    const envelope = JSON.parse(event.data);
                    this.emit('message', envelope);
                    if (envelope.type) {
                        this.emit(envelope.type, envelope.payload);
                    }
                }
                catch (err) {
                    console.warn('[SignalingClient] Failed to parse signaling message:', err);
                }
            };
            ws.onerror = (err) => {
                if (this.ws !== ws)
                    return;
                this.emit('error', err);
                if (!settled) {
                    settled = true;
                    reject(err instanceof Error ? err : new Error('[SignalingClient] WebSocket connection error'));
                }
            };
            ws.onclose = () => {
                if (this.ws !== ws)
                    return;
                this.stopHeartbeat();
                this.ws = null;
                this.emit('close');
                if (!settled) {
                    settled = true;
                    reject(new Error('[SignalingClient] WebSocket closed before opening'));
                }
                if (!this.isIntentionalClose && this.reconnectAttempts < this.maxReconnectAttempts) {
                    this.reconnectAttempts++;
                    const backoff = Math.min(1000 * Math.pow(2, this.reconnectAttempts), 10000);
                    this.emit('reconnecting', { attempt: this.reconnectAttempts, delayMs: backoff });
                    this.clearReconnectTimer();
                    this.reconnectTimer = setTimeout(() => {
                        this.reconnectTimer = null;
                        if (!this.isIntentionalClose) {
                            this.connect(this.url, this.token, this.clientVersion).catch(() => { });
                        }
                    }, backoff);
                }
            };
        });
    }
    send(type, payload) {
        if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
            throw new Error('[SignalingClient] WebSocket is not connected');
        }
        const envelope = {
            version: 1,
            id: `msg_${Math.random().toString(36).substring(2, 11)}`,
            type,
            payload,
        };
        this.ws.send(JSON.stringify(envelope));
    }
    startHeartbeat() {
        this.stopHeartbeat();
        this.pingIntervalTimer = setInterval(() => {
            if (this.ws && this.ws.readyState === WebSocket.OPEN) {
                this.send('ping');
            }
        }, 15000);
    }
    stopHeartbeat() {
        if (this.pingIntervalTimer) {
            clearInterval(this.pingIntervalTimer);
            this.pingIntervalTimer = null;
        }
    }
    clearReconnectTimer() {
        if (this.reconnectTimer !== null) {
            clearTimeout(this.reconnectTimer);
            this.reconnectTimer = null;
        }
    }
    close() {
        this.isIntentionalClose = true;
        this.clearReconnectTimer();
        this.stopHeartbeat();
        if (this.ws) {
            const ws = this.ws;
            this.ws = null;
            ws.onopen = null;
            ws.onmessage = null;
            ws.onerror = null;
            ws.onclose = null;
            ws.close();
        }
    }
}
exports.SignalingClient = SignalingClient;
//# sourceMappingURL=signaling.js.map