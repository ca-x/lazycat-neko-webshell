import { linkedSignal, windowSize } from "nsh";
import {
  AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter,
  AlertDialogHeader, AlertDialogTitle, Button, Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, Input,
} from "nsh-longbridge";
import { cleanTitle, type LocalTab, type Pane } from "./local-workspace";
import { leaves } from "./pane-layout";

const width = () => Math.min(360, windowSize().width - 24);
export function RenameTab(props: { tab?: LocalTab; onClose: () => void; onRename: (title: string) => void }) {
  const title = linkedSignal(() => props.tab?.title ?? "");
  const rename = () => { if (cleanTitle(title())) props.onRename(title()); };
  return (
    <Dialog open={!!props.tab} accessibilityLabel="重命名标签" onOpenChange={({ open }) => { if (!open) props.onClose(); }}>
      <DialogContent class="p-4 gap-3" style={{ width: width() }} overlayClass="bg-overlay/40">
        <DialogHeader><DialogTitle>重命名标签</DialogTitle></DialogHeader>
        <Input testID="tab-title" accessibilityLabel="标签名称" placeholder="标签名称" value={title()} autoFocus
          selectTextOnFocus maxLength={64} onChange={({ value }) => title.set(value)} onSubmit={rename} />
        <DialogFooter>
          <Button variant="outline" onPress={props.onClose}>取消</Button>
          <Button disabled={!cleanTitle(title())} onPress={rename}>保存</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function CloseTab(props: { tab?: LocalTab; panes: Pane[]; onCancel: () => void; onConfirm: () => void }) {
  function description() {
    if (!props.tab) return "";
    const ids = leaves(props.tab.root);
    const resident = ids.every(id => {
      const backend = props.panes.find(p => p.id === id)?.backend;
      return backend === "hc" || backend === "herdr";
    });
    return resident ? `仅断开 ${ids.length} 个窗格，不会结束托管会话。`
      : `将关闭 ${ids.length} 个终端，正在运行的任务可能会中断。`;
  }
  return (
    <AlertDialog open={!!props.tab} accessibilityLabel="关闭所有窗格" onOpenChange={({ open, reason }) => {
      if (!open && reason !== "select") props.onCancel();
    }}>
      <AlertDialogContent size="sm" class="p-4 gap-3" style={{ width: width() }} overlayClass="bg-overlay/40">
        <AlertDialogHeader>
          <AlertDialogTitle>关闭标签中的所有窗格？</AlertDialogTitle>
          <AlertDialogDescription>{description()}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel onPress={props.onCancel}>取消</AlertDialogCancel>
          <AlertDialogAction variant="destructive" onPress={props.onConfirm}>全部关闭</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
