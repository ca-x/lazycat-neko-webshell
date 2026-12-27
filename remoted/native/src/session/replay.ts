import { Buffer } from "buffer";

// Fixed VT fixture. These are bytes to display, never commands to execute.
export const layout = { cols: 100, rows: 30 } as const;
export const shell = Buffer.from(
  "\x1b[1m小橘终端\x1b[0m\r\n\r\n" +
  "\x1b[32m$\x1b[0m stty size\r\n" +
  `${layout.rows} ${layout.cols}\r\n` +
  "\x1b[32m$\x1b[0m printf '你好，世界！\\n'\r\n你好，世界！\r\n" +
  "\x1b[32m$\x1b[0m \x1b[6n\x1b[c",
  "utf8",
);
export const enter = Buffer.from(
  "\x1b[?1049h\x1b[H\x1b[1;36m终端尺寸检查\x1b[0m\r\n\r\n" +
  "调整窗口大小，检查右下角的标记是否仍可见。" +
  `\x1b[${layout.rows};${layout.cols - 6}H\x1b[7m ${layout.cols}x${layout.rows}\x1b[0m`,
  "utf8",
);
export const leave = Buffer.from("\x1b[?1049l", "utf8");
