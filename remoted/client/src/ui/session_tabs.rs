use crate::{
    controller::{Model, PaneKind},
    preferences::tr,
    ui::{
        controls::{
            control_size,
            icons::{self, Icon},
        },
        herdr::Agent,
        navigation::{Section, TabDirection},
        resources,
        state::Ui,
    },
};
use nsh_base::{context_menu, theme};
use nsh_core::prelude::*;

#[path = "tab_actions.rs"]
mod actions;

#[derive(Clone, PartialEq, Eq)]
enum Target {
    Stream(String),
    Herdr(String),
}
#[derive(Clone, PartialEq, Eq)]
struct Entry {
    key: String,
    title: String,
    target: Target,
    active: bool,
    agent: Option<Agent>,
    streams: Vec<String>,
}

fn entries(model: &Model, section: Section, workspace: &str, active: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    if section == Section::Herdr && !model.herdr_grant.is_empty() {
        for tab in model
            .herdr_workspace
            .tabs
            .iter()
            .filter(|tab| tab.workspace_id == workspace)
        {
            let panes = model
                .herdr_workspace
                .panes
                .iter()
                .filter(|pane| pane.tab_id == tab.tab_id)
                .collect::<Vec<_>>();
            let current = panes.iter().find(|pane| {
                model.panes.iter().any(|open| {
                    open.stream == active
                        && open.herdr_grant.as_deref() == Some(model.herdr_grant.as_str())
                        && open.herdr_pane_id.as_deref() == Some(pane.pane_id.as_str())
                })
            });
            if let Some(pane) = current.copied().or_else(|| {
                model
                    .herdr_workspace
                    .preferred_pane(workspace, Some(&tab.tab_id))
            }) {
                entries.push(Entry {
                    key: format!("tab:{}:{}", model.herdr_grant, tab.tab_id),
                    title: tab.label.clone(),
                    target: Target::Herdr(pane.pane_id.clone()),
                    active: current.is_some(),
                    agent: model
                        .herdr_workspace
                        .agents
                        .iter()
                        .find(|agent| agent.pane_id == pane.pane_id)
                        .cloned(),
                    streams: model
                        .panes
                        .iter()
                        .filter(|open| {
                            open.herdr_grant.as_deref() == Some(model.herdr_grant.as_str())
                                && panes.iter().any(|pane| {
                                    open.herdr_pane_id.as_deref() == Some(pane.pane_id.as_str())
                                })
                        })
                        .map(|open| open.stream.clone())
                        .collect(),
                });
            }
        }
        for pane in model.herdr_workspace.panes.iter().filter(|pane| {
            (workspace.is_empty() || pane.workspace_id == workspace)
                && !model
                    .herdr_workspace
                    .tabs
                    .iter()
                    .any(|tab| tab.tab_id == pane.tab_id)
        }) {
            entries.push(Entry {
                key: format!("pane:{}:{}", model.herdr_grant, pane.pane_id),
                title: pane.title.clone(),
                target: Target::Herdr(pane.pane_id.clone()),
                active: model.panes.iter().any(|open| {
                    open.stream == active
                        && open.herdr_grant.as_deref() == Some(model.herdr_grant.as_str())
                        && open.herdr_pane_id.as_deref() == Some(pane.pane_id.as_str())
                }),
                agent: model
                    .herdr_workspace
                    .agents
                    .iter()
                    .find(|agent| agent.pane_id == pane.pane_id)
                    .cloned(),
                streams: model
                    .panes
                    .iter()
                    .filter(|open| {
                        open.herdr_grant.as_deref() == Some(model.herdr_grant.as_str())
                            && open.herdr_pane_id.as_deref() == Some(pane.pane_id.as_str())
                    })
                    .map(|open| open.stream.clone())
                    .collect(),
            });
        }
    }
    for pane in model.panes.iter().filter(|pane| match section {
        Section::Terminal => pane.kind == PaneKind::Terminal,
        Section::Herdr => pane.kind == PaneKind::Herdr,
    }) {
        if section == Section::Herdr && entries.iter().any(|entry| matches!(&entry.target, Target::Herdr(id)
            if pane.herdr_grant.as_deref() == Some(model.herdr_grant.as_str()) && pane.herdr_pane_id.as_deref() == Some(id.as_str()))) { continue; }
        // An opened pane in the selected space is represented by its tab, even when it isn't the lead pane.
        if section == Section::Herdr
            && pane.herdr_grant.as_deref() == Some(model.herdr_grant.as_str())
            && pane.herdr_pane_id.as_ref().is_some_and(|id| {
                model
                    .herdr_workspace
                    .panes
                    .iter()
                    .any(|source| source.pane_id == *id)
            })
        {
            continue;
        }
        entries.push(Entry {
            key: format!("stream:{}", pane.stream),
            title: pane.name.clone(),
            target: Target::Stream(pane.stream.clone()),
            active: pane.stream == active,
            agent: icons::primary_program(&pane.programs).map(|record| Agent {
                pane_id: pane.stream.clone(),
                kind: record.app.clone().unwrap_or_default(),
                status: Some(icons::program_status(record.state).into()),
                ..Agent::default()
            }),
            streams: vec![pane.stream.clone()],
        });
    }
    entries
}

fn identity(ui: Ui, entry: ReadSignal<Entry>) -> impl IntoElement {
    let agent = computed(move || entry.with(|entry| entry.agent.clone()));
    view()
        .w(px(34.0))
        .flex_shrink(0.0)
        .flex_row()
        .items_center()
        .child(dynamic(move || {
            if let Some(agent) = agent.get() {
                view()
                    .flex_row()
                    .gap_1()
                    .child(icons::agent_with_status(
                        &agent.kind,
                        agent.status.as_deref(),
                    ))
                    .child(icons::activity(agent.status.as_deref()))
                    .into_element()
            } else {
                icons::render(if ui.navigation.section.get_untracked() == Section::Herdr {
                    Icon::Herdr
                } else {
                    Icon::Terminal
                })
                .into_element()
            }
        }))
}

fn select(ui: Ui, target: Target) {
    match target {
        Target::Herdr(id) => resources::open_pane(ui, &id),
        Target::Stream(stream) => {
            ui.active.set(stream);
            ui.navigation.show_session();
        }
    }
}

fn activate(ui: Ui, tab: Entry) {
    ui.navigation.focused_tab.set(None);
    select(ui, tab.target);
    let stream = ui.active.get_untracked();
    if tab.streams.contains(&stream) {
        ui.navigation.terminal_focus_request.set(Some(stream));
    }
}

const TAB_GAP: f32 = 4.0;

fn tab_width(viewport: f32, count: usize) -> f32 {
    let count = count.max(1) as f32;
    ((viewport - TAB_GAP * (count - 1.0)) / count).clamp(140.0, 200.0)
}

fn reveal_offset(index: usize, width: f32, viewport: f32, offset: f32) -> f32 {
    let left = index as f32 * (width + TAB_GAP);
    offset.clamp((left + width - viewport).max(0.0).min(left), left)
}

pub fn render(ui: Ui) -> impl IntoElement {
    let tabs = computed(move || {
        ui.model.with(|model| {
            entries(
                model,
                ui.navigation.section.get(),
                &resources::current_workspace(ui),
                &ui.active.get(),
            )
            .into_iter()
            .filter(|entry| !entry.streams.is_empty() || !ui.tab_dismissed(&entry.key))
            .collect::<Vec<_>>()
        })
    });
    let focus_request = signal(None::<usize>);
    let viewport = signal(0.0_f32);
    let offset = signal(0.0_f32);
    let reference = element_ref();
    let width = computed(move || tab_width(viewport.get(), tabs.with(Vec::len)));
    let selection = computed(move || {
        tabs.with(|items| {
            items
                .iter()
                .enumerate()
                .find(|(_, tab)| tab.active)
                .map(|(index, tab)| (tab.key.clone(), index, items.len()))
        })
    });
    let reveal = move |index: usize| {
        let available = viewport.get_untracked();
        if available <= 0.0 {
            return;
        }
        let destination = reveal_offset(
            index,
            width.get_untracked(),
            available,
            offset.get_untracked(),
        );
        if destination != offset.get_untracked() {
            reference.scroll_to_offset(px(destination), false);
        }
    };
    effect(move || {
        let _ = viewport.get();
        if let Some((_, index, _)) = selection.get() {
            reveal(index);
        }
    });
    effect(move || {
        let Some(direction) = ui.navigation.step_tab.get() else {
            return;
        };
        ui.navigation.step_tab.set(None);
        let Some((_, current, count)) = selection.get_untracked() else {
            return;
        };
        let next = direction.index(current, count);
        let tab = tabs.with_untracked(|items| items[next].clone());
        reveal(next);
        if os() == nsh_core::platform::Os::Windows {
            // Win32's focus chain contains native editors only.
            activate(ui, tab);
        } else {
            ui.navigation.focused_tab.set(Some(tab.key));
            focus_request.set(Some(next));
            select(ui, tab.target);
        }
    });
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .min_w(px(0.0))
        .child(
            scroll()
                .horizontal()
                .element_ref(&reference)
                .on_layout(move |bounds: &Bounds<Points>| viewport.set(bounds.size.width.0))
                .on_scroll(move |event: &ScrollEvent| offset.set(event.offset.x.0))
                .test_id("session-tabs")
                .flex_1()
                .min_w(px(0.0))
                .child(
                    view()
                        .role(AccessibilityRole::Tablist)
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(each(
                            move || tabs.get(),
                            |entry| entry.key.clone(),
                            move |entry, index| {
                                render_tab(ui, entry, index, tabs, width, focus_request, reveal)
                            },
                        )),
                ),
        )
        .child(when(
            move || tabs.with(Vec::is_empty),
            move || {
                text(move || {
                    tr(if ui.navigation.section.get() == Section::Herdr {
                        "Herdr 工作区"
                    } else {
                        "终端会话"
                    })
                })
                .text_sm()
            },
        ))
        .child(actions::add_button(ui))
}

fn render_tab(
    ui: Ui,
    entry: ReadSignal<Entry>,
    index: ReadSignal<usize>,
    tabs: Memo<Vec<Entry>>,
    width: Memo<f32>,
    focus_request: Signal<Option<usize>>,
    reveal: impl Fn(usize) + Copy + 'static,
) -> impl IntoElement {
    let reveal_entry = move || reveal(index.get_untracked());
    let target = element_ref();
    let focused = signal(false);
    let key = entry.with_untracked(|entry| entry.key.clone());
    cleanup(move || {
        if ui.navigation.focused_tab.try_get().flatten().as_ref() == Some(&key) {
            ui.navigation.focused_tab.try_set(None);
        }
    });
    effect(move || {
        if !focused.get() {
            return;
        }
        for key in [
            "left",
            "right",
            "home",
            "end",
            "ctrl+pageup",
            "ctrl+pagedown",
        ] {
            on_key(key, move |_| {
                tabs.with_untracked(|items| {
                    let index = index.get_untracked();
                    let count = items.len();
                    if count == 0 {
                        return;
                    }
                    let next = match key {
                        "home" => 0,
                        "end" => count - 1,
                        "left" | "ctrl+pageup" => TabDirection::Previous.index(index, count),
                        _ => TabDirection::Next.index(index, count),
                    };
                    ui.navigation.focused_tab.set(Some(items[next].key.clone()));
                    ui.navigation.terminal_focus_request.set(None);
                    focus_request.set(Some(next));
                    reveal(next);
                    select(ui, items[next].target.clone());
                });
            });
        }
    });

    effect(move || {
        if focus_request.get() == Some(index.get_untracked()) {
            target.focus();
            focus_request.set(None);
        }
    });
    context_menu()
        .popup_style(super::super::terminal_view::interaction::menu_surface)
        .trigger(
            view()
                .test_id("session-tab")
                .tooltip(crate::ui::controls::literal_tooltip(move || {
                    entry.with(|e| e.title.clone())
                }))
                .w(move || px(width.get()))
                .flex_row()
                .items_center()
                .flex_shrink(0.0)
                .rounded(move || theme().radius)
                .style_when(
                    move || entry.with(|entry| entry.active),
                    |style| style.bg(move || theme().accent),
                )
                .child(
                    view()
                        .element_ref(&target)
                        .role(AccessibilityRole::Tab)
                        .focusable(true)
                        .label(move || entry.with(|e| e.title.clone()))
                        .on_focus(move || {
                            focused.set(true);
                            ui.navigation
                                .focused_tab
                                .set(Some(entry.with_untracked(|entry| entry.key.clone())));
                            reveal_entry();
                        })
                        .on_blur(move || {
                            focused.set(false);
                            if ui.navigation.focused_tab.with_untracked(|key| {
                                entry.with_untracked(|tab| key.as_ref() == Some(&tab.key))
                            }) {
                                ui.navigation.focused_tab.set(None);
                            }
                        })
                        .accessibility_state(move || nsh_core::AccessibilityState {
                            selected: entry.with(|entry| entry.active),
                            ..Default::default()
                        })
                        .on_press(move || {
                            reveal_entry();
                            activate(ui, entry.get_untracked());
                        })
                        .min_h(control_size)
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().background.opacity(0.0))
                        .hover(|style| style.bg(move || theme().secondary))
                        .focus(|style| style.outline(px(2.0)).outline_color(move || theme().ring))
                        .active(|style| style.opacity(0.75))
                        .child(identity(ui, entry))
                        .child(
                            text(move || entry.with(|entry| entry.title.clone()))
                                .text_sm()
                                .truncate()
                                .flex_1()
                                .min_w(px(0.0)),
                        ),
                )
                .child(crate::ui::controls::icon_action(
                    Icon::Close,
                    move || {
                        format!(
                            "{} · {}",
                            tr("关闭此窗格连接"),
                            entry.with(|entry| entry.title.clone())
                        )
                    },
                    || false,
                    || false,
                    move || {
                        let entry = entry.get_untracked();
                        ui.dismiss_tab(&entry.key);
                        actions::detach(ui, &entry.streams);
                    },
                )),
        )
        .child(super::super::terminal_view::interaction::menu_action(
            "关闭此窗格连接",
            || false,
            move || {
                let entry = entry.get_untracked();
                ui.dismiss_tab(&entry.key);
                actions::detach(ui, &entry.streams);
            },
        ))
}

#[cfg(all(test, not(target_os = "android")))]
#[path = "session_tabs_tests.rs"]
mod tests;
