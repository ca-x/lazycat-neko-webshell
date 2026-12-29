use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use tokio::task::JoinHandle;

use super::{Settings, audio::Controls};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Phase {
    Idle,
    Starting(u16),
    Playing(Option<Instant>),
    Elapsed,
    Failed(&'static str),
}

fn deadline(minutes: u16) -> Option<Instant> {
    (minutes > 0).then(|| Instant::now() + Duration::from_secs(u64::from(minutes) * 60))
}

// One worker owns the stream, including its destruction. Only the worker and
// the control path share the phase lock; the audio callback never takes it.
pub(super) struct Playback {
    phase: Arc<Mutex<Phase>>,
    controls: Arc<Controls>,
    stop: mpsc::Sender<()>,
    task: JoinHandle<()>,
}

impl Playback {
    pub(super) fn start<S>(
        settings: Settings,
        open: impl FnOnce(Arc<Controls>) -> Result<S, &'static str> + Send + 'static,
    ) -> Self {
        let phase = Arc::new(Mutex::new(Phase::Starting(settings.minutes)));
        let controls = Arc::new(Controls::new(settings));
        let (stop, receiver) = mpsc::channel();
        let state = phase.clone();
        let output = controls.clone();
        let task = tokio::task::spawn_blocking(move || {
            if receiver.try_recv() != Err(mpsc::TryRecvError::Empty) {
                return;
            }
            let result = match open(output.clone()) {
                Ok(_stream) => run(&state, &output, receiver),
                Err(code) => Phase::Failed(code),
            };
            *state.lock().unwrap() = result;
        });
        Self {
            phase,
            controls,
            stop,
            task,
        }
    }

    pub(super) fn phase(&self) -> Phase {
        let done = self.task.is_finished();
        match *self.phase.lock().unwrap() {
            Phase::Starting(_) | Phase::Playing(_) if done => Phase::Failed("output"),
            phase => phase,
        }
    }

    pub(super) fn update(&self, settings: Settings, retime: bool) {
        self.controls.update(settings);
        if retime {
            let mut phase = self.phase.lock().unwrap();
            match &mut *phase {
                Phase::Starting(minutes) => *minutes = settings.minutes,
                Phase::Playing(end) => *end = deadline(settings.minutes),
                _ => (),
            }
        }
    }

    pub(super) async fn stop(self) {
        self.controls.cancel();
        // A dropped Rutis scope also disconnects this sender.
        drop(self.stop);
        let _ = self.task.await;
    }
}

fn run(state: &Mutex<Phase>, output: &Controls, stop: mpsc::Receiver<()>) -> Phase {
    {
        let mut phase = state.lock().unwrap();
        if let Phase::Starting(minutes) = *phase {
            *phase = Phase::Playing(deadline(minutes));
        }
    }
    // Check device failures even when the tools panel is closed. The deadline
    // is monotonic, starts after play succeeds and is independent of JS polls.
    let interval = Duration::from_millis(100);
    loop {
        if output.failed() {
            return Phase::Failed("output");
        }
        let wait = match *state.lock().unwrap() {
            Phase::Playing(Some(end)) => {
                interval.min(end.saturating_duration_since(Instant::now()))
            }
            _ => interval,
        };
        if wait.is_zero() {
            return Phase::Elapsed;
        }
        if stop.recv_timeout(wait) != Err(mpsc::RecvTimeoutError::Timeout) {
            return Phase::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Kind;
    use super::*;

    #[tokio::test]
    async fn open_errors_are_terminal_and_do_not_report_playing() {
        for code in ["output", "format"] {
            let mut playback = Playback::start(Settings::default(), move |_| Err::<(), _>(code));
            (&mut playback.task).await.unwrap();
            assert_eq!(playback.phase(), Phase::Failed(code));
            playback.update(Settings::default(), true);
            assert_eq!(playback.phase(), Phase::Failed(code));
        }
    }

    #[tokio::test]
    async fn timer_runs_without_polling_and_mix_changes_do_not_restart_it() {
        let (probe, mut dropped) = tokio::sync::oneshot::channel::<()>();
        let playback = Playback::start(Settings::default(), move |_| Ok(probe));
        tokio::time::timeout(Duration::from_secs(2), async {
            while matches!(playback.phase(), Phase::Starting(_)) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let original = playback.phase();
        assert!(matches!(original, Phase::Playing(Some(_))));
        playback.update(
            Settings {
                kind: Kind::Brown,
                volume: 40,
                minutes: 25,
            },
            false,
        );
        assert_eq!(playback.phase(), original);
        playback.update(
            Settings {
                minutes: 0,
                ..Settings::default()
            },
            true,
        );
        assert_eq!(playback.phase(), Phase::Playing(None));
        // Expire the worker's real monotonic deadline without sleeping for minutes.
        *playback.phase.lock().unwrap() = Phase::Playing(Some(Instant::now()));
        assert!(
            tokio::time::timeout(Duration::from_secs(2), &mut dropped)
                .await
                .unwrap()
                .is_err()
        );
        playback.task.await.unwrap();
        assert_eq!(*playback.phase.lock().unwrap(), Phase::Elapsed);
    }
}
