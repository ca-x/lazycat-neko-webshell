//! A single small timer record and its current reminder, scoped to one
//! desktop runtime. No filesystem, notification service or user-selected keys.
use std::io;
use std::sync::Mutex;

use neko_plugin::{
    NewNotification, PluginNotifications, PluginStorage, WebshellNotification, now_ms,
};

#[derive(Default)]
pub(super) struct TimerRecord(Mutex<Option<Vec<u8>>>);

impl TimerRecord {
    pub(super) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

impl PluginStorage for TimerRecord {
    fn load(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        if key != "pomodoro" {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(self.0.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    fn store(&self, key: &str, value: &[u8]) -> io::Result<()> {
        if key != "pomodoro" {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if value.len() > 1024 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(value.to_vec());
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Reminder(Mutex<Option<WebshellNotification>>);

impl Reminder {
    pub(super) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    fn finish(&self, id: &str, state: &str) -> Option<WebshellNotification> {
        let mut current = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut item = current.take_if(|item| item.id == id)?;
        item.state = state.into();
        item.updated_at_ms = now_ms();
        Some(item)
    }
}

impl PluginNotifications for Reminder {
    fn add(&self, input: NewNotification) -> io::Result<WebshellNotification> {
        // Only the statically linked engine creates these; no arbitrary
        // notification payload or callback is exposed to the UI.
        if input.source_kind != "pomodoro" {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let now = now_ms();
        let item = WebshellNotification {
            id: format!("pomodoro-{now}"),
            source_kind: input.source_kind,
            source_id: input.source_id,
            kind: input.kind,
            severity: input.severity,
            presentation_hint: input.presentation_hint,
            title: input.title,
            body: input.body,
            url: None,
            actions: input.actions,
            state: "unread".into(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(item.clone());
        Ok(item)
    }

    fn notification(&self, id: &str) -> io::Result<Option<WebshellNotification>> {
        let current = self.0.lock().unwrap_or_else(|e| e.into_inner());
        Ok(current.as_ref().filter(|item| item.id == id).cloned())
    }

    fn dismiss(&self, id: &str) -> io::Result<Option<WebshellNotification>> {
        Ok(self.finish(id, "dismissed"))
    }

    fn mark_actioned(&self, id: &str) -> io::Result<Option<WebshellNotification>> {
        Ok(self.finish(id, "actioned"))
    }
}
