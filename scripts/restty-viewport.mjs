// Restty 0.3.2 derives its WASM grid from canvas pixels on font, DPR and
// container changes. Intercept *before* that resize: resizing back afterwards
// cannot undo a reflow. Use the same cursor that positions the IME, not a
// second VT parser. Both hooks are optional per surface, including in dev.
export function resttyViewportPlugin() {
  const before = (anchor, hook) => [anchor, `${hook}\n    ${anchor}`];
  const hooks = [
    before('const cols = Math.max(1, Math.floor(canvas.width / metrics.cellW));',
      'canvas.parentElement?.[Symbol.for("neko.viewport")]?.grid(canvas, metrics, getCurrentDpr());'),
    before('const rect = canvas.getBoundingClientRect();\n    const { cols, rows } = getGridState();\n    const fallbackScale',
      'canvas.parentElement?.[Symbol.for("neko.viewport")]?.cursor(cursor.col, cursor.row);'),
    // The runtime flag only covers WASM. Also disable the JS OutputFilter's
    // automatic replies on server-authoritative surfaces, including replay.
    // MouseController shares replySink but must still forward user input.
    before('getCursorPosition: resolveCursorForCpr,\n    sendReply: (data) => {', 'forwardTerminalReplies,'),
    ['sendReply: replySink,\n    mouse,', 'sendReply: options.forwardTerminalReplies === false ? () => {} : replySink,\n    mouse,'],
    ['onClipboardRead: options.onClipboardRead,',
      'onClipboardRead: options.forwardTerminalReplies === false ? undefined : options.onClipboardRead,'],
  ];
  let found = false;
  return {
    name: 'neko-restty-viewport',
    enforce: 'pre',
    transform(code, id, options) {
      if (!id.includes('/restty/dist/') || !code.includes(hooks[0][0])) return;
      const source = options?.magicString;
      for (const [anchor, replacement] of hooks) {
        const start = code.indexOf(anchor);
        if (start < 0 || start !== code.lastIndexOf(anchor)) this.error('Ambiguous or missing Restty viewport hook');
        if (source) source.overwrite(start, start + anchor.length, replacement);
        else code = code.replace(anchor, replacement);
      }
      found = true;
      return source ? { code: source.toString(), map: source.generateMap({ hires: 'boundary' }) } : code;
    },
    generateBundle() {
      if (!found) this.error('Restty renderer changed. Check terminal viewport integration.');
    },
  };
}
