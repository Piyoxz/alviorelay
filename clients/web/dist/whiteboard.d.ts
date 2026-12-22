export type WhiteboardTool = 'pen' | 'highlighter' | 'line' | 'rect' | 'circle' | 'text' | 'eraser' | 'laser';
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
export declare class AlvioWhiteboardController {
    private maxHistory;
    private ops;
    private canvas;
    private ctx;
    private tool;
    private color;
    private width;
    private drawing;
    private activePoints;
    private startPoint;
    private laserPoint;
    private laserTimer;
    private cleanupListeners;
    private opSeq;
    constructor(options?: WhiteboardControllerOptions);
    setTool(tool: WhiteboardTool): void;
    setColor(color: string): void;
    setWidth(width: number): void;
    getOps(): WhiteboardOp[];
    applyOp(op: WhiteboardOp): void;
    applySnapshot(ops: WhiteboardOp[]): void;
    undoLocal(peerId: string): WhiteboardOp;
    clear(peerId: string): WhiteboardOp;
    detachCanvas(): void;
    attachCanvas(canvas: HTMLCanvasElement, peerId: string, onLocalOp: (op: WhiteboardOp) => void): void;
    private drawPreviewShape;
    private drawPreviewStroke;
    private renderStroke;
    redraw(): void;
    exportPngDataUrl(): string | null;
}
//# sourceMappingURL=whiteboard.d.ts.map