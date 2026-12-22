export type WhiteboardTool =
  | 'pen'
  | 'highlighter'
  | 'line'
  | 'rect'
  | 'circle'
  | 'text'
  | 'eraser'
  | 'laser';

export interface WhiteboardOp {
  id: string;
  peer_id: string;
  kind: string;
  payload: any;
  timestamp_ms: number;
}

export interface WhiteboardControllerOptions {
  maxHistory?: number;
}

export class AlvioWhiteboardController {
  private maxHistory: number;
  private ops: WhiteboardOp[] = [];
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private tool: WhiteboardTool = 'pen';
  private color = '#00e5ff';
  private width = 3;
  private drawing = false;
  private activePoints: Array<[number, number]> = [];
  private startPoint: [number, number] | null = null;
  private laserPoint: { x: number; y: number; color: string } | null = null;
  private laserTimer: ReturnType<typeof setTimeout> | null = null;
  private cleanupListeners: (() => void) | null = null;
  private opSeq = 0;

  constructor(options: WhiteboardControllerOptions = {}) {
    this.maxHistory = Math.max(1, options.maxHistory ?? 500);
  }

  public setTool(tool: WhiteboardTool): void {
    this.tool = tool;
  }

  public setColor(color: string): void {
    this.color = color;
  }

  public setWidth(width: number): void {
    this.width = Math.max(1, Math.min(32, width));
  }

  public getOps(): WhiteboardOp[] {
    return this.ops.slice();
  }

  public applyOp(op: WhiteboardOp): void {
    if (!op) return;
    if (op.kind === 'cursor') {
      return;
    }
    if (op.kind === 'laser') {
      const p = op.payload || {};
      if (typeof p.x === 'number' && typeof p.y === 'number') {
        this.laserPoint = { x: p.x, y: p.y, color: p.color || '#ff1744' };
        if (this.laserTimer) clearTimeout(this.laserTimer);
        this.laserTimer = setTimeout(() => {
          this.laserPoint = null;
          this.laserTimer = null;
          this.redraw();
        }, 1200);
        this.redraw();
      }
      return;
    }
    if (op.kind === 'clear') {
      this.ops = [];
      this.redraw();
      return;
    }
    if (op.kind === 'undo') {
      for (let i = this.ops.length - 1; i >= 0; i--) {
        if (this.ops[i].peer_id === op.peer_id) {
          this.ops.splice(i, 1);
          break;
        }
      }
      this.redraw();
      return;
    }
    this.ops.push(op);
    if (this.ops.length > this.maxHistory) {
      this.ops.splice(0, this.ops.length - this.maxHistory);
    }
    this.redraw();
  }

  public applySnapshot(ops: WhiteboardOp[]): void {
    this.ops = [];
    for (const op of ops || []) {
      if (op && op.kind !== 'cursor' && op.kind !== 'laser' && op.kind !== 'clear' && op.kind !== 'undo') {
        this.ops.push(op);
      }
    }
    if (this.ops.length > this.maxHistory) {
      this.ops.splice(0, this.ops.length - this.maxHistory);
    }
    this.redraw();
  }

  public undoLocal(peerId: string): WhiteboardOp {
    const op: WhiteboardOp = {
      id: `wb_${Date.now()}_${++this.opSeq}`,
      peer_id: peerId,
      kind: 'undo',
      payload: {},
      timestamp_ms: Date.now(),
    };
    this.applyOp(op);
    return op;
  }

  public clear(peerId: string): WhiteboardOp {
    const op: WhiteboardOp = {
      id: `wb_${Date.now()}_${++this.opSeq}`,
      peer_id: peerId,
      kind: 'clear',
      payload: {},
      timestamp_ms: Date.now(),
    };
    this.applyOp(op);
    return op;
  }

  public detachCanvas(): void {
    if (this.laserTimer) {
      clearTimeout(this.laserTimer);
      this.laserTimer = null;
    }
    if (this.cleanupListeners) {
      this.cleanupListeners();
      this.cleanupListeners = null;
    }
    this.canvas = null;
    this.ctx = null;
  }

  public attachCanvas(
    canvas: HTMLCanvasElement,
    peerId: string,
    onLocalOp: (op: WhiteboardOp) => void,
  ): void {
    this.detachCanvas();
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.redraw();

    const getPos = (evt: PointerEvent): [number, number] => {
      const rect = canvas.getBoundingClientRect();
      const scaleX = canvas.width / Math.max(1, rect.width);
      const scaleY = canvas.height / Math.max(1, rect.height);
      return [
        Math.round((evt.clientX - rect.left) * scaleX),
        Math.round((evt.clientY - rect.top) * scaleY),
      ];
    };

    const onDown = (evt: PointerEvent) => {
      evt.preventDefault();
      canvas.setPointerCapture?.(evt.pointerId);
      const pos = getPos(evt);
      if (this.tool === 'text') {
        const value = typeof window !== 'undefined' && typeof window.prompt === 'function'
          ? window.prompt('Masukkan teks papan tulis:')
          : null;
        if (value && value.trim()) {
          const op: WhiteboardOp = {
            id: `wb_${Date.now()}_${++this.opSeq}`,
            peer_id: peerId,
            kind: 'text',
            payload: {
              text: value.trim().slice(0, 200),
              x: pos[0],
              y: pos[1],
              color: this.color,
              width: this.width,
            },
            timestamp_ms: Date.now(),
          };
          this.applyOp(op);
          onLocalOp(op);
        }
        return;
      }
      if (this.tool === 'laser') {
        const op: WhiteboardOp = {
          id: `wb_${Date.now()}_${++this.opSeq}`,
          peer_id: peerId,
          kind: 'laser',
          payload: { x: pos[0], y: pos[1], color: this.color },
          timestamp_ms: Date.now(),
        };
        this.applyOp(op);
        onLocalOp(op);
        return;
      }
      this.drawing = true;
      this.startPoint = pos;
      this.activePoints = [pos];
    };

    const onMove = (evt: PointerEvent) => {
      const pos = getPos(evt);
      if (this.tool === 'laser' && (evt.buttons & 1)) {
        const op: WhiteboardOp = {
          id: `wb_${Date.now()}_${++this.opSeq}`,
          peer_id: peerId,
          kind: 'laser',
          payload: { x: pos[0], y: pos[1], color: this.color },
          timestamp_ms: Date.now(),
        };
        this.applyOp(op);
        onLocalOp(op);
        return;
      }
      if (!this.drawing) return;
      evt.preventDefault();
      if (this.tool === 'pen' || this.tool === 'highlighter' || this.tool === 'eraser') {
        this.activePoints.push(pos);
        this.redraw();
        this.drawPreviewStroke();
      } else if (this.tool === 'line' || this.tool === 'rect' || this.tool === 'circle') {
        this.redraw();
        this.drawPreviewShape(this.tool, this.startPoint, pos);
      }
    };

    const onUp = (evt: PointerEvent) => {
      if (!this.drawing || !this.startPoint) return;
      try {
        canvas.releasePointerCapture?.(evt.pointerId);
      } catch {
      }
      const end = getPos(evt);
      this.drawing = false;

      let op: WhiteboardOp | null = null;
      const base = {
        id: `wb_${Date.now()}_${++this.opSeq}`,
        peer_id: peerId,
        timestamp_ms: Date.now(),
      };

      if (this.tool === 'pen' || this.tool === 'highlighter' || this.tool === 'eraser') {
        if (this.activePoints.length >= 2) {
          op = {
            ...base,
            kind: 'stroke',
            payload: {
              color: this.tool === 'eraser' ? '#0b1120' : this.color,
              width: this.tool === 'highlighter' ? this.width * 3 : this.tool === 'eraser' ? this.width * 4 : this.width,
              alpha: this.tool === 'highlighter' ? 0.35 : 1,
              points: this.activePoints.slice(),
            },
          };
        }
      } else if (this.tool === 'line' || this.tool === 'rect' || this.tool === 'circle') {
        if (this.startPoint[0] !== end[0] || this.startPoint[1] !== end[1]) {
          op = {
            ...base,
            kind: this.tool,
            payload: {
              color: this.color,
              width: this.width,
              from: this.startPoint,
              to: end,
            },
          };
        }
      }

      this.activePoints = [];
      this.startPoint = null;
      if (op) {
        this.applyOp(op);
        onLocalOp(op);
      } else {
        this.redraw();
      }
    };

    canvas.addEventListener('pointerdown', onDown);
    canvas.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);

    this.cleanupListeners = () => {
      canvas.removeEventListener('pointerdown', onDown);
      canvas.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
  }

  private drawPreviewShape(
    kind: 'line' | 'rect' | 'circle',
    from: [number, number] | null,
    to: [number, number],
  ): void {
    if (!this.ctx || !from) return;
    const ctx = this.ctx;
    ctx.save();
    ctx.strokeStyle = this.color;
    ctx.lineWidth = this.width;
    if (kind === 'line') {
      ctx.beginPath();
      ctx.moveTo(from[0], from[1]);
      ctx.lineTo(to[0], to[1]);
      ctx.stroke();
    } else if (kind === 'rect') {
      ctx.strokeRect(from[0], from[1], to[0] - from[0], to[1] - from[1]);
    } else if (kind === 'circle') {
      const r = Math.hypot(to[0] - from[0], to[1] - from[1]);
      ctx.beginPath();
      ctx.arc(from[0], from[1], r, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.restore();
  }

  private drawPreviewStroke(): void {
    if (!this.ctx || this.activePoints.length < 2) return;
    this.renderStroke(this.ctx, {
      color: this.tool === 'eraser' ? '#0b1120' : this.color,
      width: this.tool === 'highlighter' ? this.width * 3 : this.tool === 'eraser' ? this.width * 4 : this.width,
      alpha: this.tool === 'highlighter' ? 0.35 : 1,
      points: this.activePoints,
    });
  }

  private renderStroke(ctx: CanvasRenderingContext2D, payload: any): void {
    const pts: Array<[number, number]> = payload?.points || [];
    if (pts.length < 2) return;
    ctx.save();
    ctx.globalAlpha = payload?.alpha ?? 1;
    ctx.strokeStyle = payload?.color || '#00e5ff';
    ctx.lineWidth = payload?.width || 3;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.beginPath();
    ctx.moveTo(pts[0][0], pts[0][1]);
    for (let i = 1; i < pts.length; i++) {
      ctx.lineTo(pts[i][0], pts[i][1]);
    }
    ctx.stroke();
    ctx.restore();
  }

  public redraw(): void {
    if (!this.ctx || !this.canvas) return;
    const ctx = this.ctx;
    ctx.save();
    ctx.fillStyle = '#0b1120';
    ctx.fillRect(0, 0, this.canvas.width, this.canvas.height);
    ctx.restore();

    for (const op of this.ops) {
      const p = op.payload || {};
      if (op.kind === 'stroke') {
        this.renderStroke(ctx, p);
      } else if (op.kind === 'line' && p.from && p.to) {
        ctx.save();
        ctx.strokeStyle = p.color || '#00e5ff';
        ctx.lineWidth = p.width || 3;
        ctx.beginPath();
        ctx.moveTo(p.from[0], p.from[1]);
        ctx.lineTo(p.to[0], p.to[1]);
        ctx.stroke();
        ctx.restore();
      } else if (op.kind === 'rect' && p.from && p.to) {
        ctx.save();
        ctx.strokeStyle = p.color || '#00e5ff';
        ctx.lineWidth = p.width || 3;
        ctx.strokeRect(p.from[0], p.from[1], p.to[0] - p.from[0], p.to[1] - p.from[1]);
        ctx.restore();
      } else if (op.kind === 'circle' && p.from && p.to) {
        const dx = p.to[0] - p.from[0];
        const dy = p.to[1] - p.from[1];
        const r = Math.hypot(dx, dy);
        ctx.save();
        ctx.strokeStyle = p.color || '#00e5ff';
        ctx.lineWidth = p.width || 3;
        ctx.beginPath();
        ctx.arc(p.from[0], p.from[1], r, 0, Math.PI * 2);
        ctx.stroke();
        ctx.restore();
      } else if (op.kind === 'text' && p.text) {
        ctx.save();
        ctx.fillStyle = p.color || '#f8fafc';
        ctx.font = `600 ${Math.max(14, (p.width || 3) * 5)}px Inter, sans-serif`;
        ctx.fillText(String(p.text), p.x || 20, p.y || 40);
        ctx.restore();
      }
    }

    if (this.laserPoint) {
      ctx.save();
      ctx.fillStyle = this.laserPoint.color;
      ctx.beginPath();
      ctx.arc(this.laserPoint.x, this.laserPoint.y, 7, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = 'rgba(255,255,255,0.85)';
      ctx.lineWidth = 2;
      ctx.stroke();
      ctx.restore();
    }
  }

  public exportPngDataUrl(): string | null {
    if (!this.canvas || typeof this.canvas.toDataURL !== 'function') return null;
    return this.canvas.toDataURL('image/png');
  }
}
