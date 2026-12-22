const KITTY_START = "\x1b_G";
// Kitty direct transfers use up to 4096 base64 characters per APC. Allow
// extra room for control fields, but never buffer an entire multi-APC image.
const MAX_PENDING = 8192;

// Restty may inject a synchronized-output reset after 1 s. If it lands in
// an APC, the remaining base64 becomes printable terminal text. Hold only
// the unfinished suffix, including a possible split introducer or ST.
export function createTerminalImageStream() {
  let pending = "";
  return (text: string): string => {
    const data = pending + text;
    pending = "";
    const trailingEsc = data.endsWith("\x1b");
    const end = data.length - Number(trailingEsc);
    const start = data.lastIndexOf("\x1b", end - 1);
    let cut = end;
    if (start >= 0 && data.length - start <= MAX_PENDING) {
      const tail = data.slice(start, end);
      if ((tail.startsWith(KITTY_START) || KITTY_START.startsWith(tail)) && !/[\x18\x1a\x9c]/.test(tail)) {
        cut = start;
      }
    }
    pending = data.slice(cut);
    return data.slice(0, cut);
  };
}
