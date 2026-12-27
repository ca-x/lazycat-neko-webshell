//! One authorized attachment. Its socket, lease and pending input never outlive
//! the subscription. All reads, including the replay, use the same observer.
use super::{Intent, RemotePhase as Phase, linux::Inbox};
use crate::Update;
use neko_direct::{Client, Command, Message};
use neko_remoted_protocol::{encode, pack};
use std::time::Duration;
use tokio::time::{Instant, sleep_until, timeout_at};

const PING: Duration = Duration::from_secs(4);
const DEAD: Duration = Duration::from_secs(12);

#[derive(Default)]
struct Access {
    live: bool,
    operate: bool,
    lease: u64,
    requested: Option<bool>,
}

impl Access {
    fn phase(&self) -> Phase {
        if !self.live {
            Phase::Replay
        } else if !self.operate {
            Phase::View
        } else if let Some(take) = self.requested {
            if take {
                Phase::Requesting
            } else {
                Phase::Releasing
            }
        } else if self.lease == 0 {
            Phase::Available
        } else {
            Phase::Control
        }
    }

    fn update(&mut self, operate: bool, lease: u64) -> bool {
        // A host cannot silently switch the input destination. Even an
        // operate grant needs a fresh, explicit request on this connection.
        if lease != 0 && (!operate || (self.requested != Some(true) && self.lease != lease)) {
            return false;
        }
        self.operate = operate;
        self.lease = lease;
        self.requested = None;
        true
    }

    fn receive(
        &mut self,
        msg: Message,
        screen: &mut impl FnMut(&[u8]) -> Update,
    ) -> Result<usize, String> {
        match msg {
            Message::Pong {} => Ok(0),
            Message::Access { operate, lease } => {
                if !self.update(operate, lease) {
                    return Err("invalid".into());
                }
                Ok(0)
            }
            Message::Screen(frame) => {
                let record = pack(&frame).map_err(|_| "invalid")?;
                match screen(&record) {
                    Update::Replaying => (),
                    Update::Live => self.live = true,
                    Update::Exited(code) => return Err(format!("exit:{code}")),
                    Update::Revoked => return Err("revoked".into()),
                    Update::Invalid | Update::Stale => return Err("invalid".into()),
                }
                Ok(record.len())
            }
        }
    }

    fn command(&mut self, intent: Intent) -> Option<Command> {
        match (self.phase(), intent) {
            (Phase::Available, Intent::Control(true))
            | (Phase::Control, Intent::Control(false)) => {
                let take = self.lease == 0;
                self.lease = 0;
                self.requested = Some(take);
                Some(Command::Control { take })
            }
            (Phase::Control, Intent::Line(mut text)) => {
                text.push('\r');
                Some(Command::Input {
                    lease: self.lease,
                    data: encode(text.as_bytes()),
                })
            }
            _ => None,
        }
    }
}

pub(super) async fn run(
    client: &mut Client,
    inbox: &Inbox,
    publish: impl Fn(Phase),
    receive: impl FnMut(&[u8]) -> Update,
) -> String {
    let session = pump(client, inbox, publish, receive);
    tokio::select! {
        biased;
        _ = inbox.stop.notified() => "disconnected".into(),
        reason = session => reason,
    }
}

async fn pump(
    client: &mut Client,
    inbox: &Inbox,
    publish: impl Fn(Phase),
    mut receive: impl FnMut(&[u8]) -> Update,
) -> String {
    let mut access = Access::default();
    let mut last = Instant::now();
    let mut ping = last + PING;
    let (mut records, mut bytes) = (0, 0);
    loop {
        if inbox.phase.get() != access.phase() {
            publish(access.phase());
        }
        // Process readable revocations first, but don't let a busy pane (or
        // small messages without screen data) starve the UI or a release.
        let yield_turn = records >= 32 || bytes >= 128 * 1024;
        if yield_turn {
            (records, bytes) = (0, 0);
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let deadline = last + DEAD;
        // Only recv is cancel-safe; a cancelled send retires the connection.
        let command = tokio::select! {
            biased;
            _ = sleep_until(deadline) => return "timeout".into(),
            // The owner measures our silence independently. Continuous output
            // must not postpone the next ping on a read-only attachment.
            _ = sleep_until(ping) => Command::Ping {},
            msg = client.recv(), if !yield_turn || !inbox.has_pending() => {
                let Ok(msg) = msg else { return "lost".into() };
                last = Instant::now();
                records += 1;
                match access.receive(msg, &mut receive) {
                    Ok(n) => bytes += n,
                    Err(reason) => return reason,
                }
                continue;
            }
            intent = inbox.next() => {
                let Some(cmd) = access.command(intent) else { continue };
                if inbox.phase.get() != access.phase() { publish(access.phase()); }
                cmd
            }
        };
        if !matches!(timeout_at(deadline, client.send(command)).await, Ok(Ok(()))) {
            return "lost".into();
        }
        ping = Instant::now() + PING;
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
