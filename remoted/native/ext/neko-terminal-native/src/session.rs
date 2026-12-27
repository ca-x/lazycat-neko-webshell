//! A single mounted view. Connection identity stays on the receiving side:
//! no record, not even a Begin, can select or replace a subscription.
use crate::observer::{Grid, Observer};
use neko_remoted_protocol::{
    decode,
    messages::ProgramRecord,
    screen::{Event, Frame, MAX_OUTPUT},
    unpack,
};
use std::sync::Arc;

/// Handed only to the authorized reader task for this attach. Comparing the
/// allocation (not a counter sent by a peer) also fences old close callbacks.
#[derive(Clone)]
pub struct Subscription(Arc<u64>);

#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    Replaying,
    Live,
    Exited(i32),
    Revoked,
    Stale,
    Invalid,
}

struct Reader {
    token: Subscription,
    next: u64,
    live: bool,
    programs: Vec<ProgramRecord>,
}

#[derive(Default)]
pub(super) struct Screen {
    reader: Option<Reader>,
    vt: Option<Observer>,
}

impl Screen {
    pub(super) fn vt(&mut self) -> Option<&mut Observer> {
        self.vt.as_mut()
    }

    /// The bundled local preview has no access to a subscribed screen.
    pub(super) fn preview(&mut self) -> Option<&mut Option<Observer>> {
        self.reader.is_none().then_some(&mut self.vt)
    }

    pub(super) fn subscribe(&mut self, stream: u64) -> Option<Subscription> {
        *self = Self::default();
        if stream == 0 {
            return None;
        }
        let token = Subscription(Arc::new(stream));
        self.reader = Some(Reader {
            token: token.clone(),
            next: 0,
            live: false,
            programs: Vec::new(),
        });
        Some(token)
    }

    fn current(&self, token: &Subscription) -> bool {
        self.reader
            .as_ref()
            .is_some_and(|reader| Arc::ptr_eq(&reader.token.0, &token.0))
    }

    pub(super) fn disconnect(&mut self, token: &Subscription) -> bool {
        if !self.current(token) {
            return false;
        }
        *self = Self::default();
        true
    }

    /// Takes one bounded plaintext record from the authenticated channel, not
    /// an arbitrary socket read. On a missing record even the VT parser state
    /// may be wrong: discard it rather than splicing subsequent bytes onto it.
    pub(super) fn receive(&mut self, token: &Subscription, record: &[u8], dark: bool) -> Update {
        if !self.current(token) {
            return Update::Stale;
        }
        let update = unpack::<Frame>(record)
            .ok()
            .and_then(|frame| self.apply(frame, dark))
            .unwrap_or(Update::Invalid);
        if !matches!(update, Update::Replaying | Update::Live) {
            *self = Self::default();
        }
        update
    }

    fn apply(&mut self, frame: Frame, dark: bool) -> Option<Update> {
        let reader = self.reader.as_mut()?;
        if frame.stream != *reader.token.0 || frame.sequence != reader.next {
            return None;
        }
        reader.next = reader.next.checked_add(1)?;
        match frame.event {
            Event::Revoked {} => return Some(Update::Revoked),
            Event::Begin { cols, rows } if frame.sequence == 0 => {
                self.vt = Some(Observer::new(Grid::new(cols, rows)?, dark));
            }
            Event::Output { data } => {
                let bytes = decode(&data, MAX_OUTPUT).ok()?;
                self.vt.as_mut()?.observe(&bytes);
            }
            Event::Live {} if self.vt.is_some() && !reader.live => reader.live = true,
            Event::Layout { cols, rows } if reader.live => {
                self.vt.as_mut()?.apply_layout(Grid::new(cols, rows)?)
            }
            Event::Programs { records } if reader.live && records.len() <= 64 => {
                reader.programs = records
            }
            Event::Exit { code } if reader.live => return Some(Update::Exited(code)),
            _ => return None,
        }
        Some(if reader.live {
            Update::Live
        } else {
            Update::Replaying
        })
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
