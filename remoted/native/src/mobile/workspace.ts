import { keyboardFrame, platform, safeArea, type ViewStyle } from "nsh";
import { BackHandler } from "nsh/mobile";

// Match the native shell: avoid side cutouts after rotation and count the
// navigation bar only once when the software keyboard covers it.
export function safeAreaPadding(): ViewStyle {
  const insets = safeArea();
  return {
    paddingTop: insets.top,
    paddingRight: insets.right,
    paddingBottom: Math.max(insets.bottom, keyboardFrame().height),
    paddingLeft: insets.left,
  };
}

export function onSystemBack(handle: () => boolean) {
  if (platform.os === "android") BackHandler.on("press", handle);
}
