import { cleanup } from "nsh";
import { AlertDialog } from "nsh/base";
import { Application, Window } from "nsh/desktop";
import { DesktopWorkspace } from "./DesktopWorkspace";

/** The OS close button and the app quit command share one pending confirmation. */
export function DesktopWindow() {
  let running = 0;
  let confirming = false;
  async function quit() {
    if (confirming) return;
    if (!running) return Application.quit();
    confirming = true;
    try {
      const answer = await AlertDialog.show({
        title: "退出小橘终端？",
        description: `将关闭 ${running} 个本机终端，正在运行的任务可能会中断。`,
        actions: [
          { id: "cancel", label: "取消", role: "cancel" },
          { id: "quit", label: "退出", role: "destructive" },
        ],
        closeOnEscape: true,
      });
      if (answer.action === "quit") Application.quit();
      else Application.cancelQuitRequest();
    } catch {
      Application.cancelQuitRequest();
    } finally {
      confirming = false;
    }
  }
  cleanup(Application.on("quitRequest", quit));
  return (
    <Window id="main" title="小橘终端" defaultSize={{ width: 1100, height: 760 }} minSize={{ width: 320, height: 220 }}
      closeOnPress={false} onClosePress={() => void quit()}>
      {() => <DesktopWorkspace isConfirming={() => confirming} onRunningChange={count => { running = count; }} />}
    </Window>
  );
}
