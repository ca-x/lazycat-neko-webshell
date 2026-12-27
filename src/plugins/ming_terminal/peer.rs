//! One owner-selected pane and at most one paired viewer per publication.
//! The invitation, approval and control lease have different lifetimes. None
//! can be restored by replaying a link, reconnecting or restarting a share.
use super::source::{Attached, Source};
use anyhow::{Context, Result, ensure};
use neko_direct::{Command, Incoming, Message, Server};
use neko_remoted_protocol::{
    crypto::{Identity, TerminalBinding},
    decode, encode, fingerprint, random32,
    screen::{Event, Frame},
};
use serde_json::{Value, json};
use std::{
    net::TcpStream,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime},
};
use tokio::{
    sync::Semaphore,
    time::{self, timeout},
};
use tokio_util::sync::CancellationToken;

const EXPIRY: Duration = Duration::from_secs(300);
const IDLE: Duration = Duration::from_secs(15);

#[derive(Clone, Copy)]
struct Deadline(Instant, SystemTime);
impl Deadline {
    fn new() -> Self {
        Self(Instant::now(), SystemTime::now())
    }
    fn valid(self) -> bool {
        self.0.elapsed() < EXPIRY && self.1.elapsed().is_ok_and(|d| d < EXPIRY)
    }
}

#[derive(Clone)]
struct Grant {
    viewer: [u8; 32],
    operate: bool,
    revoked: CancellationToken,
}

enum Gate {
    Closed,
    Invitation {
        code: [u8; 32],
        deadline: Deadline,
    },
    Pending {
        request: String,
        viewer: [u8; 32],
        deadline: Deadline,
    },
    Approved(Grant),
}

struct Share {
    host: Identity,
    gate: Mutex<Gate>,
    slot: Semaphore,
}

#[derive(Clone)]
pub(super) struct Access(Arc<Share>);

impl Access {
    pub(super) fn new() -> Result<Self> {
        Ok(Self(Arc::new(Share {
            host: Identity::generate()?,
            gate: Mutex::new(Gate::Closed),
            slot: Semaphore::new(1),
        })))
    }

    fn gate(&self) -> MutexGuard<'_, Gate> {
        let mut gate = self
            .0
            .gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Gate::Invitation { deadline, .. } | Gate::Pending { deadline, .. } = &*gate
            && !deadline.valid()
        {
            *gate = Gate::Closed;
        }
        gate
    }

    pub(super) fn snapshot(&self) -> Value {
        let mut status =
            json!({"hostFingerprint":fingerprint(self.0.host.public()), "connected":false});
        match &*self.gate() {
            Gate::Pending {
                request, viewer, ..
            } => {
                status["pending"] = json!({"request":request,"fingerprint":fingerprint(viewer)});
            }
            Gate::Approved(grant) => {
                status["paired"] =
                    json!({"fingerprint":fingerprint(&grant.viewer),"operate":grant.operate});
                status["connected"] = json!(self.0.slot.available_permits() == 0);
            }
            _ => {}
        }
        status
    }

    pub(super) fn invite(&self) -> Result<String> {
        let mut gate = self.gate();
        ensure!(
            matches!(*gate, Gate::Closed | Gate::Invitation { .. }),
            "先处理配对请求或撤销旧配对"
        );
        let code = random32()?;
        *gate = Gate::Invitation {
            code,
            deadline: Deadline::new(),
        };
        Ok(encode(&code))
    }

    fn consume(&self, code: &[u8; 32], viewer: [u8; 32]) -> Result<()> {
        let mut gate = self.gate();
        ensure!(matches!(&*gate, Gate::Invitation { code: current, .. } if current == code));
        *gate = Gate::Pending {
            request: uuid::Uuid::new_v4().to_string(),
            viewer,
            deadline: Deadline::new(),
        };
        Ok(())
    }

    pub(super) fn decide(&self, request: &str, approve: bool, operate: bool) -> Result<()> {
        let mut gate = self.gate();
        let Gate::Pending {
            request: current,
            viewer,
            ..
        } = &*gate
        else {
            anyhow::bail!("配对请求已失效")
        };
        ensure!(request == current, "配对请求已变化");
        *gate = if approve {
            Gate::Approved(Grant {
                viewer: *viewer,
                operate,
                revoked: CancellationToken::new(),
            })
        } else {
            Gate::Closed
        };
        Ok(())
    }

    pub(super) fn revoke(&self) {
        let mut gate = self.gate();
        if let Gate::Approved(grant) = &*gate {
            grant.revoked.cancel();
        }
        *gate = Gate::Closed;
    }

    pub(super) async fn serve(
        &self,
        socket: TcpStream,
        binding: TerminalBinding,
        source: Source,
    ) -> Result<()> {
        socket.set_nonblocking(true)?;
        let socket = tokio::net::TcpStream::from_std(socket)?;
        match Incoming::read(socket).await? {
            Incoming::Pair(socket) => {
                let Gate::Invitation { code, .. } = *self.gate() else {
                    anyhow::bail!("no invitation")
                };
                Server::pair(socket, binding, &self.0.host, &code, |viewer| {
                    self.consume(&code, viewer)
                })
                .await
            }
            Incoming::Connect(socket) => {
                let grant = match &*self.gate() {
                    Gate::Approved(grant) => grant.clone(),
                    _ => anyhow::bail!("not paired"),
                };
                // Revocation also interrupts a blocked write, handshake or attach.
                tokio::select! {
                    biased;
                    () = grant.revoked.cancelled() => Ok(()),
                    result = async {
                        let server = Server::accept(socket, binding, &self.0.host, &grant.viewer).await?;
                        let _slot = self.0.slot.try_acquire()?;
                        let pane = timeout(IDLE, source.attach()).await??;
                        session(server, pane, &source, &grant).await
                    } => result,
                }
            }
        }
    }
}

async fn access(server: &mut Server, operate: bool, lease: u64) -> Result<()> {
    server.send(Message::Access { operate, lease }).await
}

async fn session(
    mut server: Server,
    mut pane: Attached,
    source: &Source,
    grant: &Grant,
) -> Result<()> {
    let mut sequence = 0u64;
    let mut live = false;
    let mut lease = 0;
    let mut generation = 0u64;
    let mut last = time::Instant::now();
    let mut tick = time::interval(Duration::from_millis(250));
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    access(&mut server, grant.operate, 0).await?;
    loop {
        ensure!(last.elapsed() < IDLE && !grant.revoked.is_cancelled());
        tokio::select! {
            _ = tick.tick() => {
                if lease != 0 && !pane.controls() {
                    pane.control(false)?;
                    lease = 0;
                    access(&mut server, grant.operate, 0).await?;
                }
            }
            event = pane.next() => {
                let event = event?;
                let done = matches!(event, Event::Exit { .. } | Event::Revoked { });
                live |= matches!(event, Event::Live { });
                ensure!(!grant.revoked.is_cancelled());
                server.send(Message::Screen(Frame { stream: 1, sequence, event })).await?;
                sequence = sequence.checked_add(1).context("stream exhausted")?;
                if done { return Ok(()); }
            }
            request = server.recv() => {
                ensure!(last.elapsed() < IDLE);
                last = time::Instant::now();
                match request? {
                    Command::Ping {} => server.send(Message::Pong {}).await?,
                    Command::Control { take } => {
                        if take {
                            ensure!(grant.operate && live && lease == 0);
                            timeout(IDLE, source.validate()).await??;
                            ensure!(last.elapsed() < IDLE && !grant.revoked.is_cancelled() && pane.control(true)?);
                            generation = generation.checked_add(1).context("control exhausted")?;
                            lease = generation;
                        } else {
                            pane.control(false)?;
                            lease = 0;
                        }
                        access(&mut server, grant.operate, lease).await?;
                    }
                    Command::Input { lease: claimed, data } => {
                        ensure!(grant.operate && live && lease != 0 && claimed == lease && pane.controls());
                        let data = decode(&data, 4096)?;
                        ensure!(!data.is_empty());
                        timeout(IDLE, source.validate()).await??;
                        // Never write pending input after a local takeover, even
                        // if it arrived before the current authorization check.
                        ensure!(!grant.revoked.is_cancelled() && pane.controls() && last.elapsed() < IDLE);
                        pane.input(data).await?;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
