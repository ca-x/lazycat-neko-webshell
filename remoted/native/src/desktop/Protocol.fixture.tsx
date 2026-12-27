import { mount, Scroll, Storage } from "nsh";
import { Toaster } from "nsh-longbridge";
import { protocol } from "./protocol";
import { ProtocolPrompt, ProtocolSettings } from "./ProtocolSettings";

// The settings model, not a real desktop, owns the test's choices.
mount(() => {
  let owned = false;
  let trusted = false;
  const model = protocol({
    async association(action) {
      if (action !== "check") owned = action !== "unregister";
      return { owned, state: owned ? "registered" : "missing" };
    },
    async ming(action, identity) {
      if (action === "confirm") trusted = identity === "inspected";
      if (action === "forget") trusted = false;
      return { path: "/home/鸣台 绿色版/ming", sha256: "abcd".repeat(16), identity: "inspected", trusted, pinned: trusted };
    },
    async launch() { return (await Storage.getItem("fixture.launch")) ?? "idle"; },
  });
  return (
    <Scroll class="flex-1" contentClass="p-3">
      <ProtocolSettings model={model} />
      <ProtocolPrompt model={model} onDismiss={() => {}} />
      <Toaster />
    </Scroll>
  );
});
