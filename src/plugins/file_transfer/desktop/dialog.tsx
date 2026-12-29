import { Scroll, windowSize } from "nsh";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "nsh-longbridge";
import type { FilePort } from "../../../../remoted/native/src/plugins/host";
import { FilePanel } from "./panel";

/** Keep the same review/transfer panel inside the direct control grant. */
export function FileDialog(props: { port: FilePort; onClose: () => void }) {
  return (
    <Dialog open accessibilityLabel="上传文件" onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
      <DialogContent class="gap-2 p-4" overlayClass="bg-overlay/40"
        style={{ width: Math.min(496, windowSize().width - 24), maxHeight: windowSize().height - 16 }}>
        <DialogHeader><DialogTitle>上传文件</DialogTitle></DialogHeader>
        <Scroll class="min-h-0 shrink" contentClass="p-1"><FilePanel port={props.port} /></Scroll>
      </DialogContent>
    </Dialog>
  );
}
