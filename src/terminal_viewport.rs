//! A PTY has one winsize, independent of how many clients can type into it.
//! Share the layout only for the lifetime of the attached browser streams.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use anyhow::anyhow;
use tokio::sync::{Mutex as AsyncMutex, watch};
use uuid::Uuid;

use crate::validation::validate_size;

#[derive(Debug, Hash, PartialEq, Eq)]
pub enum TerminalKey {
    Agent { selector: String, session: String },
    Managed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub cols: u16,
    pub rows: u16,
    owner: Uuid,
}

#[derive(Debug)]
struct Screen {
    layout: watch::Sender<Layout>,
    // Even older agents resize unconditionally on attach. Serialize the attach
    // through REPLAY_START with live resizes, never with input or replay itself.
    resize: AsyncMutex<()>,
}

#[derive(Default)]
pub struct ViewportHub(Mutex<HashMap<TerminalKey, Weak<Screen>>>);

#[derive(Debug, Clone)]
pub struct Viewport {
    screen: Arc<Screen>,
    id: Uuid,
}

impl ViewportHub {
    pub fn join(&self, key: TerminalKey, cols: u16, rows: u16) -> anyhow::Result<Viewport> {
        validate_size(cols, rows)?;
        let mut screens = self
            .0
            .lock()
            .map_err(|_| anyhow!("viewport store lock poisoned"))?;
        screens.retain(|_, screen| screen.strong_count() > 0);
        let id = Uuid::new_v4();
        let slot = screens.entry(key).or_default();
        let screen = slot.upgrade().unwrap_or_else(|| {
            let screen = Arc::new(Screen {
                layout: watch::channel(Layout {
                    cols,
                    rows,
                    owner: id,
                })
                .0,
                resize: AsyncMutex::new(()),
            });
            *slot = Arc::downgrade(&screen);
            screen
        });
        // Do not promote a phone on a transient desktop disconnect. The grid
        // stays pinned until an explicit takeover or the last viewer leaves.
        Ok(Viewport { screen, id })
    }
}

impl Viewport {
    pub fn subscribe(&self) -> watch::Receiver<Layout> {
        self.screen.layout.subscribe()
    }

    pub fn owns(&self, layout: Layout) -> bool {
        layout.owner == self.id
    }

    pub async fn attach(&self) -> (tokio::sync::MutexGuard<'_, ()>, Layout) {
        let guard = self.screen.resize.lock().await;
        (guard, *self.screen.layout.borrow())
    }

    pub async fn resize(
        &self,
        cols: u16,
        rows: u16,
        take: bool,
        allowed: impl FnOnce() -> bool,
        apply: impl Future<Output = anyhow::Result<()>>,
    ) -> anyhow::Result<()> {
        let (_guard, current) = self.attach().await;
        if (!take && !self.owns(current)) || !allowed() {
            return Ok(());
        }
        let next = Layout {
            cols,
            rows,
            owner: self.id,
        };
        if current == next {
            return Ok(());
        }
        validate_size(cols, rows)?;
        if (cols, rows) != (current.cols, current.rows) {
            apply.await?;
        }
        self.screen.layout.send_replace(next);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> TerminalKey {
        TerminalKey::Agent {
            selector: "one@42".into(),
            session: "session".into(),
        }
    }

    #[tokio::test]
    async fn keyboard_and_reconnect_do_not_resize_or_implicitly_promote_a_viewer() {
        let hub = ViewportHub::default();
        let pc = hub.join(key(), 160, 45).unwrap();
        let phone = hub.join(key(), 46, 32).unwrap();
        let mut updates = pc.subscribe();
        assert!(pc.owns(*updates.borrow()));
        assert_eq!(phone.attach().await.1.cols, 160);
        phone
            .resize(46, 16, false, || true, async { panic!("implicit resize") })
            .await
            .unwrap();
        phone
            .resize(46, 16, true, || false, async { panic!("observer resize") })
            .await
            .unwrap();
        assert!(!updates.has_changed().unwrap());
        pc.resize(132, 40, false, || true, async { Ok(()) })
            .await
            .unwrap();
        updates.changed().await.unwrap();
        assert_eq!(updates.borrow().rows, 40);
        drop(pc);
        let reconnected = hub.join(key(), 44, 18).unwrap();
        assert_eq!(reconnected.attach().await.1.cols, 132);
        assert!(!phone.owns(*updates.borrow()));
        reconnected
            .resize(44, 18, true, || true, async { Ok(()) })
            .await
            .unwrap();
        assert!(reconnected.owns(*updates.borrow()));
        drop((phone, reconnected));
        let solo = hub.join(key(), 120, 34).unwrap();
        assert!(solo.owns(solo.attach().await.1));
    }

    #[tokio::test]
    async fn same_size_takeover_changes_only_the_selected_terminal_owner() {
        let hub = ViewportHub::default();
        let pc = hub.join(key(), 120, 40).unwrap();
        let other = hub
            .join(
                TerminalKey::Agent {
                    selector: "another@42".into(),
                    session: "session".into(),
                },
                80,
                24,
            )
            .unwrap();
        let ssh = hub
            .join(TerminalKey::Managed("session".into()), 90, 30)
            .unwrap();
        let phone = hub.join(key(), 120, 40).unwrap();
        let updates = pc.subscribe();
        phone
            .resize(120, 40, true, || true, async { panic!("redundant resize") })
            .await
            .unwrap();
        assert!(updates.has_changed().unwrap());
        assert!(phone.owns(*updates.borrow()));
        assert!(!pc.owns(*updates.borrow()));
        assert_eq!(other.attach().await.1.cols, 80);
        assert_eq!(ssh.attach().await.1.cols, 90);
    }

    #[tokio::test]
    async fn takeover_fences_queued_resizes_and_failed_resizes_are_not_published() {
        let hub = ViewportHub::default();
        let pc = hub.join(key(), 160, 45).unwrap();
        let phone = hub.join(key(), 46, 32).unwrap();
        let (guard, _) = phone.attach().await;
        let take = phone.resize(46, 32, true, || true, async { Ok(()) });
        let stale = pc.resize(100, 30, false, || true, async { panic!("retired owner") });
        let (take, stale, ()) = tokio::join!(biased; take, stale, async { drop(guard) });
        take.unwrap();
        stale.unwrap();
        assert!(
            pc.resize(160, 45, true, || true, async { Err(anyhow!("offline")) })
                .await
                .is_err()
        );
        let layout = pc.attach().await.1;
        assert_eq!((layout.cols, layout.rows), (46, 32));
        assert!(phone.owns(layout));
    }
}
