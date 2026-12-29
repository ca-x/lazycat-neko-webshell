import { signal, View, windowSize, type JSX } from "nsh";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "nsh-longbridge";
import { RemoteTerminal, type RemoteStatus, type RemoteTerminalRef } from "neko-terminal-native";
import { RemoteBar, RemoteSetup } from "./RemoteControls";
import { RemoteInput } from "./RemoteInput";

export function RemotePanel(props: { filesEnabled?: boolean; open: boolean; onClose: () => void }) {
  return (
    <Dialog open={props.open} accessibilityLabel="远程终端" onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
      {/* Do not mount in response to a URI, or keep the socket alive through the close animation. */}
      <If when={props.open}><RemoteSession filesEnabled={props.filesEnabled} /></If>
    </Dialog>
  );
}

function RemoteSession(props: { filesEnabled?: boolean }) {
  const dropped = signal(0);
  const api = signal<RemoteTerminalRef>();
  const status = signal<RemoteStatus>();
  return (
    <RemoteContent filesEnabled={props.filesEnabled} dropped={dropped()} status={status()} api={api()}>
      <RemoteTerminal class="flex-1 min-h-0" ref={api} onStatus={status.set} onFileDropped={() => dropped.update(n => n + 1)} />
    </RemoteContent>
  );
}

export function RemoteContent(props: {
  filesEnabled?: boolean;
  dropped?: number;
  status?: RemoteStatus;
  api?: Omit<RemoteTerminalRef, "node">;
  children: JSX.Element;
}) {
  const attached = () => ["replay", "view", "available", "requesting", "control", "releasing"].includes(props.status?.phase ?? "");
  return (
    <DialogContent class="p-3 gap-2" overlayClass="bg-overlay/40" style={{
      width: Math.min(attached() ? 1120 : 488, windowSize().width - 16), maxWidth: windowSize().width - 16,
      height: attached() ? windowSize().height - 16 : undefined, maxHeight: windowSize().height - 16,
    }}>
      <DialogHeader><DialogTitle>远程终端</DialogTitle></DialogHeader>
      <If when={props.status && props.api && !attached()}>
        <RemoteSetup status={props.status!} api={props.api!} />
      </If>
      <If when={attached()}><RemoteBar status={props.status!} api={props.api!} /></If>
      {/* The Rust owner and its nested SharedScreen stay put across replay, live and access changes. */}
      <View class="flex-1 min-h-0 overflow-hidden" style={{ display: attached() ? "flex" : "none" }}
        role="image" accessibilityLabel="共享终端画面">
        {props.children}
      </View>
      <If when={props.status?.phase === "control"}><RemoteInput api={props.api!} filesEnabled={props.filesEnabled} filesReady={props.status?.filesReady} target={props.status?.target} dropped={props.dropped} /></If>
    </DialogContent>
  );
}
