//! The owner-scoped NSH task polls both sides of one attachment. Dropping it
//! on unmount drops even an in-flight open/write; no detached IO task or retry.
use super::{
    Event, Input, ManagedTerminalApi, ManagedTerminalEvent as Notice, ManagedTerminalProps,
    Session, hc, herdr,
};
use crate::{
    files::Slot,
    observer::{Grid, Observer},
};
use async_channel::{Receiver, Sender, bounded};
use nsh_core::prelude::*;
use nsh_ghostty::{PaintMetrics, TerminalTheme, TerminalThemeName, painter::format_font_css};
use std::{path::PathBuf, pin::pin, rc::Rc, time::Duration};

const INPUT_CAPACITY: usize = 64;
const OUTPUT_CAPACITY: usize = 8;
const DISCONNECTED: &str = "托管终端连接已断开，未收到退出状态。";
const FAILED: &str = "托管终端连接失败，请检查后端和会话是否可用。";
const BAD_GRID: &str = "托管终端未提供有效的网格尺寸。";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Hc,
    Herdr,
}

impl Backend {
    fn parse(name: &str) -> Result<Self, &'static str> {
        match name {
            "hc" => Ok(Self::Hc),
            "herdr" => Ok(Self::Herdr),
            _ => Err("不支持的托管终端后端。"),
        }
    }

    fn can_resize(self, id: Option<&str>) -> bool {
        // Never resize a shared Herdr pane or an existing attachment. Even
        // for a new hc terminal this is only a request: wait for its Grid.
        self == Self::Hc && id.is_none()
    }
}

fn root() -> Result<PathBuf, &'static str> {
    nsh_core::data_dir().ok_or("无法访问应用数据目录。")
}

pub(super) async fn list(name: &str) -> Result<Vec<Session>, &'static str> {
    let backend = Backend::parse(name)?;
    let root = root()?;
    match backend {
        Backend::Hc => hc::list(&root).await.map_err(|_| "无法读取 hc 会话列表。"),
        Backend::Herdr => herdr::list(&root)
            .await
            .map_err(|_| "无法读取 Herdr 会话列表。"),
    }
}

// Measure with the same bundled face, sample and fallback as GhosttyTerminal.
fn metrics(font_size: f32, (width, height): (f32, f32)) -> PaintMetrics {
    let font_size = if font_size.is_finite() {
        font_size.clamp(8., 40.)
    } else {
        14.
    };
    let family = crate::assets::FAMILY;
    let css = format_font_css(family, font_size, false, false);
    let measured = measure_text(&css, "0000000000").0 / 10.;
    PaintMetrics {
        font_family: family.to_owned(),
        font_size,
        cell_width: if measured.is_finite() && measured > 0.5 {
            measured
        } else {
            font_size * 0.6
        },
        line_height: (font_size * 1.4).round(),
        width,
        height,
        ..Default::default()
    }
}

fn proposal(m: &PaintMetrics) -> Option<(u16, u16)> {
    // Ignore transient layouts too small to fit even one cell. A create
    // request is one-shot and must not be made for a collapsed pane.
    let cells = |size: f32, cell: f32, max: u16| {
        let count = ((size - 2. * m.padding) / cell).floor();
        (count.is_finite() && count >= 1.).then(|| count.min(f32::from(max)) as u16)
    };
    Some((
        cells(m.width, m.cell_width, Grid::MAX_COLS)?,
        cells(m.height, m.line_height, Grid::MAX_ROWS)?,
    ))
}

fn theme_patch(dark: bool, palette: Option<&str>) -> TerminalTheme {
    let base = TerminalTheme::from_name(TerminalThemeName::Auto, dark);
    palette
        .filter(|json| json.len() <= 64 * 1024)
        .and_then(|json| base.apply_custom_json(json).ok())
        .unwrap_or(base)
}

#[derive(Default)]
struct Screen(Option<(Grid, Observer)>);

impl Screen {
    fn apply(
        &mut self,
        event: Event,
        dark: bool,
        mut emit: impl FnMut(Notice),
    ) -> Result<Option<u32>, &'static str> {
        match event {
            Event::Created(id) => emit(Notice::Created(id)),
            Event::Grid(cols, rows) => {
                let grid = Grid::new(cols, rows).ok_or(BAD_GRID)?;
                let first = self.0.is_none();
                if let Some((current, vt)) = &mut self.0 {
                    if *current == grid {
                        return Ok(None);
                    }
                    vt.apply_layout(grid);
                    *current = grid;
                } else {
                    self.0 = Some((grid, Observer::new(grid, dark)));
                }
                emit(Notice::Grid(cols.into(), rows.into()));
                if first {
                    emit(Notice::Started);
                }
            }
            Event::Snapshot(bytes) => {
                // Replacement, not a suffix of the previous VT parser state.
                let (grid, vt) = self.0.as_mut().ok_or(BAD_GRID)?;
                *vt = Observer::new(*grid, dark);
                vt.observe(&bytes);
            }
            Event::Bytes(bytes) => self.0.as_mut().ok_or(BAD_GRID)?.1.observe(&bytes),
            Event::Exit(code) => return Ok(Some(code)),
        }
        Ok(None)
    }
}

fn input_api(
    files: Slot,
    keys: Sender<Input>,
    enabled: impl Fn() -> bool + 'static,
) -> ManagedTerminalApi {
    ManagedTerminalApi {
        files,
        send: Rc::new(move |data| {
            !keys.is_closed()
                && enabled()
                && keys.try_send(Input::Data(data.bytes().to_vec())).is_ok()
        }),
    }
}

// If a resize was discarded too, the next selection needs a fresh proposal.
fn discard(input: &Receiver<Input>) -> bool {
    let mut resize = false;
    while let Ok(item) = input.try_recv() {
        resize |= matches!(item, Input::Resize(..));
    }
    resize
}

// Closing an async_channel alone still allows all queued inputs to be read.
struct Attachment {
    input: Receiver<Input>,
    files: Slot,
}

impl Drop for Attachment {
    fn drop(&mut self) {
        self.input.close();
        discard(&self.input);
        self.files.retire();
    }
}

async fn drive(
    run: impl Future<Output = anyhow::Result<()>>,
    events: Receiver<Event>,
    input: &Receiver<Input>,
    mut receive: impl FnMut(Event) -> Result<Option<u32>, &'static str>,
) -> Result<u32, &'static str> {
    let mut run = pin!(run);
    let mut ended = None;
    let (mut records, mut bytes) = (0, 0);
    loop {
        let event = tokio::select! {
            biased;
            event = events.recv() => event.map_err(|_| ended.unwrap_or(DISCONNECTED))?,
            result = &mut run, if ended.is_none() => {
                // run can finish in the same poll that enqueues the final
                // screen and Exit. Drain those in order, never invent code 0.
                input.close();
                discard(input);
                events.close();
                ended = Some(if result.is_ok() { DISCONNECTED } else { FAILED });
                continue;
            }
        };
        records += 1;
        if let Event::Snapshot(data) | Event::Bytes(data) = &event {
            bytes += data.len();
        }
        if let Some(code) = receive(event)? {
            return Ok(code);
        }
        if records >= 32 || bytes >= 128 * 1024 {
            (records, bytes) = (0, 0);
            // Yield even for a hidden pane with no animation frames.
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

pub(super) fn mount(
    props: ManagedTerminalProps,
    cx: Scope<Notice>,
    files: Slot,
) -> impl IntoElement {
    let backend = Backend::parse(&props.backend.get_untracked());
    let id = props.session_id.get_untracked();
    let resize = backend.is_ok_and(|b| b.can_resize(id.as_deref()));
    let ready = signal(false);
    let size = signal((0., 0.));
    let paint = computed(move || metrics(props.font_size.get(), size.get()));
    let colors = computed(move || theme_patch(dark(), props.palette.get().as_deref()));
    let screen = stored(Screen::default());
    let revision = signal(0u64);
    let (input, pending) = bounded(INPUT_CAPACITY);
    let attachment = Attachment {
        input: pending.clone(),
        files: files.clone(),
    };
    cx.methods(input_api(files.clone(), input.clone(), move || {
        ready.get_untracked() && props.selected.get_untracked()
    }));

    let (first, layout) = bounded(1);
    let requested = stored(None);
    effect(move || {
        let selected = props.selected.get();
        if !selected && discard(&pending) {
            requested.replace(None);
        }
        let Some(cells) = paint.with(proposal) else {
            return;
        };
        if !ready.get() {
            if first.try_send(cells).is_ok() {
                requested.replace(Some(cells));
            }
        } else if selected && resize && !input.is_closed() && requested.get() != Some(cells) {
            // The effect owns this debounce: a newer layout, deselection or
            // unmount cancels it, including a send blocked by a full queue.
            let input = input.clone();
            spawn(async move {
                timer(Duration::from_millis(50)).await;
                if input.send(Input::Resize(cells.0, cells.1)).await.is_ok() {
                    requested.replace(Some(cells));
                }
            });
        }
    });

    spawn(async move {
        let outcome = async {
            let backend = backend?;
            let root = root()?;
            let id = id.as_deref();
            if id.is_some_and(|id| id.trim().is_empty() || id.chars().any(char::is_control)) {
                return Err("无效的托管终端会话。");
            }
            let (cols, rows) = layout.recv().await.map_err(|_| BAD_GRID)?;
            drop(layout);
            let (tx, events) = bounded(OUTPUT_CAPACITY);
            let rx = attachment.input.clone();
            let run = async {
                match backend {
                    Backend::Hc => hc::run(&root, id, cols, rows, rx, tx).await,
                    Backend::Herdr => herdr::run(&root, id, cols, rows, rx, tx).await,
                }
            };
            drive(run, events, &attachment.input, |event| {
                let exit = screen.with(|s| {
                    s.apply(event, dark(), |notice| {
                        if matches!(notice, Notice::Started) {
                            ready.set(true);
                        }
                        cx.emit(notice);
                    })
                })?;
                revision.update(|rev| *rev = rev.wrapping_add(1));
                Ok(exit)
            })
            .await
        }
        .await;
        ready.set(false);
        drop(attachment);
        cx.emit(match outcome {
            Ok(code) => Notice::Exited(code),
            Err(message) => Notice::Failed(message.into()),
        });
    });

    canvas(move || {
        revision.get();
        let metrics = paint.get();
        if proposal(&metrics).is_none() {
            return Painter::default();
        }
        screen.with(|s| match &mut s.0 {
            Some((_, vt)) => vt.paint_styled(metrics, colors.get()),
            None => Painter::default(),
        })
    })
    .flex_1()
    .on_file_drop(move |event: &FileDropEvent| {
        if props.selected.get_untracked() && ready.get_untracked() && files.dropped(event) {
            cx.emit(Notice::FileDropped);
        }
    })
    .on_layout(move |bounds: &Bounds<Points>| {
        let next = (bounds.size.width.0, bounds.size.height.0);
        if size.get_untracked() != next {
            size.set(next);
        }
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
