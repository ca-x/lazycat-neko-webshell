//! A tab owns one interactive VT for the lifetime of its local shell. This
//! endpoint is never mounted for replay, remote streams, or mobile clients.
use nsh_core::prelude::*;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod pty;

#[derive(Clone, Copy, PartialEq, Props)]
pub struct LocalTerminalProps {
    /// Move keyboard focus to the selected tab, without restarting the shell.
    pub selected: Prop<bool>,
    /// Explicit tab activation, including when the current tab is pressed again.
    #[prop(default = 0)]
    pub focus_request: Prop<u32>,
    /// Logical points. The same preference applies across local tabs.
    #[prop(default = 14.0)]
    pub font_size: Prop<f32>,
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
    /// The process exited; its last screen stays visible until the tab closes.
    #[args(code)]
    Exited(u32),
    /// A PTY could not be opened or its I/O failed.
    Failed,
    /// The input queue is full; do not silently truncate a paste.
    InputRejected,
    /// The first successful input after congestion.
    InputResumed,
}

/// Desktop system shell. Has no script, executable, byte injection or network API.
#[component]
pub fn LocalTerminal(props: LocalTerminalProps, cx: Scope<LocalTerminalEvent>) -> impl IntoElement {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    if is_desktop() {
        return desktop(props, cx).into_element();
    }
    // Keep the bundle's declared component shape on Android, without linking a PTY.
    let _ = (props, cx);
    view().into_element()
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn desktop(props: LocalTerminalProps, cx: Scope<LocalTerminalEvent>) -> impl IntoElement {
    use self::pty::{Output, Pty};
    use nsh_ghostty::{
        GhosttyTerminal, GhosttyTerminalApi, GhosttyTerminalEvent, ghostty_terminal,
    };
    use portable_pty::PtySize;
    use std::time::Duration;

    let terminal = component_ref::<GhosttyTerminal>();
    let pty = stored(None::<Pty>);
    let (initial, layout) = async_channel::bounded(1);
    let rejected = stored(false);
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
        }
        after_answer(move || {
            if selected != props.selected.get_untracked() {
                return;
            }
            if let Some(api) = terminal.api::<GhosttyTerminalApi>() {
                if selected {
                    api.focus();
                } else {
                    api.blur();
                }
            }
        });
    });
    // The mount owner cancels this task and drops the PTY together. Never
    // reuse the queues for a new shell, even if its tab number looks the same.
    spawn(async move {
        let Ok(size) = layout.recv().await else {
            return;
        };
        let Ok((shell, events)) = Pty::launch(size) else {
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
        pty.replace(None);
    });

    let font_size = move || props.font_size.get().clamp(8.0, 40.0);
    let vt = ghostty_terminal()
        .font_size(move || Points(font_size()))
        .line_height(move || Points((font_size() * 1.4).round()))
        .font_family(move || {
            Some(SharedString::from(if props.maple.get() {
                crate::assets::MAPLE
            } else {
                crate::assets::FAMILY
            }))
        })
        .theme(nsh_ghostty::TerminalThemeName::CatppuccinMocha)
        .custom_theme(move || props.palette.get())
        .accessibility_label(SharedString::from("本机终端"))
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
            // Ghostty emits input only from its focused sink, but live query
            // replies (and focus-out reports) also arrive for background tabs.
            // These queued events always go to this VT's own PTY, never to the
            // currently selected tab or to an endpoint selected by a URL.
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
    view().element_ref(&area).flex_1().child(vt)
}
