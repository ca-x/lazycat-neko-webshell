import assert from 'node:assert/strict';
import test from 'node:test';
import { webshellResizeMessage } from '../webshell-backend.ts';
import { createWorkspacePaneLifetime } from '../workspace-pane-lifetime.ts';
import { localGrid, projectGrid } from './geometry.ts';
import { updatePaneTerminalSize } from './size.ts';

const grid = { cols: 160, rows: 45 };
const box = { width: 368, height: 272 };
const cell = { width: 16, height: 34 };
const origin = { x: 0, y: 0 };

test('local dimensions respect DPR, reject hidden surfaces and stay within the PTY limits', () => {
  assert.deepEqual(localGrid(box, cell, 2), { cols: 46, rows: 16 });
  assert.equal(localGrid({ ...box, height: 1 }, cell, 2), undefined);
  assert.deepEqual(localGrid({ width: 8000, height: 6000 }, cell, 2), { cols: 500, rows: 200 });
});

test('fit, pan and cursor following stay inside the projected grid without changing it', () => {
  const project = (zoom, pan, cursor) => projectGrid(box, grid, cell, 2, zoom, pan, cursor);
  const fit = project('fit', { x: 350, y: 140 });
  assert.equal(fit.width, box.width);
  assert.ok(fit.height < box.height);
  assert.deepEqual([fit.x, fit.y], [0, 0]);
  const tail = project(1, origin, { col: 159, row: 44 });
  assert.deepEqual([tail.x, tail.y], [1280 - box.width, 765 - box.height]);
  const pan = { x: 150, y: 22 };
  const stable = project(1, pan, { col: 30, row: 7 });
  assert.deepEqual([stable.x, stable.y], [150, 22]);
  const home = project(1, tail, { col: 0, row: 0 });
  assert.deepEqual([home.x, home.y], [0, 0]);
  const zoom = project(2, { x: -50, y: 9000 });
  assert.deepEqual([zoom.x, zoom.y], [0, 1530 - box.height]);
});

test('a pinned renderer and a stale workspace snapshot cannot replace local takeover dimensions', () => {
  const lifetime = createWorkspacePaneLifetime({ makePane: () => ({ term: {} }), initialCols: 80, initialRows: 24 });
  const tab = { id: 'tab', selector: 'app@one' };
  const snapshot = { id: 'pane', session_id: 'session', session_backend: 'webshell', cols: 80, rows: 24 };
  const pane = lifetime.restore(tab, snapshot);
  updatePaneTerminalSize(pane, 46, 16);
  pane.viewport = { pinned: true };
  pane.serverCols = grid.cols;
  pane.serverRows = grid.rows;
  updatePaneTerminalSize(pane, grid.cols, grid.rows);
  assert.equal(lifetime.restore(tab, snapshot, pane), pane);
  assert.deepEqual([pane.cols, pane.rows, pane.serverCols, pane.serverRows], [160, 45, 160, 45]);
  assert.deepEqual(pane.term, grid);
  assert.deepEqual([pane.localCols, pane.localRows], [46, 16]);
});

test('only an explicit layout transfer adds take_size to a resize frame', () => {
  assert.deepEqual(JSON.parse(webshellResizeMessage(46, 16)), { type: 'resize', cols: 46, rows: 16 });
  assert.deepEqual(JSON.parse(webshellResizeMessage(46, 16, true)), { type: 'resize', cols: 46, rows: 16, take_size: true });
});
