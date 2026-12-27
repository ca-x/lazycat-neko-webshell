import type { TerminalPane } from '../types';
import type { TerminalServerEvent } from '../terminal-protocol';
import { webshellResizeMessage } from '../webshell-backend.ts';
import { localGrid, projectGrid, type Cursor, type Point, type Size } from './geometry.ts';
import { updatePaneTerminalSize } from './size.ts';
import { createViewportView, type Translate } from './view.ts';

type Layout = Extract<TerminalServerEvent, { type: 'viewport' }>;
export type TerminalViewport = ReturnType<typeof createViewport>;
const hook = Symbol.for('neko.viewport');
type Surface = HTMLElement & { [hook]?: {
  grid(canvas: HTMLCanvasElement, metrics: { cellW: number; cellH: number }, dpr: number): void;
  cursor(col: number, row: number): void;
} };

// Only a Provider advertising `viewport` participates. A legacy or independent
// transport continues to use Restty's adaptive grid without any CSS overrides.
export function applyTerminalViewport(pane: TerminalPane, layout: Layout, tr: Translate, canWrite: () => boolean) {
  if (!Number.isInteger(layout.cols) || layout.cols < 1 || layout.cols > 500
      || !Number.isInteger(layout.rows) || layout.rows < 1 || layout.rows > 200
      || typeof layout.owner !== 'boolean') return;
  if (!pane.viewport) {
    const canvas = pane.terminalCanvas;
    if (!canvas?.parentElement) return;
    pane.viewport = createViewport(pane, canvas, tr, canWrite);
  }
  pane.viewport.apply(layout);
}

function createViewport(pane: TerminalPane, initialCanvas: HTMLCanvasElement, tr: Translate, canWrite: () => boolean) {
  // Restty measures scrollback as host.scrollHeight - host.clientHeight.
  // Reserve exactly one sticky screen above its spacer regardless of zoom.
  const root: Surface = document.createElement('div');
  root.className = 'viewport-frame';
  initialCanvas.replaceWith(root);
  root.append(initialCanvas);
  let owner = false;
  let pinned = false;
  let socket: WebSocket | undefined;
  let canvas: HTMLCanvasElement | undefined;
  let cell: Size | undefined;
  let dpr = 1;
  let box = { width: root.clientWidth, height: root.clientHeight };
  let cursor: Cursor | undefined;
  let pan: Point = { x: 0, y: 0 };
  let follow = true;
  let zoom: number | 'fit' = 1;
  let scale = 1;
  let view: ReturnType<typeof createViewportView> | undefined;
  const createView = () => createViewportView(root, tr, {
    fit() { zoom = 'fit'; follow = false; redraw(); },
    follow() { zoom = 1; follow = true; redraw(); },
    zoom(delta) {
      zoom = Math.min(3, Math.max(.2, scale + delta * .2));
      if (zoom !== scale) {
        pan.x *= zoom / scale;
        pan.y *= zoom / scale;
      }
      redraw();
    },
    startPan() {
      if (zoom === 'fit') zoom = 1;
      follow = false;
      redraw();
    },
    drag(delta) {
      pan.x += delta.x;
      pan.y += delta.y;
      project();
    },
    take() {
      if (!pinned || pane.replaying || !canWrite() || !cell || socket !== pane.socket || socket?.readyState !== WebSocket.OPEN) return;
      const grid = localGrid(box, cell, dpr);
      if (grid) socket.send(webshellResizeMessage(grid.cols, grid.rows, true));
    },
  });
  function project() {
    if (!pinned || !canvas || !cell || !box.width || !box.height) return;
    const grid = { cols: pane.serverCols, rows: pane.serverRows };
    const placement = projectGrid(box, grid, cell, dpr, zoom, pan, follow ? cursor : undefined);
    scale = placement.scale;
    pan = { x: placement.x, y: placement.y };
    canvas.style.width = `${placement.width}px`;
    canvas.style.height = `${placement.height}px`;
    canvas.style.translate = `${-pan.x}px ${-pan.y}px`;
    if (cursor) {
      const x = (cursor.col + .5) * placement.width / grid.cols - pan.x;
      const y = (cursor.row + .5) * placement.height / grid.rows - pan.y;
      view?.avoidCursor(x > box.width - 100 && Math.abs(y - box.height / 2) < 35);
    }
  }
  function redraw() {
    if (!pinned) return;
    view ??= createView();
    project();
    view.update(`${pane.serverCols}×${pane.serverRows}`, `${pane.localCols}×${pane.localRows}`,
      scale, zoom === 'fit' ? 'fit' : follow ? 'follow' : 'manual', canWrite());
  }
  function measure() {
    if (!cell) return;
    const local = localGrid(box, cell, dpr);
    if (local) {
      pane.localCols = local.cols;
      pane.localRows = local.rows;
    }
    if (pinned) redraw();
  }
  const observer = new ResizeObserver(() => {
    box = { width: root.clientWidth, height: root.clientHeight };
    measure();
  });
  observer.observe(root);
  root[hook] = {
    grid(target, metrics, ratio) {
      if (canvas !== target || cell?.width !== metrics.cellW || cell?.height !== metrics.cellH || dpr !== ratio) {
        canvas = target;
        cell = { width: metrics.cellW, height: metrics.cellH };
        dpr = ratio;
        measure();
      }
      // Keep the logical grid stable even during font loading and display:none.
      // Don't reset a canvas when its backing size hasn't changed: it clears it.
      if (pinned || target.width < 2 * metrics.cellW || target.height < 2 * metrics.cellH) {
        const width = pane.serverCols * metrics.cellW;
        const height = pane.serverRows * metrics.cellH;
        if (target.width !== width) target.width = width;
        if (target.height !== height) target.height = height;
      } else {
        if (target.width > 500 * metrics.cellW) target.width = 500 * metrics.cellW;
        if (target.height > 200 * metrics.cellH) target.height = 200 * metrics.cellH;
      }
    },
    cursor(col, row) {
      if (!pinned || (cursor?.col === col && cursor.row === row)) return;
      cursor = { col, row };
      if (follow) project();
    },
  };
  function resetCanvas() {
    view?.dispose();
    view = undefined;
    if (!canvas) return;
    canvas.style.width = '';
    canvas.style.height = '';
    canvas.style.translate = '';
  }
  function refresh(force = false) {
    const next = !owner || !canWrite();
    if (next !== pinned || force) {
      pinned = next;
      if (pinned) updatePaneTerminalSize(pane, pane.serverCols, pane.serverRows);
      else resetCanvas();
      pane.term?.restty?.updateSize(true);
    }
    redraw();
  }
  return {
    get pinned() { return pinned; },
    apply(layout: Layout) {
      const initial = !socket || socket !== pane.socket;
      const changed = pane.serverCols !== layout.cols || pane.serverRows !== layout.rows;
      socket = pane.socket;
      owner = layout.owner;
      pane.serverCols = layout.cols;
      pane.serverRows = layout.rows;
      refresh(initial || (changed && pinned));
    },
    refresh,
    dispose() {
      observer.disconnect();
      delete root[hook];
      resetCanvas();
      const current = root.querySelector('canvas');
      if (current) root.replaceWith(current);
      else root.remove();
    },
  };
}
