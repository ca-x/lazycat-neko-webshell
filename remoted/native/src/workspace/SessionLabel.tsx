import { Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { Bot, Server, Terminal } from "nsh-icon-lucide";
import { normalizeHerdrActivity } from "../../../../src/frontend/src/herdr-activity";
import { herdrAgentIconKey } from "../../../../src/frontend/src/herdr-agent-icons";
import type { WorkspaceSession } from "./Workspace";

const states = {
  blocked: ["需要处理", "text-agent-blocked"], error: ["错误", "text-agent-blocked"],
  working: ["工作中", "text-agent-working"], done: ["已完成", "text-agent-done"],
  idle: ["空闲", "text-agent-idle"], unknown: ["", "text-agent-unknown"],
} as const;

function activity(agent: NonNullable<WorkspaceSession["agent"]>, inline = false) {
  const label = states[normalizeHerdrActivity(agent.status)][0] || agent.status;
  return label ? inline ? label : `${agent.name} · ${label}` : agent.name;
}

function icon(session: WorkspaceSession) {
  if (!session.agent) return session.ssh ? Server : Terminal;
  const key = herdrAgentIconKey(session.agent.name);
  return key ? `asset:/@neko-terminal-native/agents/${key}.svg` : Bot;
}

export function sessionName(session: WorkspaceSession) {
  const label = (session.paneCount ?? 0) > 1 ? `${session.title} · ${session.paneCount} 个窗格` : session.title;
  if (!session.agent) return label;
  return [label, activity(session.agent), session.agent.description].filter(Boolean).join(" · ");
}

export function SessionLabel(props: { session: WorkspaceSession; compact: boolean; inline?: boolean; width?: number }) {
  // Keep the title and activity legible before spending space on a count.
  // The sidebar, tooltip and accessible name always include the full report.
  const tight = () => props.width !== undefined && props.width < (props.inline ? 132 : 110);
  return (
    <View class="min-w-0 flex-row items-center" classList={{ "flex-1": !props.width, "gap-1": tight(), "gap-2": !tight() }} style={{ width: props.width }}>
      <Icon icon={icon(props.session)} size={props.compact && !tight() ? 18 : 16}
        class={props.session.agent ? states[normalizeHerdrActivity(props.session.agent.status)][1] : ""} />
      <View class={props.inline ? "flex-1 min-w-0 flex-row items-center gap-1" : "flex-1 min-w-0"}>
        <Text class={props.inline ? "flex-1 min-w-0 text-sm truncate" : props.compact && !tight() ? "text-base truncate" : "text-sm truncate"}>
          {props.session.title}
        </Text>
        <If when={props.session.agent}>
          {agent => <Text class={props.inline || tight() ? "text-xs text-muted-foreground truncate" : "text-sm text-muted-foreground truncate"}>
            {activity(agent(), props.width !== undefined)}
          </Text>}
        </If>
      </View>
      <If when={!tight() && (props.session.paneCount ?? 0) > 1}>
        <Text class="text-xs font-medium text-muted-foreground">{props.session.paneCount}</Text>
      </If>
    </View>
  );
}
