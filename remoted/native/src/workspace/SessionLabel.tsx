import { Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Bot, Terminal } from "nsh-icon-lucide";
import type { WorkspaceSession } from "./Workspace";

function activity(agent: NonNullable<WorkspaceSession["agent"]>) {
  return agent.status ? `${agent.name} · ${agent.status}` : agent.name;
}

export function sessionName(session: WorkspaceSession) {
  return session.agent ? `${session.title} · ${activity(session.agent)}` : session.title;
}

export function SessionLabel(props: { session: WorkspaceSession; compact: boolean }) {
  return (
    <View class="flex-1 min-w-0 flex-row items-center gap-2">
      <Icon icon={props.session.agent ? Bot : Terminal} size={props.compact ? 18 : 16} />
      <View class="flex-1 min-w-0">
        <Text class={props.compact ? "text-base truncate" : "text-sm truncate"}>{props.session.title}</Text>
        <If when={props.session.agent}>
          {agent => <Text class="text-sm text-muted-foreground truncate">{activity(agent())}</Text>}
        </If>
      </View>
    </View>
  );
}
