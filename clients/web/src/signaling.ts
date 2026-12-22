import { EventHandler, SignalEnvelope } from './types.js';

export class SignalingClient {
  private ws: WebSocket | null = null;
  private url: string = '';
  private token?: string;
  private clientVersion: string = 'web-0.4.0';
  private listeners: Map<string, Set<EventHandler>> = new Map();
  private pingIntervalTimer: any = null;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private isIntentionalClose: boolean = false;
  private reconnectAttempts: number = 0;
  private maxReconnectAttempts: number = 5;

  constructor() {}

  public on(event: string, handler: EventHandler): void {
    if (!this.listeners.has(event)) {
      this.listeners.set(event, new Set());
    }
    this.listeners.get(event)!.add(handler);
  }

  public off(event: string, handler: EventHandler): void {
    const set = this.listeners.get(event);
    if (set) {
      set.delete(handler);
    }
  }

  private emit(event: string, data?: any): void {
    const handlers = this.listeners.get(event);
    if (handlers) {
      for (const h of handlers) {
        try {
          h(data);
        } catch (err) {
          console.error(`[SignalingClient] Handler error on '${event}':`, err);
        }
      }
    }
  }

  public async connect(url: string, token?: string, clientVersion: string = 'web-0.4.0'): Promise<void> {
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
      } catch {
      }
      this.ws = null;
    }

    return new Promise((resolve, reject) => {
      let settled = false;
      let ws: WebSocket;
      try {
        ws = new WebSocket(url);
        this.ws = ws;
      } catch (err) {
        return reject(err);
      }

      ws.onopen = () => {
        if (this.ws !== ws) return;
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
        if (this.ws !== ws) return;
        try {
          const envelope: SignalEnvelope = JSON.parse(event.data);
          this.emit('message', envelope);
          if (envelope.type) {
            this.emit(envelope.type, envelope.payload);
          }
        } catch (err) {
          console.warn('[SignalingClient] Failed to parse signaling message:', err);
        }
      };

      ws.onerror = (err) => {
        if (this.ws !== ws) return;
        this.emit('error', err);
        if (!settled) {
          settled = true;
          reject(err instanceof Error ? err : new Error('[SignalingClient] WebSocket connection error'));
        }
      };

      ws.onclose = () => {
        if (this.ws !== ws) return;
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
              this.connect(this.url, this.token, this.clientVersion).catch(() => {});
            }
          }, backoff);
        }
      };
    });
  }

  public send(type: string, payload?: any): void {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      throw new Error('[SignalingClient] WebSocket is not connected');
    }

    const envelope: SignalEnvelope = {
      version: 1,
      id: `msg_${Math.random().toString(36).substring(2, 11)}`,
      type,
      payload,
    };

    this.ws.send(JSON.stringify(envelope));
  }

  private startHeartbeat(): void {
    this.stopHeartbeat();
    this.pingIntervalTimer = setInterval(() => {
      if (this.ws && this.ws.readyState === WebSocket.OPEN) {
        this.send('ping');
      }
    }, 15000);
  }

  private stopHeartbeat(): void {
    if (this.pingIntervalTimer) {
      clearInterval(this.pingIntervalTimer);
      this.pingIntervalTimer = null;
    }
  }

  private clearReconnectTimer(): void {
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  public close(): void {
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
