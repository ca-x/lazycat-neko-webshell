import type { JSX } from "nsh";

/** No URL, PTY or session handles. Each renderer can invoke only its own Rust adapter. */
export interface PluginHost {
  invoke(action: string, payload?: object): Promise<string>;
}

/** One mounted terminal. Paths are picked by its native host, not by TS. */
export interface FilePort {
  kind: "local" | "ssh" | "direct";
  label: string;
  file: (action: string, argument: string) => Promise<string>;
  append?: (quoted: string) => void;
  onInserted?: () => void;
}

/** One explicit foreground read. Never fall back from a selection to the
 * visible rows. Null means too large; empty means absent or retired. */
export type QuoteSource = "selection" | "context";
export type QuoteSelection = (source?: QuoteSource) => Promise<string | null>;

export interface SessionMetrics {
  readonly tabs: number;
  readonly panes: number;
  readonly running: number;
  readonly cols: number;
  readonly rows: number;
  readonly fontSize: number;
  readonly theme: string;
}

export interface PluginSettingsProps {
  enabled: boolean;
  target?: string;
  onChange: (value: boolean) => void;
}

/** Scoped to the visible composer. Only completed plain text leaves the provider. */
export type Dictation = (append: (text: string) => void) => {
  busy: () => boolean;
  Controls: (props: { disabled: boolean }) => JSX.Element;
};

export interface DesktopPlugin {
  bindDictation?: (host: () => PluginHost | undefined) => Dictation;
  width?: number;
  setting: { category: "plugins"; title: string; keywords: string };
  Settings: (props: PluginSettingsProps) => JSX.Element;
  /** Mount once per workspace; return the native page mounted only while visible. */
  mount: (context: {
    host: () => PluginHost | undefined;
    session: SessionMetrics;
    badge: (text: string) => void;
    quoteSelection?: QuoteSelection;
    filePort?: () => FilePort | undefined;
    dictation?: Dictation;
    openZellij?: (name: string, create: boolean) => void;
  }) => () => JSX.Element;
}
