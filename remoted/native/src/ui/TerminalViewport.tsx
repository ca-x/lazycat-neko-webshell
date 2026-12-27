import {
  computed, createAnimatedValue, effect, keymap, platform, signal, untracked, View,
  type AnimatedValue, type Point, type Size,
} from "nsh";
import { SharedScreen, type SharedScreenRef } from "neko-terminal-native";
import { cell, clampOrigin, firstVisibleCell, surfaceSize, type Grid } from "./terminal-geometry";

function translation(value: AnimatedValue, overflow: number) {
  if (overflow <= 0) return 0;
  const range = [-overflow, 0];
  return value.interpolate({ inputRange: range, outputRange: range });
}

export function TerminalViewport(props: {
  grid: Grid;
  attach: (screen: SharedScreenRef) => void;
  zoomed: boolean;
  onCanZoomChange: (available: boolean) => void;
}) {
  const viewport = signal<Size>({ width: 0, height: 0 });
  const surface = computed(() => surfaceSize(props.grid, viewport()));
  const extraWidth = () => surface().width - viewport().width;
  const extraHeight = () => surface().height - viewport().height;
  const x = createAnimatedValue(0);
  const y = createAnimatedValue(0);
  const origin = signal<Point>({ x: 0, y: 0 });

  // Native pan moves the surface on the UI thread. Commit a bounded origin
  // only on release, keyboard steps or a change in the available area.
  function settle(point: Point) {
    const next = props.zoomed ? clampOrigin(point, surface(), viewport()) : { x: 0, y: 0 };
    origin.set(next);
    x.set(next.x);
    y.set(next.y);
  }

  function move(dx: number, dy: number) {
    settle({ x: origin().x + dx, y: origin().y + dy });
  }

  effect(() => {
    if (!viewport().width || !viewport().height) return;
    props.onCanZoomChange(extraWidth() > 0 || extraHeight() > 0);
    settle(untracked(origin));
  });

  effect(() => {
    if (!platform.desktop || !props.zoomed) return;
    return keymap.bind({
      left: () => move(cell.width, 0),
      right: () => move(-cell.width, 0),
      up: () => move(0, cell.height),
      down: () => move(0, -cell.height),
    }, { repeat: true, when: "notEditing" });
  });

  function positionLabel() {
    if (!props.zoomed) return "完整网格";
    const first = firstVisibleCell(origin());
    return `从第 ${first.row} 行、第 ${first.col} 列开始`;
  }
  return (
    <View
      testID="terminal-viewport"
      class="flex-1 min-h-0 overflow-hidden"
      role="image"
      accessibilityLabel="终端画面"
      accessibilityValue={{ text: positionLabel() }}
      onLayout={({ bounds }) => viewport.set(bounds.size)}
      pan={props.zoomed ? { x, y } : undefined}
      onPanEnd={event => {
        settle(event.cancelled ? origin() : {
          x: event.value?.x ?? origin().x,
          y: event.value?.y ?? origin().y,
        });
      }}
    >
      <View
        testID="terminal-surface"
        class="absolute left-0 top-0"
        style={{
          width: props.zoomed ? surface().width : "100%",
          height: props.zoomed ? surface().height : "100%",
          translate: props.zoomed ? [translation(x, extraWidth()), translation(y, extraHeight())] : [0, 0],
        }}
      >
        <SharedScreen class="flex-1" ref={props.attach} />
      </View>
    </View>
  );
}
