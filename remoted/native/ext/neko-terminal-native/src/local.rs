//! A pane owns one interactive VT for the lifetime of its local shell. This
//! endpoint is never mounted for replay, remote streams, or mobile clients.
use nsh_core::prelude::*;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod pty;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) mod ssh;
mod viewport;
use viewport::LocalTerminalApi;

#[derive(Clone, Copy, Default, PartialEq, Eq, PropEnum)]
pub enum CursorStyle {
    #[default]
    Block,
    Bar,
    Underline,
}

#[derive(Clone, Copy, PartialEq, Props)]
pub struct LocalTerminalProps {
    /// Optional OpenSSH destination from an explicit desktop profile, read only on mount.
    pub ssh_target: Prop<Option<SharedString>>,
    /// An explicit, local Zellij session. Mutually exclusive with SSH.
    pub zellij_name: Prop<Option<SharedString>>,
    /// Create a named Zellij session instead of attaching to a running one.
    #[prop(default = false)]
    pub zellij_create: Prop<bool>,
    /// OpenSSH port override, or zero to respect the user's SSH configuration.
    #[prop(default = 0)]
    pub ssh_port: Prop<u16>,
    /// Move keyboard focus to the selected pane, without restarting the shell.
    pub selected: Prop<bool>,
    /// Explicit tab activation, including when the current tab is pressed again.
    #[prop(default = 0)]
    pub focus_request: Prop<u32>,
    /// Logical points. The same preference applies across local tabs.
    #[prop(default = 14.0)]
    pub font_size: Prop<f32>,
    /// Vertical spacing as a multiple of the font size.
    #[prop(default = 1.4)]
    pub line_height: Prop<f32>,
    /// Default shape unless overridden by the program.
    #[prop(default)]
    pub cursor_style: Prop<CursorStyle>,
    /// Blink the focused cursor.
    #[prop(default = false)]
    pub cursor_blink: Prop<bool>,
    /// The history capacity is read once when creating a new VT.
    #[prop(default = 10_000)]
    pub scrollback: Prop<u32>,
    /// Use the bundled Maple face first, keeping the Nerd/CJK fallbacks.
    #[prop(default = false)]
    pub maple: Prop<bool>,
    /// Ghostty color patch from the packaged WebShell catalog, not VT bytes.
    pub palette: Prop<Option<SharedString>>,
}

// Keep the same declarations in the mobile bundle without a local PTY.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
#[derive(Event)]
pub enum LocalTerminalEvent {
    /// The shell has started successfully.
    Started,
    /// The measured PTY size, in cells.
    #[args(cols, rows)]
    Grid(u32, u32),
    /// Replace the activity for this pane. An empty name removes a prior status.
    #[args(name, status, description)]
    Program(String, String, String),
    /// The process exited; its last screen stays visible until the pane closes.
    #[args(code)]
    Exited(u32),
    /// A PTY could not be opened or its I/O failed.
    Failed,
    /// The input queue is full; do not silently truncate a paste.
    InputRejected,
    /// The first successful input after congestion.
    InputResumed,
    /// Text arrived on a retired input sink before the platform applied blur.
    InputDiscarded,
    /// A file was dropped into this selected pane, pending review.
    FileDropped,
}

/// Desktop system shell or OpenSSH session. No scripts, arbitrary executables or byte injection.
#[component(methods = LocalTerminalApi)]
pub fn LocalTerminal(props: LocalTerminalProps, cx: Scope<LocalTerminalEvent>) -> impl IntoElement {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    if is_desktop() {
        return desktop(props, cx).into_element();
    }
    // Keep the bundle's declared component shape on Android, without linking a PTY.
    let _ = props;
    cx.methods(LocalTerminalApi(
        component_ref(),
        Default::default(),
        std::rc::Rc::new(|_| false),
    ));
    view().into_element()
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn desktop(props: LocalTerminalProps, cx: Scope<LocalTerminalEvent>) -> impl IntoElement {
    use self::pty::{Output, Pty};
    use nsh_ghostty::{
        GhosttyCursorStyle, GhosttyTerminal, GhosttyTerminalApi, GhosttyTerminalEvent,
        ghostty_terminal,
    };
    use portable_pty::PtySize;
    use std::time::Duration;

    let destination = props.ssh_target.get_untracked();
    let port = props.ssh_port.get_untracked();
    let zellij = props.zellij_name.get_untracked();
    let create = props.zellij_create.get_untracked();
    let label = if destination.is_some() {
        "SSH 终端"
    } else {
        "本机终端"
    };
    let terminal = component_ref::<GhosttyTerminal>();
    let pty = stored(None::<Pty>);
    let files = match destination.as_ref() {
        Some(host) => crate::files::Slot::ssh(host.to_string(), port),
        None => crate::files::Slot::local(),
    };
    // Insertion is an explicit action from the file dialog. Only the host's
    // quoted argument for this exact PTY can pass; never add a line ending.
    cx.methods(LocalTerminalApi(
        terminal,
        files.clone(),
        std::rc::Rc::new(move |text| {
            pty.with(|slot| {
                slot.as_ref()
                    .is_some_and(|shell| shell.input(text.as_bytes()))
            })
        }),
    ));
    let (initial, layout) = async_channel::bounded(1);
    let rejected = stored(false);
    let discarded = stored(false);
    let area = element_ref();
    let focused = signal(false);
    let focus_generation = stored(0u64);
    area.on_focus_in(move || focused.set(true));
    area.on_focus_out(move || {
        focus_generation.with(|epoch| *epoch = epoch.wrapping_add(1));
        focused.set(false);
    });
    // Only explicit shortcuts on the focused terminal may access the
    // clipboard. OSC 52 reads and writes remain disabled on the VT.
    effect(move || {
        use nsh_core::keymap::{OverFocused, When};
        if !props.selected.get() || !focused.get() {
            return;
        }
        let keys = KeyOptions {
            when: When::Always,
            over_focused: OverFocused::Always,
            ..Default::default()
        };
        let mac = cfg!(target_os = "macos");
        on_key_with(
            if mac { "cmd+c" } else { "ctrl+shift+c" },
            keys,
            move |_| {
                if let Some(api) = terminal.api::<GhosttyTerminalApi>() {
                    let text = api.selection_text();
                    if !text.is_empty() {
                        drop(set_clipboard_text(text));
                    }
                }
            },
        );
        on_key_with(
            if mac { "cmd+v" } else { "ctrl+shift+v" },
            keys,
            move |_| {
                if pty.with(|slot| slot.is_none()) {
                    return;
                }
                // Leave and return to the same tab still invalidates a pending read.
                let epoch = focus_generation.with(|value| *value);
                spawn(async move {
                    let text = clipboard_text().await;
                    if !text.is_empty()
                        && props.selected.get_untracked()
                        && focused.get_untracked()
                        && focus_generation.with(|value| *value == epoch)
                        && let Some(api) = terminal.api::<GhosttyTerminalApi>()
                    {
                        api.paste(text);
                    }
                });
            },
        );
    });
    effect(move || {
        let selected = props.selected.get();
        if selected {
            props.focus_request.get();
            discarded.replace(false);
        }
        // Selection is already the workspace's answer. Retire the old input
        // sink in this commit, not after a second JS round trip. A new pane
        // without a mounted sink gets its initial focus on Output::Started.
        if let Some(api) = terminal.api::<GhosttyTerminalApi>() {
            if selected {
                api.focus();
            } else {
                api.blur();
            }
        }
    });
    // The mount owner cancels this task and drops the PTY together. Never
    // reuse the queues for a new shell, even if its tab number looks the same.
    let session_files = files.clone();
    spawn(async move {
        let Ok(size) = layout.recv().await else {
            return;
        };
        // An explicit backend failure must never leave a local fallback prompt.
        let session = match (destination, zellij) {
            (Some(target), None) => {
                ssh::command(&target, port).and_then(|cmd| Pty::launch_program(size, cmd))
            }
            (None, Some(name)) => crate::plugins::desktop::zellij_command(name.to_string(), create)
                .await
                .and_then(|cmd| Pty::launch_program(size, cmd)),
            (None, None) if !create => Pty::launch(size),
            _ => Err(std::io::ErrorKind::InvalidInput.into()),
        };
        let Ok((shell, events)) = session else {
            session_files.retire();
            cx.emit(LocalTerminalEvent::Failed);
            return;
        };
        pty.replace(Some(shell));
        let mut batch = 0;
        while let Ok(event) = events.recv().await {
            let Some(api) = terminal.api::<GhosttyTerminalApi>() else {
                break;
            };
            match event {
                Output::Started => {
                    cx.emit(LocalTerminalEvent::Started);
                    if props.selected.get_untracked() {
                        api.focus();
                    }
                }
                Output::Bytes(bytes) => {
                    // This VT is the sole live endpoint for an unshared local
                    // PTY. No reply path is installed on any shared observer.
                    api.write_bytes(&bytes);
                    batch += bytes.len();
                    if batch >= 128 * 1024 {
                        batch = 0;
                        // Hidden windows may receive no animation frames.
                        timer(Duration::from_millis(1)).await;
                    }
                }
                Output::Program(program) => {
                    let (name, status, description) = program
                        .map(|p| (p.name, p.status, p.description))
                        .unwrap_or_default();
                    cx.emit(LocalTerminalEvent::Program(name, status, description));
                }
                Output::Exited(code) => {
                    cx.emit(LocalTerminalEvent::Exited(code));
                    break;
                }
                Output::Failed => {
                    cx.emit(LocalTerminalEvent::Failed);
                    break;
                }
            }
        }
        session_files.retire();
        pty.replace(None);
    });

    let font_size = move || props.font_size.get().clamp(8.0, 40.0);
    let vt = ghostty_terminal()
        .font_size(move || Points(font_size()))
        .line_height(move || {
            Points((font_size() * props.line_height.get().clamp(1.05, 1.6)).round())
        })
        .cursor_style(move || match props.cursor_style.get() {
            CursorStyle::Block => GhosttyCursorStyle::Block,
            CursorStyle::Bar => GhosttyCursorStyle::Bar,
            CursorStyle::Underline => GhosttyCursorStyle::Underline,
        })
        .cursor_blink(move || props.cursor_blink.get())
        .scrollback(move || props.scrollback.get().clamp(1_000, 100_000))
        .font_family(move || {
            Some(SharedString::from(if props.maple.get() {
                crate::assets::MAPLE
            } else {
                crate::assets::FAMILY
            }))
        })
        .theme(nsh_ghostty::TerminalThemeName::CatppuccinMocha)
        .custom_theme(move || props.palette.get())
        .accessibility_label(SharedString::from(label))
        .clipboard_write(false)
        .clipboard_read(false)
        .component_ref(&terminal)
        .on_resize(move |ev: &GhosttyTerminalEvent| {
            let GhosttyTerminalEvent::Resize(cols, rows) = *ev else {
                return;
            };
            let size = PtySize {
                cols: cols as u16,
                rows: rows as u16,
                ..Default::default()
            };
            pty.with(|session| match session {
                Some(shell) => {
                    shell.resize(size);
                }
                None => {
                    let _ = initial.try_send(size);
                }
            });
            cx.emit(LocalTerminalEvent::Grid(cols, rows));
        })
        .on_data(move |text: &SharedString| {
            // The OS may have already queued text for this input when the app
            // changed panes. Never redirect it to a different PTY, or let the
            // old shell execute it. Keep the VT's own reply path live.
            if !props.selected.get_untracked() && pty::is_typing(text.as_bytes()) {
                if !discarded.replace(true) {
                    cx.emit(LocalTerminalEvent::InputDiscarded);
                }
                return;
            }
            if let Some(accepted) =
                pty.with(|slot| slot.as_ref().map(|shell| shell.input(text.as_bytes())))
            {
                let was_rejected = rejected.replace(!accepted);
                if !accepted {
                    cx.emit(LocalTerminalEvent::InputRejected);
                } else if was_rejected {
                    cx.emit(LocalTerminalEvent::InputResumed);
                }
            }
        })
        .flex_1();
    view()
        .element_ref(&area)
        .flex_1()
        .child(vt)
        .on_file_drop(move |event: &FileDropEvent| {
            if props.selected.get_untracked() && files.dropped(event) {
                cx.emit(LocalTerminalEvent::FileDropped);
            }
        })
}
