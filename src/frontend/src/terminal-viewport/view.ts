import type { MessageKey } from '../i18n';
import type { Point } from './geometry.ts';
import './view.css';

export type Translate = (key: MessageKey, values?: Record<string, string | number>) => string;

export function createViewportView(root: HTMLElement, tr: Translate, actions: {
  zoom(delta: number): void;
  fit(): void;
  follow(): void;
  startPan(): void;
  drag(delta: Point): void;
  take(): void;
}) {
  const controls = document.createElement('div');
  controls.className = 'viewport-controls';
  const panel = document.createElement('div');
  panel.className = 'viewport-panel';
  const surface = document.createElement('div');
  surface.className = 'viewport-pan';
  root.append(surface, controls);
  const button = (parent: HTMLElement, label: string, action: () => void) => {
    const el = document.createElement('button');
    el.type = 'button';
    el.textContent = label;
    el.addEventListener('click', action);
    parent.append(el);
    return el;
  };
  const toggle = button(controls, '', () => expand(!!panel.hidden));
  toggle.className = 'viewport-size';
  controls.append(panel);
  const zoom = document.createElement('div');
  zoom.className = 'viewport-zoom';
  panel.append(zoom);
  button(zoom, '−', () => actions.zoom(-1)).ariaLabel = tr('viewport.zoomOut');
  const percent = document.createElement('span');
  zoom.append(percent);
  button(zoom, '+', () => actions.zoom(1)).ariaLabel = tr('viewport.zoomIn');
  button(zoom, '×', () => expand(false)).ariaLabel = tr('action.close');
  const fit = button(panel, tr('viewport.fit'), () => { actions.fit(); expand(false); });
  const follow = button(panel, tr('viewport.follow'), () => { actions.follow(); expand(false); });
  const pan = button(panel, tr('viewport.pan'), () => {
    if (surface.hidden) actions.startPan();
    setDragging(!!surface.hidden);
    expand(false);
  });
  const take = button(panel, '', () => {
    expand(false);
    if (window.confirm(tr('viewport.confirm'))) actions.take();
  });
  take.className = 'viewport-take';

  function expand(open: boolean) {
    panel.hidden = !open;
    toggle.setAttribute('aria-expanded', String(open));
  }
  function setDragging(enabled: boolean) {
    surface.hidden = !enabled;
    pan.setAttribute('aria-pressed', String(enabled));
    pan.textContent = tr(enabled ? 'viewport.stopPan' : 'viewport.pan');
    toggle.classList.toggle('is-panning', enabled);
  }
  let pointer: { id: number; x: number; y: number } | undefined;
  surface.onpointerdown = (event) => {
    if (!event.isPrimary) return;
    expand(false);
    pointer = { id: event.pointerId, x: event.clientX, y: event.clientY };
    surface.setPointerCapture(event.pointerId);
  };
  surface.onpointermove = (event) => {
    if (pointer?.id !== event.pointerId) return;
    actions.drag({ x: pointer.x - event.clientX, y: pointer.y - event.clientY });
    pointer.x = event.clientX;
    pointer.y = event.clientY;
  };
  surface.onlostpointercapture = () => { pointer = undefined; };
  for (const el of [surface, controls]) {
    // Keep focus on the terminal IME during pointer use. Keyboard users can
    // still tab to each control without closing the on-screen keyboard.
    el.addEventListener('mousedown', (event) => event.preventDefault());
    for (const event of ['pointerdown', 'mousedown', 'touchstart', 'click']) {
      el.addEventListener(event, (e) => e.stopPropagation());
    }
  }
  controls.onkeydown = (event) => {
    if (event.key === 'Escape') { expand(false); toggle.focus(); }
    event.stopPropagation();
  };
  const dismiss = () => expand(false);
  root.addEventListener('pointerdown', dismiss);
  setDragging(false);
  expand(false);
  return {
    avoidCursor(left: boolean) {
      if (panel.hidden && surface.hidden) controls.classList.toggle('on-left', left);
    },
    update(size: string, local: string, scale: number, mode: 'fit' | 'follow' | 'manual', writable: boolean) {
      panel.style.maxHeight = `${Math.max(60, root.clientHeight - 10)}px`;
      if (mode !== 'manual') setDragging(false);
      toggle.textContent = `${size} ›`;
      toggle.title = tr('viewport.title', { size });
      toggle.ariaLabel = toggle.title;
      percent.textContent = `${Math.round(scale * 100)}%`;
      fit.setAttribute('aria-pressed', String(mode === 'fit'));
      follow.setAttribute('aria-pressed', String(mode === 'follow'));
      take.disabled = !writable;
      take.textContent = tr('viewport.take', { size: local });
      take.title = tr('viewport.confirm');
    },
    dispose() {
      root.removeEventListener('pointerdown', dismiss);
      controls.remove();
      surface.remove();
    },
  };
}
