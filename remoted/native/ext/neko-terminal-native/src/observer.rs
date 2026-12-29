use nsh_core::prelude::Painter;
use nsh_ghostty::{
    GhosttyEngine, PaintMetrics, PaintOverlay, TerminalFrame, TerminalTheme, TerminalThemeName,
    paint_frame,
};

/// The provider's accepted PTY layout, not a measurement of the local window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Grid {
    cols: u16,
    rows: u16,
}

impl Grid {
    // Keep in sync with MAX_COLS / MAX_ROWS in the provider's src/config.rs.
    pub(super) const MAX_COLS: u16 = 500;
    pub(super) const MAX_ROWS: u16 = 200;

    pub(super) fn new(cols: u16, rows: u16) -> Option<Self> {
        matches!((cols, rows), (1..=Self::MAX_COLS, 1..=Self::MAX_ROWS))
            .then_some(Self { cols, rows })
    }
}

pub(super) struct Observer {
    engine: GhosttyEngine,
    auto_dark: Option<bool>,
}

impl Observer {
    #[cfg(test)]
    pub(super) fn has_text(&mut self, cols: u16, rows: u16, marker: &str) -> bool {
        let frame = self.engine.frame();
        (frame.cols, frame.rows) == (cols, rows)
            && frame.rows_data.iter().any(|row| {
                row.runs
                    .iter()
                    .map(|run| run.text.as_str())
                    .collect::<String>()
                    .contains(marker)
            })
    }

    pub(super) fn new(grid: Grid, dark: bool) -> Self {
        // libghostty-vt 1.0.1 defaults to direct Kitty data only. Do not enable
        // file, temporary file or shared memory media for remote output.
        let theme = TerminalTheme::from_name(TerminalThemeName::Auto, dark);
        let mut engine = GhosttyEngine::new(grid.cols, grid.rows, 2_000, theme);
        engine.set_clipboard_read_allowed(false);
        engine.set_clipboard_write_allowed(false);
        Self {
            engine,
            auto_dark: Some(dark),
        }
    }

    pub(super) fn observe(&mut self, bytes: &[u8]) {
        // Both replay and live data go through this one-way boundary. In
        // particular, never forward PtyWrite, clipboard or notification events.
        drop(self.engine.feed(bytes));
    }

    pub(super) fn apply_layout(&mut self, grid: Grid) {
        if (self.engine.cols(), self.engine.rows()) != (grid.cols, grid.rows) {
            let metrics = PaintMetrics::default();
            self.engine.resize(
                grid.cols,
                grid.rows,
                metrics.cell_width as u32,
                metrics.line_height as u32,
            );
        }
    }

    pub(super) fn paint(&mut self, width: f32, height: f32, dark: bool) -> Painter {
        if self.auto_dark != Some(dark) {
            self.engine
                .set_theme(TerminalTheme::from_name(TerminalThemeName::Auto, dark));
            self.auto_dark = Some(dark);
        }
        self.paint_metrics(PaintMetrics {
            font_family: crate::assets::FAMILY.to_owned(),
            width,
            height,
            ..Default::default()
        })
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn paint_styled(&mut self, metrics: PaintMetrics, theme: TerminalTheme) -> Painter {
        self.auto_dark = None;
        self.engine.set_theme(theme);
        self.paint_metrics(metrics)
    }

    fn paint_metrics(&mut self, metrics: PaintMetrics) -> Painter {
        let frame = self.engine.frame();
        let metrics = fit(&frame, metrics);
        let mut overlay = PaintOverlay::new(self.engine.theme());
        overlay.focused = false;
        paint_frame(&frame, &metrics, &overlay)
    }
}

// Fit the logical grid at up to 1:1. Never reflow a remote screen to fit a canvas.
fn fit(frame: &TerminalFrame, mut metrics: PaintMetrics) -> PaintMetrics {
    let scale = (metrics.width
        / (metrics.cell_width * f32::from(frame.cols) + metrics.padding * 2.0))
        .min(metrics.height / (metrics.line_height * f32::from(frame.rows) + metrics.padding * 2.0))
        .min(1.0);
    metrics.cell_width *= scale;
    metrics.line_height *= scale;
    metrics.font_size *= scale;
    metrics.padding *= scale;
    metrics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> Observer {
        Observer::new(Grid::new(100, 30).unwrap(), false)
    }

    fn line(frame: &TerminalFrame, row: usize) -> String {
        frame.rows_data[row]
            .runs
            .iter()
            .map(|run| run.text.as_str())
            .collect::<String>()
            .trim_end()
            .into()
    }

    #[test]
    fn refuse_invalid_layout_without_clamping() {
        for (cols, rows) in [(0, 1), (1, 0), (501, 1), (1, 201), (u16::MAX, u16::MAX)] {
            assert_eq!(Grid::new(cols, rows), None);
        }
        assert!(Grid::new(500, 200).is_some());
    }

    #[test]
    fn only_shared_layout_changes_the_grid() {
        let mut vt = view();
        vt.observe("共享终端".as_bytes());
        for (width, height, dark) in [
            (1440., 900., false),
            (320., 180., true),
            (390., 840., false),
        ] {
            let _ = vt.paint(width, height, dark);
            let frame = vt.engine.frame();
            assert_eq!((frame.cols, frame.rows), (100, 30));
            assert_eq!(line(&frame, 0), "共享终端");
            assert_eq!(frame.cursor.col, 8);
            let m = fit(
                &frame,
                PaintMetrics {
                    width,
                    height,
                    ..Default::default()
                },
            );
            assert!(m.cell_width * 100. + 2. * m.padding <= width + 0.01);
            assert!(m.line_height * 30. + 2. * m.padding <= height + 0.01);
        }
        vt.apply_layout(Grid::new(120, 35).unwrap());
        let frame = vt.engine.frame();
        assert_eq!((frame.cols, frame.rows), (120, 35));
        assert_eq!(line(&frame, 0), "共享终端");
    }

    #[test]
    fn replay_and_fragmented_live_output_agree_through_alternate_screen() {
        let mut replay = view();
        let mut live = view();
        for (data, alternate, visible) in [
            ("小橘\x1b[6n", false, "小橘"),
            ("\x1b[?1049h\x1b[H\x1b[32m全屏\x1b[m", true, "全屏"),
            ("\x1b[?1049l", false, "小橘"),
        ] {
            replay.observe(data.as_bytes());
            for chunk in data.as_bytes().chunks(1) {
                live.observe(chunk);
            }
            assert_eq!(live.engine.is_alternate_screen(), alternate);
            let a = replay.engine.frame();
            let b = live.engine.frame();
            assert_eq!(line(&a, 0), visible);
            assert_eq!(a.rows_data[0].runs, b.rows_data[0].runs);
            assert_eq!(a.cursor, b.cursor);
        }
    }

    // nsh-ghostty does not expose libghostty's medium switches. Pin their
    // defaults on *both* screens so a dependency update cannot enable host IO.
    #[test]
    fn kitty_media_defaults_exclude_host_resources() {
        use ghostty_vt::terminal::{Options, Terminal};
        let mut terminal = Terminal::new(Options::default()).unwrap();
        for sequence in ["", "\x1b[?1049h", "\x1b[?1049l"] {
            terminal.vt_write(sequence.as_bytes());
            assert!(!terminal.is_kitty_image_from_file_allowed().unwrap());
            assert!(!terminal.is_kitty_image_from_shared_mem_allowed().unwrap());
            assert_eq!(terminal.kitty_image_temp_file_dir().unwrap(), None);
        }
    }

    #[test]
    fn queries_and_clipboard_sequences_have_no_output_channel() {
        let mut vt = view();
        let probes =
            b"\x1b[6n\x1b[c\x1b]52;c;?\x07\x1b]52;c;YWJj\x07\x1b_Ga=q,i=7,s=1,v=1,f=24;AAAA\x1b\\";
        // A normal terminal really would have written a reply to this stream.
        let mut control = view();
        assert!(
            control
                .engine
                .feed(probes)
                .iter()
                .any(|event| matches!(event, nsh_ghostty::GhosttyEvent::PtyWrite(_)))
        );
        assert!(!vt.engine.is_clipboard_read_allowed());
        let observe: fn(&mut Observer, &[u8]) -> () = Observer::observe;
        observe(&mut vt, probes);
        observe(&mut vt, b"after");
        let frame = vt.engine.frame();
        assert_eq!(line(&frame, 0), "after");
        assert!(frame.images.is_empty());
    }
}
