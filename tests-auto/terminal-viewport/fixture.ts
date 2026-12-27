import { createPaneTerminal } from '/project/src/frontend/src/terminal-options.ts';
import { createPaneTransport } from '/project/src/frontend/src/pane-transport.ts';
import { capturePaneTerminalDom } from '/project/src/frontend/src/terminal-dom.ts';
import { applyTerminalViewport } from '/project/src/frontend/src/terminal-viewport/controller.ts';
import { updatePaneTerminalSize } from '/project/src/frontend/src/terminal-viewport/size.ts';
import { webshellResizeMessage } from '/project/src/frontend/src/webshell-backend.ts';
import { translate } from '/project/src/frontend/src/i18n.ts';

const params = new URLSearchParams(location.search);
const cols = Number(params.get('cols')), rows = Number(params.get('rows'));
const mount = document.querySelector('main');
const pane = { mount, cols, rows, localCols: cols, localRows: rows, replaying: true };
const errors = [], layouts = [], grids = [], inputs = [];
let output = '', cellW = 8, cellH = 17, writable = !params.has('single');
function size(cols, rows) {
  mount.style.width = `${cols * cellW}px`;
  mount.style.height = `${rows * cellH}px`;
}
size(cols, rows);
const transport = createPaneTransport(pane, {
  updateSize: updatePaneTerminalSize,
  openSocket() {},
  sendInput(_, text) {
    inputs.push(text);
    if (!writable || pane.replaying) return false;
    pane.socket.send(new TextEncoder().encode(text));
    return true;
  },
  resize(pane, cols, rows) {
    if (layouts.length) grids.push([cols, rows]);
    if (pane.viewport?.pinned || !writable) return false;
    updatePaneTerminalSize(pane, cols, rows);
    pane.socket.send(webshellResizeMessage(cols, rows));
    return true;
  },
});
const fonts = [{ url: '/fonts/preinstalled/FiraCode-Regular.ttf', name: 'Test mono' }];
const term = createPaneTerminal({ cols, rows, fonts, fontSize: 14, fontLigatures: false, fontHinting: true,
  fontHintTarget: 'normal', scrollbackLimit: 1000, touchSelectionMode: 'long-press', transport,
  forwardTerminalReplies: false, beforeInput: ({ text }) => text, contextMenuItems: () => [],
  searchClearButtonText: 'Clear', searchPlaceholder: 'Search', onDomReady: dom => capturePaneTerminalDom(pane, dom),
  onGridSize: (cols, rows) => updatePaneTerminalSize(pane, cols, rows),
});
pane.term = term;
term.open(mount);
await term.restty.setFonts(fonts);
while (term.restty.activePane().getBackend() === 'none') await new Promise(r => setTimeout(r, 20));
term.restty.resize(cols, rows);
cellW = pane.terminalCanvas.width / cols / devicePixelRatio;
cellH = pane.terminalCanvas.height / rows / devicePixelRatio;
size(cols, rows);
term.restty.updateSize(true);
const query = `cols=${cols}&rows=${rows}${params.has('single') ? '&control_mode=single' : ''}`;
const socket = new WebSocket(`${location.hash.slice(1)}?${query}`);
pane.socket = socket;
socket.binaryType = 'arraybuffer';
socket.onopen = () => term.restty.connectPty('fixture');
const decoder = new TextDecoder();
socket.onmessage = ({ data }) => {
  if (typeof data === 'string') {
    const msg = JSON.parse(data);
    if (msg.type === 'viewport') {
      layouts.push(msg);
      applyTerminalViewport(pane, msg, (key, args) => translate('zh-CN', key, args), () => writable);
    }
    if (msg.type === 'control-state') { writable = msg.controller; pane.viewport?.refresh(); }
    if (msg.type === 'replay-complete') pane.replaying = false;
    if (msg.type === 'error') errors.push(msg.message);
  } else {
    const text = decoder.decode(data, { stream: true });
    output += text;
    transport.notifyData(text);
  }
};
socket.onerror = () => errors.push('WebSocket error');
window.fixture = {
  size, layouts, errors, grids, inputs,
  get ready() { return !pane.replaying; },
  get output() { return output; },
  get writable() { return writable; },
  get scroll() {
    const host = mount.querySelector('.restty-native-scroll-host');
    return { range: host.scrollHeight - host.clientHeight, top: host.scrollTop,
      spacer: host.querySelector('.restty-native-scroll-spacer').offsetHeight };
  },
  send: text => transport.sendInput(text),
  raw: text => socket.send(text),
  font: px => term.restty.setFontSize(px),
  get state() {
    const rect = pane.terminalCanvas.getBoundingClientRect();
    const ime = pane.terminalImeInput.getBoundingClientRect();
    return { errors, layouts, grids, pinned: pane.viewport?.pinned, local: [pane.localCols, pane.localRows],
      grid: [term.cols, term.rows], backing: [pane.terminalCanvas.width, pane.terminalCanvas.height],
      canvas: [rect.x, rect.y, rect.width, rect.height], box: [mount.clientWidth, mount.clientHeight],
      ime: [ime.x, ime.y], output: output.slice(-600), writable, ready: !pane.replaying };
  },
};
