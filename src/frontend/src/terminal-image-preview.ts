import { createElement, Maximize, Minus, Plus, X } from "lucide";
import { translate, type MessageKey } from "./i18n";
import "./terminal-image-preview.css";

type Slice = {
  dx: number;
  dy: number;
  dw: number;
  dh: number;
  imageWidth: number;
  imageHeight: number;
  source: CanvasImageSource;
};
const drawPlan = Symbol.for("neko.kitty.drawPlan");
type TerminalCanvas = HTMLCanvasElement & { [drawPlan]?: { overlay: Slice[]; underlay: Slice[] } };

function imageAt(canvas: TerminalCanvas, event: MouseEvent) {
  const plan = canvas[drawPlan];
  if (!plan) return;
  const rect = canvas.getBoundingClientRect();
  const x = ((event.clientX - rect.left) * canvas.width) / rect.width;
  const y = ((event.clientY - rect.top) * canvas.height) / rect.height;
  for (const layer of [plan.overlay, plan.underlay]) {
    for (let i = layer.length - 1; i >= 0; i--) {
      const item = layer[i];
      if (x >= item.dx && x < item.dx + item.dw && y >= item.dy && y < item.dy + item.dh) return item;
    }
  }
}

export function bindTerminalImagePreview(root: HTMLElement) {
  let dialog: HTMLDialogElement | undefined;
  function open(event: MouseEvent) {
    if (event.button !== 0 || !(event.target instanceof HTMLCanvasElement)) return;
    const image = imageAt(event.target, event);
    if (!image || dialog?.open) return;
    const next = preview(image);
    if (!next) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    dialog = next;
  }
  root.addEventListener("dblclick", open, true);
  return () => {
    root.removeEventListener("dblclick", open, true);
    dialog?.close();
  };
}

function preview(image: Slice) {
  const { imageWidth: width, imageHeight: height } = image;
  if (!width || !height || width * height > 32 * 1024 * 1024) return;
  // Restty can evict its bitmap while the terminal continues to receive output.
  const copy = document.createElement("canvas");
  copy.width = width;
  copy.height = height;
  const context = copy.getContext("2d");
  if (!context) return;
  try {
    context.drawImage(image.source, 0, 0);
  } catch {
    return;
  }

  const tr = (key: MessageKey) =>
    translate(document.documentElement.lang.startsWith("zh") ? "zh-CN" : "en", key);
  const dialog = document.createElement("dialog");
  dialog.className = "terminal-image-preview";
  dialog.setAttribute("aria-label", tr("imagePreview.title"));
  const stage = document.createElement("div");
  stage.append(copy);
  const bar = document.createElement("header");
  const size = document.createElement("span");
  size.textContent = `${width} × ${height}`;
  const scale = document.createElement("output");
  bar.append(size);
  dialog.append(bar, stage);
  let zoom = 1;
  let fitted = true;
  function resize(value?: number) {
    const { clientWidth: w, clientHeight: h } = stage;
    const centerX = (stage.scrollLeft + w / 2) / Math.max(w, width * zoom);
    const centerY = (stage.scrollTop + h / 2) / Math.max(h, height * zoom);
    fitted = value === undefined;
    zoom = value === undefined ? Math.min(w / width, h / height) : Math.max(0.01, Math.min(32, value));
    copy.style.width = `${width * zoom}px`;
    copy.style.height = `${height * zoom}px`;
    stage.scrollLeft = centerX * width * zoom - w / 2;
    stage.scrollTop = centerY * height * zoom - h / 2;
    scale.textContent = `${Math.round(zoom * 100)}%`;
  }
  function button(key: MessageKey, icon: typeof Plus | string, action: () => void) {
    const item = document.createElement("button");
    item.type = "button";
    item.title = tr(key);
    item.setAttribute("aria-label", item.title);
    item.append(typeof icon === "string" ? icon : createElement(icon));
    item.onclick = action;
    bar.append(item);
  }
  button("imagePreview.out", Minus, () => resize(zoom / 1.25));
  bar.append(scale);
  button("imagePreview.in", Plus, () => resize(zoom * 1.25));
  button("imagePreview.actual", "1:1", () => resize(1));
  button("imagePreview.fit", Maximize, () => resize());
  button("action.close", X, () => dialog.close());
  stage.onclick = (event) => {
    if (event.target === stage) dialog.close();
  };
  copy.ondblclick = () => resize(fitted ? 1 : undefined);
  stage.onwheel = (event) => {
    event.preventDefault();
    resize(zoom * Math.exp(-Math.max(-200, Math.min(200, event.deltaY)) / 500));
  };
  copy.onpointerdown = (event) => {
    if (event.pointerType === "mouse" && event.button === 0) copy.setPointerCapture(event.pointerId);
  };
  copy.onpointermove = (event) => {
    if (copy.hasPointerCapture(event.pointerId) && event.pointerType === "mouse")
      stage.scrollBy(-event.movementX, -event.movementY);
  };
  const observer = new ResizeObserver(() => {
    if (fitted) resize();
  });
  dialog.onclose = () => {
    observer.disconnect();
    copy.width = copy.height = 0;
    dialog.remove();
  };
  document.body.append(dialog);
  dialog.showModal();
  resize();
  observer.observe(stage);
  return dialog;
}
