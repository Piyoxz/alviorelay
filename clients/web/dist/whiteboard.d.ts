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
/**
 * Pure operation-based Collaborative Whiteboard engine supporting strokes, shapes,
 * highlighter, eraser, undo, clear, snapshot sync, and PNG export.
 */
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
    private drawPreviewStroke;
    private renderStroke;
    redraw(): void;
    exportPngDataUrl(): string | null;
}
//# sourceMappingURL=whiteboard.d.ts.map