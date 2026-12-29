//! One live tracker per PTY. Only presentation data crosses to the UI.
use super::{Output, PtySize, Sender};
use neko_program_status::{BlockedKind, ProgramRecord, ProgramState, Tracker};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub status: String,
    pub description: String,
}

// Same priority and first-record tie break as WebShell's programStatusForPane.
fn activity(state: ProgramState) -> (u8, &'static str) {
    match state {
        ProgramState::Error => (0, "error"),
        ProgramState::Blocked => (1, "blocked"),
        ProgramState::Working => (2, "working"),
        ProgramState::Done => (3, "done"),
        ProgramState::Idle => (4, "idle"),
    }
}

fn presentation(records: Vec<ProgramRecord>) -> Option<Program> {
    let record = records.into_iter().min_by_key(|r| activity(r.state).0)?;
    let mut details = Vec::new();
    if let Some(percent) = record.progress {
        details.push(format!("{percent}%"));
    }
    if let Some(kind) = record.kind {
        let reason = match kind {
            BlockedKind::Permission => "等待授权",
            BlockedKind::Question => "等待回答",
            BlockedKind::Auth => "等待登录",
        };
        details.push(reason.to_owned());
    }
    if let Some(title) = record.title {
        details.push(title);
    }
    if let Some(message) = record.msg {
        details.push(message.chars().take(240).collect());
    }
    Some(Program {
        name: record.app.unwrap_or_else(|| "Agent".into()),
        status: activity(record.state).1.into(),
        description: details.join(" · "),
    })
}

#[derive(Default)]
pub(super) struct Status {
    tracker: Tracker,
    revision: Option<u64>,
    current: Option<Program>,
    cols: u16,
    rows: u16,
    #[cfg(target_os = "linux")]
    last_check: Option<(u32, std::time::Instant)>,
    #[cfg(target_os = "linux")]
    foreign_group: Option<u32>,
}

impl Status {
    pub(super) fn resize(&mut self, size: PtySize) {
        // Bound just the detector's viewport like the provider. Never resize
        // the real PTY or Ghostty to fit the detector.
        self.cols = size.cols.clamp(1, 500);
        self.rows = size.rows.clamp(1, 200);
        self.tracker.resize(self.cols, self.rows);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn foreground(&mut self, master: &dyn portable_pty::MasterPty) {
        use std::os::unix::fs::MetadataExt;
        use std::time::{Duration, Instant};

        // Only tcgetpgrp on this PTY can supply a candidate. Check changes
        // immediately, but don't stat /proc on every read of a busy job.
        let Some(group) = master
            .process_group_leader()
            .and_then(|pid| u32::try_from(pid).ok())
        else {
            return;
        };
        if self
            .last_check
            .is_some_and(|(last, at)| last == group && at.elapsed() < Duration::from_millis(300))
        {
            return;
        }
        self.last_check = Some((group, Instant::now()));
        let Ok(owner) = std::fs::metadata(format!("/proc/{group}")) else {
            return;
        };
        // The adapter retains its previous identity on inspection failure.
        // A known change of user (e.g. su) must instead discard the previous
        // screen and pending bytes, while still accepting native OSC reports.
        let foreign = (owner.uid() != nix::unistd::geteuid().as_raw()).then_some(group);
        if self.foreign_group != foreign {
            self.foreign_group = foreign;
            self.tracker = Tracker::default();
            self.tracker.resize(self.cols, self.rows);
            self.revision = None;
        }
        if foreign.is_none() {
            // Identity checks, bounded child traversal and all detection
            // remain exclusively in the program-status adapter.
            self.tracker.foreground(Some(group), self.cols, self.rows);
        }
    }

    pub(super) fn observe(&mut self, bytes: &[u8]) {
        // Unlike the provider's reply authority, this is a passive tap. The
        // local Ghostty VT remains the sole responder, including during SSH.
        drop(self.tracker.observe(bytes));
    }

    pub(super) fn input(&mut self, command: &[u8], written: std::ops::Range<usize>) {
        // Ghostty multiplexes user input and query/focus replies on Data.
        // Do not treat a reply (even a short write's tail) as approving a
        // blocked hook. The entire original command still goes to the PTY.
        if super::is_typing(command) {
            self.tracker.input(&command[written]);
        }
    }

    pub(super) fn publish(&mut self, events: &Sender<Output>) {
        let Some((revision, records)) = self.tracker.snapshot_since(self.revision) else {
            return;
        };
        self.revision = Some(revision);
        let next = presentation(records);
        // No initial empty event, and no churn when only a lower-priority
        // record changed. A clear/reset replaces a visible status with None.
        if next != self.current {
            self.current.clone_from(&next);
            let _ = events.send_blocking(Output::Program(next));
        }
    }
}
