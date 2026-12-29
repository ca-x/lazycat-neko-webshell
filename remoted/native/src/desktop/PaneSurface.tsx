import { computed, createAnimatedValue, View, type JSX, type Size } from "nsh";
import type { LocalWorkspace, Pane } from "./local-workspace";
import type { arrange, Divider } from "./pane-layout";

export interface PaneProps {
  pane: Pane;
  selected: boolean;
  suspended: boolean;
  position: string;
  width: number;
  focusRequest: number;
  activate: () => void;
  attach: LocalWorkspace["attach"];
  update: LocalWorkspace["update"];
}

interface SurfaceProps {
  model: LocalWorkspace;
  renderPane: (props: PaneProps) => JSX.Element;
  suspended: boolean;
  focusRequest: number;
  layout: ReturnType<typeof arrange>;
  restoreFocus: () => void;
  size: Size;
  setSize: (size: Size) => void;
}

function SplitHandle(props: { item: Divider; adjust: LocalWorkspace["adjust"]; restoreFocus: () => void }) {
  const delta = createAnimatedValue(0);
  const horizontal = () => props.item.axis === "x";
  const displacement = computed(() => {
    const { min, max, offset } = props.item;
    if (min === max) return 0;
    const range = [min - offset, max - offset];
    return delta.interpolate({ inputRange: range, outputRange: range });
  });
  // Do not issue a stream of SIGWINCH events while the pointer is moving.
  return (
    <View testID={`split-${props.item.id}`} class="absolute bg-border hover:bg-primary active:bg-primary"
      style={{ left: props.item.left, top: props.item.top, width: props.item.width, height: props.item.height,
        cursor: horizontal() ? "col-resize" : "row-resize",
        translate: horizontal() ? [displacement(), 0] : [0, displacement()] }}
      pan={horizontal() ? { x: delta } : { y: delta }}
      onPress={({ clickCount }) => { props.restoreFocus(); if (clickCount === 2) props.adjust(props.item.id, 0.5); }}
      onPanEnd={({ translation, cancelled }) => {
        delta.set(0);
        props.restoreFocus();
        if (cancelled) return;
        const { min, max, offset, span, id, axis } = props.item;
        props.adjust(id, Math.max(min, Math.min(max, offset + translation[axis])) / span);
      }} />
  );
}

export function PaneSurface(props: SurfaceProps) {
  const model = props.model;
  const Content = props.renderPane;

  function position(id: string) {
    const ids = model.ids();
    if (ids.length < 2 || !ids.includes(id)) return "";
    const mode = props.layout.folded ? "窄窗 " : model.active()?.maximized ? "已最大化 " : "";
    return `${mode}${ids.indexOf(id) + 1}/${ids.length}`;
  }
  return (
    <View testID="pane-surface" class="flex-1 min-w-0 min-h-0 overflow-hidden" onLayout={({ bounds }) => {
      if (bounds.size.width !== props.size.width || bounds.size.height !== props.size.height) props.setSize(bounds.size);
    }}>
      {/* One flat mount list for every tab. Changing the layout tree must never
          destroy the VT (or its shell), even if it moves to a different tab. */}
      <Each of={model.state().panes} key={p => p.id}>
        {pane => {
          const frame = () => props.layout.frames.get(pane().id);
          const activate = () => { if (frame() && !props.suspended) model.focus(pane().id); };
          return (
            <View class="absolute min-h-0 min-w-0 overflow-hidden" testID={`pane-${pane().id}`}
              style={frame() ?? { display: "none" }}
              onFocusIn={activate}>
              <Content pane={pane()} activate={activate} selected={model.active()?.current === pane().id} suspended={props.suspended}
                width={frame()?.width ?? 0} focusRequest={props.focusRequest} position={position(pane().id)} attach={model.attach} update={model.update} />
            </View>
          );
        }}
      </Each>
      <Each of={props.layout.dividers} key={item => item.id}>
        {item => <SplitHandle item={item()} adjust={model.adjust} restoreFocus={props.restoreFocus} />}
      </Each>
    </View>
  );
}
