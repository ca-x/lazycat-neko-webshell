# Neko Webshell

[中文](./README.md)

Neko Webshell is a browser WebShell workbench. It defaults to LazyCat / LightOS app instances, but it can also run as a generic WebShell with LightOS initialization disabled and manage remote terminal targets through SSH profiles.

It works as a remote workbench you can reach from a browser. On desktop, it is comfortable for longer development and troubleshooting sessions. On mobile, it keeps the keys, vertical history scrolling, and tab switching behavior terminal work needs.

## What You Can Do

- Open a terminal for a target app instance and run commands or inspect logs.
- Keep several terminal tabs open at the same time.
- Split one terminal tab into panes so you can watch output and keep typing elsewhere.
- Reopen the browser or WebShell app and return to the previous tabs, panes, and recent output.
- Use mobile shortcut keys for Ctrl, Alt, Tab, arrow keys, F1-F12, and shell symbols.
- Upload, download, and inspect files from the target instance.
- Paste clipboard images, save them on the target instance, and send the saved path to the terminal.
- Use AI Chat to analyze recent output, organize command ideas, or draft troubleshooting steps.
- Preview HTTP services inside a LightOS instance through port forwarding.
- Publish a local HTTP preview URL through Cloudflare Quick Tunnel or a tunnel provider with saved authentication.
- Play local white-noise and ambient sound files from `/lzcapp/var/sounds`.
- Add SSH profiles and open remote hosts as first-class terminal targets.
- If Herdr is installed on the target device, switch Herdr spaces and tabs from the same WebShell interface.

## Opening The Terminal

Open Neko Webshell from the LightOS WebShell entry and choose the app instance you want to work on.

The top area handles instance switching, new tabs, layout actions, and menus. The middle area is the terminal. On smaller screens, common actions move into menus or the mobile shortcut bar so the terminal keeps as much room as possible.

Native WebShell sessions are held by an agent running inside the target instance. Browser refreshes, closing the WebShell page, and WebShell backend restarts should not stop a running shell program. When you reopen the page, the workspace is restored and recent output is replayed. If the target instance stops or the agent is killed, those sessions are lost.

### Using the same terminal on desktop and mobile

Native WebShell and persistent browser sessions such as SSH support **independent viewports** over a shared PTY. Both devices see the same process, output and character grid. No second shell is started.

- Open the terminal on your desktop first to keep the grid sized to that window. Connecting a phone, rotating it, opening its keyboard or changing its font size won't resize the desktop. The same rule applies if the phone connects first.
- Later viewers follow the cursor at normal scale by default. Tap the size button at the edge of the terminal (for example, `160×45`) to zoom, fit or pan locally.
- To change the grid for everyone, choose the option to resize to this device and confirm. In single-controller mode, take input control first. Taking input control alone does not resize the terminal.
- If the sizing device disconnects, the grid stays put until someone explicitly takes over. Once all viewers leave, the next connection sets the size again.

This browser feature does not change independently managed backends such as Herdr, HC or Rex, or remote native clients.

## Standalone Neko Terminal and optional Ming sharing

[Neko Terminal](https://github.com/ca-x/lazycat-neko-webshell/releases/tag/neko-terminal-v0.1.0) opens a local shell without LightOS, Ming or sign-in. It is independent of the legacy Relay client and does not import its pairings.

The Linux portable client optionally supports Ming discovery. The deployment owner can enable **Ming Terminal sharing** (off by default), select one existing WebShell Agent pane and authorize enrollment in the browser via HTTPS. The LPK includes `ming-cli`; no API key is needed, but the deployment must support TUN creation. Opening a URI grants no access. Pair separately, compare fingerprints and approve the device. Sessions start read-only. Line input requires permission and an active control lease. Local input takes back control. Stopping sharing keeps the shell running; sharing does not resume after a restart. See the [native client guide](remoted/native/README.md).

## Optional HC Backend

HC is an optional persistent terminal backend, currently available only for LightOS target instances. Install **hc 0.1.14 or newer** on the target yourself and place the executable in the target login user's `$HOME/.local/bin`, `$HOME/bin`, `/usr/local/bin`, or `/usr/bin`. WebShell searches those directories in that order, rather than arbitrary PATH entries. WebShell does not install or update hc. Enabling HC does not replace the native Agent or change its version.

Under **Settings → Terminal → Session backend**, select **HC (persistent terminal)** as the new tab backend, then create a new tab. HC appears only when the backend advertises it for the current target. SSH targets, remote clients, and MicroVMs are not supported yet. Native `webshell` remains the default. Backend selection affects new sessions only; existing tabs and panes keep their backend, and splits inherit the original pane's backend. A missing or incompatible hc produces an error instead of converting an HC session to native WebShell.

**HC history lines**, in the same settings group, controls the scrollback requested on each attach. Its range is **0 to 10000**, with a default of **1000**; 0 requests no scrollback. Changes take effect on the next attach or reconnect without immediately reconnecting or restarting the process. The history control remains available for restored HC panes even if the current target temporarily stops advertising HC for new sessions. HC owns the terminal, screen, and scrollback. Reconnecting refreshes the current screen; disconnecting the browser only detaches it. Explicitly closing a pane ends its terminal.

At HC session creation, **Restart sessions after provider restart** (`autoRestartSessions`) is saved as the session's `restartable` metadata and mapped to hc's `keep`. With retention enabled, `holder_lost`, `stopped_by_restart`, `server_stop`, `host_shutdown`, or `signaled` can trigger recovery and reconnection. hc restarts a shell; it does not rerun the original command. A real exit code (including 0) or an explicit terminal kill is always final. Signal termination without an exit code is also final when `keep` is not enabled.

hc retains the final screen of a finished terminal. When reopening that session, WebShell reads a plain-text screen snapshot and history through `terminal.read`. The original ANSI colors and styling are not preserved, and the finished program is not rerun.

HC Agent status uses only OSC 7501 reports sent by the program. It does not use native WebShell's foreground-process or screen inference; native detection keeps its existing behavior. HC does not use the native Agent's history recording, export, or recovery APIs, and terminal MCP session access is not available for HC yet. HC history lines controls attach-time scrollback display only. HC does not support native single-controller mode.

## Generic WebShell And SSH Backend

The default runtime mode is `lightos`. It loads LightOS terminal initialization and shows LightOS Home, Herdr, LightOS port forwarding, and other LightOS-only entries. Generic deployments can use:

```bash
NEKO_WEBSHELL_TTY_INIT=generic cargo run
```

`generic` mode does not load `/run/catlink/shell-env.sh` and hides LightOS-only menus and APIs. Leaving the variable unset keeps the default `lightos` behavior for LazyCat / LightOS packages.

The SSH backend is managed through SSH profiles in settings. Two profile kinds are supported:

- `Managed key`: WebShell generates and stores an ed25519 key for the profile. Add the public key to the remote host.
- `OpenSSH`: WebShell calls the device `ssh <target>` command directly, so existing `~/.ssh/config`, ssh-agent, and system OpenSSH behavior can be used.

When the device user has `~/.ssh/config`, the settings page reads selectable `Host` aliases and can fill an OpenSSH profile from them. Connections are still resolved by the device OpenSSH command, including certificate and key authentication behavior such as `IdentityFile`, `CertificateFile`, `ProxyJump`, and ssh-agent. WebShell does not copy those OpenSSH semantics and does not store certificate or private-key contents in its own database.

Managed keys are stored in `/lzcapp/var/ssh/keys` by default. Set `NEKO_WEBSHELL_SSH_KEY_DIR` to override that directory. OpenSSH config defaults to the current process user's `~/.ssh/config`; set `NEKO_WEBSHELL_SSH_CONFIG_FILE` to point at another config file.

You can also create or reuse an OpenSSH profile from URL parameters and open an SSH WebShell automatically:

```text
https://<webshell-domain>/?sshTarget=cert-box
https://<webshell-domain>/?sshTarget=deploy@example.com&sshName=prod&sshPort=2222
```

Parameters:

- `sshTarget`: required. This is passed to the device OpenSSH command as `ssh <target>`. It can be a `Host` alias from `~/.ssh/config` or a `user@host` target.
- `sshName`: optional profile display name. Defaults to `sshTarget`.
- `sshHost`: optional display host for the UI. The real connection target is still `sshTarget`.
- `sshUser`: optional display and workspace metadata user. The real connection target is still `sshTarget`.
- `sshPort`: optional profile port, passed to OpenSSH as `ssh -p`. When `sshTarget` is a `Host` alias from `~/.ssh/config`, usually omit this parameter so it does not override the OpenSSH config port.
- `sshStrictHostKeyChecking`: optional, one of `accept-new`, `yes`, or `no`. Defaults to `accept-new`.

After these parameters are consumed, the address bar is replaced with the normal workspace URL `?name=<profile-id>@ssh` so refreshes do not create duplicates. Existing OpenSSH profiles with the same `sshTarget` and port are reused. Certificate, private key, ProxyJump, and agent authentication settings are still read and handled only by the device OpenSSH command.

## Terminal Experience

Neko Webshell supports tabs and split panes. Each tab can have its own terminal layout. You can rename tabs, close sessions you no longer need, or promote the current pane into a new tab.

You can scroll back through terminal history. Desktop uses the mouse wheel. Mobile uses vertical touch scrolling. When a full-screen editor or terminal program takes over mouse input, Neko Webshell lets that program handle mouse and scroll events first.

You can also adjust the terminal theme, font, font size, line height, cursor style, background image, opacity, and blur. The app theme and terminal theme are separate, so you can mix light and dark preferences.

Six Ghostty palettes from [Inkstone](https://github.com/Konata9/inkstone) v0.3.4 are included: Xuanmo, Xuanmo Dimmed, Xuanzhi, Xuanzhi Dimmed, Canghai, and Qingci. Select an `Inkstone` entry from the recommended terminal themes without downloading or importing a file. Inkstone is MIT-licensed; its copyright and license notice ships with the app at `licenses/inkstone-0.3.4-LICENSE.txt`.

## Agent status in standard WebShell

Native WebShell detects foreground coding agents such as Codex, Claude Code, OpenCode, and Gemini, including Node/npx wrappers. Tabs reuse Herdr's Agent icons, activity colors, and glyphs; selecting a tab jumps to the relevant pane. The tab tooltip shows progress, a blocked reason, and a summary.

Native OSC 7501 reports and output from commands such as `w1 codex` take precedence over screen inference. Working, blocked (permission/question/auth), done, error, and clear records are supported. Returning to the shell clears the previous process's status. Reconnection restores the current table without answering historical probes. Screen rules can depend on the Agent CLI version; native reports are more precise.

The replaceable `crates/program-status` adapter contains `w1 = "0.3"`. The target agent implementation version is 22; the compatible minimum remains 11. Existing compatible agents keep running. Prepare an optional upgrade through the update entry to use the new implementation on the next agent launch.

Claude Code / Codex can use [optional status hooks](docs/agent-status-hooks.md) for explicit approval and turn-completion signals. Hooks are opt-in and never rewrite existing Agent configuration. Native reports still take priority.

Herdr's Jump to list shows an attention button only for current pending actions, with no placeholder when none remain or the state is stale. Hover on desktop to read the existing summary, or tap on mobile to open a detail dialog with a jump action. Selecting the original tab still navigates directly.

## Mobile Use

Use ↑ / ↓ to recall a shell command, ← / → to move the cursor, Backspace to edit, and Enter to run it. All six keys stay visible without scrolling, expanding the panel, or opening the system keyboard. Hold an arrow or Backspace to repeat, and slide away to stop. Holding Enter sends it only once, on release.

Swipe the Esc, Tab, and Ctrl strip for more shortcuts. Tap the chevron to expand the touch keyboard, then choose Keys, Nav, Fn, Symbols, ABC, or Tools. The keyboard icon opens the system IME. Tools includes the draft composer and secret files. On tablets, the dock spans the terminal area and leaves a vertical tab rail accessible; its keys stay centered at a comfortable width.

Under Settings → Mobile → Shortcut layout, you can enable the Agent dynamic keyboard (off by default). When the focused terminal runs Claude Code, Codex CLI, OpenCode, or Pi, the main page shows the Agent's send, control, mode, session, and editing shortcuts; OpenCode follows v2 defaults. Swipe sideways within a category to reach more keys, or vertically to reach another category. Keys move forward within their category based on use on this device, when you return to the main page or the view redraws. Usage counts stay in local browser storage. Native WebShell and Herdr use the same view. Turning the option off or losing a reliable Agent identity restores the saved layout. Bindings follow Agent defaults and may vary with the Agent version or custom configuration.

The expanded shortcut page still has customizable categories:

- `Main` has common modifier and action keys, including Ctrl, Alt, Shift, Esc, Tab, Return, copy, and paste.
- `Ops` has tab, pane, and font size actions.
- `Nav` has Home, End, PageUp, PageDown, Delete, and Backspace.
- `Fn` has F1-F12.
- `Sym` has common shell symbols.

You can tap Ctrl in the bottom bar, then press a letter on the system keyboard to enter combinations such as Ctrl+C, Ctrl+A, or Ctrl+E. You can also tap Ctrl on the expanded Shortcuts page before switching to the system keyboard. Double tap the terminal to open the system keyboard. Swipe left or right to switch tabs.

In settings, hold any mobile shortcut card to drag it into a new position. Drag near the list edge to keep scrolling, or use another finger to scroll while holding the card.

## Files, Images, And Upload Progress

The file panel follows the current terminal directory when possible. You can enter folders, go up one level, refresh the list, upload local files, download remote files, view text files, and inspect file details.

On desktop, drop local files onto a native WebShell terminal pane. The status bar shows upload progress, then inserts the file paths into that pane without executing them. In a split layout, the drop location selects the target pane. Use the upload menu for Herdr panes.

When you paste an image, Neko Webshell saves it on the target instance first, then sends the saved path to the terminal. This lets you pass screenshots, clipboard images, or mobile photos to commands and tools running in the terminal.

During image upload, WebShell shows a thin progress bar at the top. The bar hides after the upload finishes. In Herdr sessions, WebShell also tries to send Herdr notifications when image upload starts and completes.

## AI Chat

AI Chat is a built-in chat panel for understanding and organizing terminal work. It does not control your terminal automatically.

You can configure multiple AI provider profiles and switch between them in the chat panel. The current version supports OpenAI-compatible APIs, OpenAI Responses, and Anthropic Claude. Replies stream in progressively, Markdown is rendered in the chat, and code blocks can be copied directly.

Sending recent terminal context is optional. When enabled, chat requests include recent terminal output and show a small terminal-style preview next to the AI avatar. When disabled, chat requests do not include terminal content.

AI Chat can also connect to remote MCP servers so chat can use external tools. Streamable HTTP and SSE MCP servers are supported. Local stdio MCP servers are not supported in this version.

## Rex Support

Start Rex (control API 31–37) as the login user in the LightOS instance and install either `socat` or `python3`. WebShell only connects to an existing service. It checks `/run/user/<uid>/rex/server.sock`, `rex/server.sock` in the current target and login user’s private HC runtime directory, `/run/rex/server.sock`, then `/var/run/rex/server.sock`. Enable the Rex plugin, refresh the target's terminal list and choose **Rex** from the new tab menu.

Use the toolbar to select a session and a terminal pane by window, or create a session or window. Split right and Split down split the selected pane in Rex. WebShell displays the new pane and lets you switch using the dropdown. Closing a tab only detaches. Reconnecting restores the selected pane; if it no longer exists, choose another explicitly. Read-only viewers cannot send input, resize the remote terminal or create sessions, windows or splits.

Open **Rex workspace** to search sessions and panes in the current session or jump via the layout map. Inspect the process, directory, terminal size and client count. Controllers can rename, swap, focus and zoom panes. Clearing history or closing a pane, window or session requires confirmation. Closing ends the corresponding programs. Layout changes from other clients refresh the list automatically. Tabs show Agent activity reported by Rex.

WebShell displays one VT pane at a time. **Terminal history** filters a plain-text snapshot by line (up to 4 MiB). Native Kitty graphics transport is unavailable.

## Herdr Support

If Herdr is installed on the target device, Neko Webshell shows Herdr as an option when creating tabs and in settings. You can switch spaces, view tabs in the current space, create tabs, create spaces, and refresh state from the WebShell interface.

Herdr sessions are owned by Herdr itself. When you close the WebShell app and open it again later, Neko Webshell reconnects to Herdr and tries to restore the recent view position and output.

Herdr LazyCat notifications can be enabled in Terminal settings. While the current page is subscribed to that Herdr terminal, the current device is notified when an Agent finishes or needs input.

WebShell calls only its embedded allowlist of Herdr SockAPI methods and accepts newer protocols that still meet its minimum compatibility version; a larger protocol number alone does not block the connection. If the installed Herdr client protocol is newer than the running server and the server supports live handoff, the interface offers a user-confirmed switch that preserves supported live panes. An older client, unknown protocol, or server without handoff support is never replaced automatically.

Herdr versions with machine support expose an on-demand connection manager under **More → Manage machines**. Choose a Host from the target login user’s `~/.ssh/config` or enter an SSH target manually, and optionally test the connection before adding. Testing only checks SSH; adding opens a terminal for authentication, installation approval and Herdr setup.

Saved connections show their labels and support renaming, enabling, disabling and removal. Removing a connection leaves remote sessions running. Management uses the target user’s Herdr CLI; Herdr’s own interface continues to provide machine and workspace navigation without a second persistent machine tree in WebShell.

If Herdr is not installed, these controls stay out of the way.

## Port Forwarding And Public Tunnel

LightOS port forwarding maps an HTTP port inside the target instance to a local URL on the WebShell backend. This is useful for previewing a service running inside the instance, such as `127.0.0.1:3000`.

Public Tunnel can publish that local HTTP URL temporarily:

- Cloudflare Quick Tunnel works without authentication.
- Tunnel providers that need tokens use saved tunnel authentication configs from tool settings.
- The current version supports Cloudflare Quick Tunnel and ngrok.
- Tunnel and port-forward sessions stay alive while the WebShell backend is running. If the backend process exits, they need to be started again.

Tunnel authentication configs are stored in the WebShell backend database. The tool panel only selects saved configs and does not ask for tokens directly.

These features are built-in WebShell tools, not a third-party plugin distribution system. External plugin marketplaces, installable plugin packages, and hot-loaded third-party tools are not supported.

## Offline Voice Input

Search Settings or open **Settings → Plugins** and enable either offline provider. Expand the plugin to install its model. Enabling the plugin and recording do not trigger downloads.

- **TinyASR**: choose one of 38 [pinned official language packs](https://github.com/dkaraush/tinyasr/tree/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0/models) and download it, or upload an official `.tzf.gz` or extracted `.tzf` file. WebShell identifies the pack by content, verifies size and SHA-256, and tests loading before replacing the previous model. One pack and one language/script are active across devices. The Chinese pack offers Simplified and Traditional Chinese.
- **WeChat offline speech recognition**: download the model (about 98 MiB) from the official WeChat Input server. Inference uses [WowType voice](https://github.com/Gloridust/WowType).

Add and select the plugin under **Settings → Voice**, then enable voice input. Neither AI Chat nor an API key is required. Use **+ → Voice input** on desktop or hold to speak on mobile. A microphone and HTTPS or localhost are required. Recordings of up to 60 seconds are processed on the WebShell server, not sent to a cloud ASR provider. Text is inserted without pressing Enter. Disabling the plugin keeps its model and never switches to a cloud provider. To delete a model, confirm removal in plugin settings.

Downloads connect directly by default. Server operators may set `NEKO_WEBSHELL_ASR_MODEL_PROXY` to an HTTP proxy URL for official model downloads only. The LPK bundles the separate [neko-tinyasr CLI](crates/tinyasr-cli/README.md) (GPL-3.0-or-later) and Silero VAD, not language packs. For local development run `cargo build --locked -p neko-tinyasr` alongside the server build.

## White Noise And Local Sounds

The white-noise tool does not bundle audio files into the frontend. The backend reads audio from `/lzcapp/var/sounds`, and the first directory level under `sounds/` becomes the category list. Default package:

```text
https://share.pushcat.eu.org/sounds.zip
```

The zip archive root must contain a `sounds/` directory, for example:

```text
sounds/
  rain/
    light-rain.mp3
  noise/
    white-noise.wav
  custom/
    my-focus-sound.ogg
```

Extract it on the device:

```bash
curl -L -o /tmp/sounds.zip https://share.pushcat.eu.org/sounds.zip
unzip -o /tmp/sounds.zip -d /lzcapp/var
```

The final files should look like `/lzcapp/var/sounds/noise/white-noise.wav`. Supported formats are `.mp3`, `.wav`, `.ogg`, `.flac`, `.m4a`, and `.webm`. To add custom sounds, place your own folders and audio files under `sounds/`, then refresh the tool.

## Mobile input and navigation

The Tools page opens a multiline draft composer. Drafts stay in page memory per terminal, including the actual Herdr pane, and survive closing the composer until the page reloads. Enter edits a new line; Insert adds no extra Enter, while Send + Enter explicitly submits. Failed sends retain the draft, and reopening a pending send cannot submit it twice. Multiline Insert is refused with an explanation for native terminals without bracketed paste, and for Herdr panes whose inner paste mode cannot be verified.

The collapsed bar keeps all four arrows, Backspace, and Enter fixed. Swipe the separate shortcut strip to reach Ctrl+C/V/Z without sending the key under your finger. The expanded keyboard has customizable Keys, Tools, Nav, Fn, and Symbols pages. Nav includes Home, End, page, and delete keys.

The phrases icon opens a searchable Recent / All phrases / Keys panel, using existing quick phrases and their explicit Send Enter setting. The operations page also provides a session overview with pane counts, connection state and the current selection.

## Secret files

To provide a key file to an AI or agent, press `Ctrl+Alt+V` on PC (`⌘⌥V` on Mac), or choose Secret file in the terminal context menu. On mobile, use the file-key icon in the bottom bar; at widths of 360px or less, it moves beside the expanded keyboard page tabs. The panel lets you switch the desktop shortcut to `Ctrl+Alt+K` (`⌘⌥K` on Mac) or disable it.

Secret files are built in and do not depend on opening the tools panel or enabling the file-transfer plugin. WebShell saves clipboard text to a randomly named file inside a private directory under `/tmp` on the current terminal target. Files use mode `600`; directories use `700`. If the clipboard is empty, access is denied, or reading takes more than three seconds, a manual paste field appears. Line breaks and whitespace are preserved, up to 1 MiB.

A compact dialog shows the random file name and full path, with buttons to insert or copy the path. Inserting never presses Enter. The secret body does not enter terminal history, although an AI or agent that reads the file may include it in its context. Created paths remain available in the panel until the page reloads; you can select or delete them. Reloading clears this path list but leaves the target files in place. Delete files after use: closing the panel does not delete them, and system cleanup timing varies.

## Appearance And Settings

Settings include:

- App language and interface style.
- Default terminal type for new tabs: native WebShell, HC, Herdr, Rex, zellij, or SSH, according to target availability.
- HC history lines on attach (0 to 10000, default 1000).
- Terminal theme, font, font size, line height, and cursor.
- Programming ligatures, font hinting, and terminal effects.
- Terminal background image, opacity, and blur.
- Output history size.
- Mobile touch selection behavior.
- Built-in tool state.
- AI providers, MCP servers, and terminal context options.
- Tunnel authentication configs.

The settings menu also includes an About page for version and app information.

## Synchronization and diagnostics

Targets that support read-only snapshots synchronize tab and pane creation, renaming, and removal across open pages while preserving each page's current focus. Synchronization reuses unchanged terminals and does not restore stopped sessions. Compatible older agents remain usable without background synchronization.

Enable debug mode in settings to copy or download terminal connection, replay, resize, and recovery events. Records exclude commands, terminal output, and authentication data, and are cleared when debug mode is disabled.

Developers can run `npm run test:browser`; see the [browser test guide](tests-auto/README.md) for requirements and coverage limits.

## Technical Notes

This section is for developers and package maintainers. You do not need it for normal use.

- Frontend: TypeScript, Vite, Restty.
- Backend: Rust, Axum, Tokio.
- Terminal rendering: Restty, with native plugins and Shader stages for context collection, input glow, scanline, and vignette effects.
- Native WebShell sessions: in-instance agent daemon manages workspaces, tabs, panes, PTYs, and bounded history.
- Terminal protocol: WebSocket data plane, ConnectRPC control plane, and protobuf frames for the internal agent protocol.
- Storage: SQLite for workspaces, session metadata, recent output, Herdr replay cursors, built-in tool settings, SSH profiles, and tunnel authentication configs.
- File capability: file reads, writes, and uploads through the active target instance session.
- Network capability: LightOS port forwarding, Cloudflare Quick Tunnel, and ngrok.
- LazyCat Rust SDK: [GitHub source](https://github.com/lib-x/lzc-sdk-rs), [crates.io](https://crates.io/crates/lzc-sdk), and [API documentation](https://docs.rs/lzc-sdk).
- Optional integrations: SSH backend and Herdr, Rex and zellij backend plugins.
- Package target: LazyCat LPK, exported as a LightOS WebShell provider.

Local build:

```bash
npm install
npm run build
cargo test
cargo run
```

Frontend development:

```bash
npm run dev
```

Open `http://127.0.0.1:5173`. Vite forwards API requests to the local backend.

For generic WebShell deployment, use `NEKO_WEBSHELL_TTY_INIT=generic`. Supported values include `lightos` and `generic`; the default is `lightos`. The white-noise directory can be overridden with `NEKO_WEBSHELL_SOUNDS_DIR`. The managed SSH key directory can be overridden with `NEKO_WEBSHELL_SSH_KEY_DIR`, and the OpenSSH config file can be overridden with `NEKO_WEBSHELL_SSH_CONFIG_FILE`.

Build the LazyCat LPK:

```bash
lzc-cli project release
```

After installation, LightOS opens it through the WebShell entry:

```text
https://<provider-domain>/?name=<name>@<owner_deploy_id>
```

LightOS and the in-instance agent run commands inside LightOS targets; SSH targets connect through the local OpenSSH process. Neko Webshell provides the interface, workspace recovery, input and output forwarding, built-in tool features, and mobile experience around the terminal.
