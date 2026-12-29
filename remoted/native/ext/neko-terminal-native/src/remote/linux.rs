use super::{
    Intent, RemotePhase as Phase, RemoteStatus, RemoteTerminalApi, RemoteTerminalEvent, stream,
};
use crate::{
    SharedScreen, SharedScreenApi,
    handoff::{RoutingHint, current_tun},
};
use neko_direct::Client;
use neko_remoted_protocol::{
    crypto::{Identity, TerminalBinding},
    decode32, fingerprint,
};
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    net::SocketAddrV4,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    net::{TcpSocket, TcpStream},
    sync::Notify,
    time::timeout,
};
use uuid::Uuid;
use zeroize::Zeroizing;

// This app has a single desktop window. There is one replaceable offer and one
// confirmed pairing, not a history of launches. A new URI cannot retarget an
// open panel, replace its candidate, change trust, or start network activity.
static OFFER: Mutex<Option<Arc<RoutingHint>>> = Mutex::new(None);
static PIN: Mutex<Option<Arc<Pairing>>> = Mutex::new(None);

pub(crate) fn offer(hint: RoutingHint) {
    *OFFER.lock().unwrap() = Some(Arc::new(hint));
}

struct Pairing {
    peer: (u32, Uuid, Uuid, Uuid),
    viewer: Identity,
    host: [u8; 32],
}

// The host generates a fresh identity for each publication. A replacement
// publication on the same device must not inherit the confirmed state.
fn peer(hint: &RoutingHint) -> (u32, Uuid, Uuid, Uuid) {
    (hint.network, hint.local, hint.node, hint.lease)
}

fn binding(hint: &RoutingHint) -> TerminalBinding {
    TerminalBinding {
        device: *hint.node.as_bytes(),
        lease: *hint.lease.as_bytes(),
    }
}

async fn dial(hint: &RoutingHint) -> Result<TcpStream, &'static str> {
    let local = hint.local_ip;
    let remote = hint.remote;
    let tun = move || blocking(move || current_tun(local));
    let connect = async {
        let name = tun().await.ok()??;
        let socket = TcpSocket::new_v4().ok()?;
        // Never fall back to the default route, even on EPERM or a vanished TUN.
        socket.bind_device(Some(name.as_bytes())).ok()?;
        socket.bind(SocketAddrV4::new(local, 0).into()).ok()?;
        let stream = socket.connect(remote.into()).await.ok()?;
        (stream.local_addr().ok()?.ip() == local
            && stream.peer_addr().ok()? == remote.into()
            && tun().await.ok()?? == name)
            .then_some(stream)
    };
    timeout(Duration::from_secs(8), connect)
        .await
        .ok()
        .flatten()
        .ok_or("route")
}

async fn pair(hint: &RoutingHint, code: Zeroizing<String>) -> Result<Arc<Pairing>, &'static str> {
    if code.len() != 43 || decode32(&code).map(Zeroizing::new).is_err() {
        return Err("code");
    }
    let viewer = Identity::generate().map_err(|_| "pair")?;
    let host = Client::pair(dial(hint).await?, binding(hint), &viewer, &code)
        .await
        .map_err(|_| "pair")?;
    Ok(Arc::new(Pairing {
        peer: peer(hint),
        viewer,
        host,
    }))
}

async fn connect(hint: &RoutingHint, pin: &Pairing) -> Result<Client, &'static str> {
    // Old owners reject NT2C before the handshake. Re-dial once with NT1C,
    // still on the verified TUN, with the same pairing pin. No upload fallback.
    if let Ok(client) =
        Client::connect_files(dial(hint).await?, binding(hint), &pin.viewer, &pin.host).await
    {
        return Ok(client);
    }
    Client::connect(dial(hint).await?, binding(hint), &pin.viewer, &pin.host)
        .await
        .map_err(|_| "approval")
}

// A burst of hardware events can arrive in one engine turn. Bound both the
// count and (via Input) the size, and never defer input in the TSX layer.
const MAX_PENDING: usize = 64;

#[derive(Default)]
pub(super) struct Inbox {
    pub(super) phase: Cell<Phase>,
    pub(super) files: crate::files::Slot,
    pending: RefCell<VecDeque<Intent>>,
    stopping: Cell<bool>,
    changed: Notify,
    pub(super) stop: Notify,
}

impl Inbox {
    pub(super) fn api(self: &Rc<Self>) -> RemoteTerminalApi {
        let queue = self.clone();
        RemoteTerminalApi(
            Rc::new(move |intent| queue.submit(intent)),
            self.files.clone(),
        )
    }

    pub(super) fn transition(&self, next: Phase) {
        if self.phase.replace(next) != next {
            self.files.retire();
            self.pending.borrow_mut().clear();
            self.stopping.set(false);
        }
    }

    pub(super) fn submit(&self, intent: Intent) -> bool {
        if self.stopping.get() {
            return false;
        }
        let mut pending = self.pending.borrow_mut();
        match (self.phase.get(), &intent) {
            (
                Phase::Missing | Phase::Unpaired | Phase::Verify | Phase::Ready,
                Intent::Disconnect,
            ) => {
                pending.clear();
                return true;
            }
            (_, Intent::Disconnect) => {
                pending.clear();
                self.files.retire();
                self.stopping.set(true);
                self.stop.notify_one();
                return true;
            }
            // Release preempts the entire burst and fences later keys even
            // before the socket task has dispatched the release command.
            (Phase::Control, Intent::Control(false)) => {
                self.files.retire();
                pending.clear()
            }
            (Phase::Control, Intent::Input(_))
                if pending.len() < MAX_PENDING
                    && matches!(pending.front(), None | Some(Intent::Input(_))) => {}
            (Phase::Unpaired, Intent::Pair(_))
            | (Phase::Verify, Intent::Confirm)
            | (Phase::Verify | Phase::Ready, Intent::Forget)
            | (Phase::Ready, Intent::Connect)
            | (Phase::Available, Intent::Control(true))
                if pending.is_empty() => {}
            _ => return false,
        }
        pending.push_back(intent);
        self.changed.notify_one();
        true
    }

    pub(super) fn accepting_files(&self) -> bool {
        self.phase.get() == Phase::Control
            && !self.stopping.get()
            && !matches!(self.pending.borrow().front(), Some(Intent::Control(false)))
    }

    pub(super) fn has_pending(&self) -> bool {
        !self.pending.borrow().is_empty()
    }

    pub(super) async fn next(&self) -> Intent {
        loop {
            if let Some(intent) = self.pending.borrow_mut().pop_front() {
                return intent;
            }
            self.changed.notified().await;
        }
    }
}

pub(super) fn mount(
    cx: Scope<RemoteTerminalEvent>,
    screen: ComponentRef<SharedScreen>,
) -> crate::files::Slot {
    let route = OFFER.lock().unwrap().clone();
    let inbox = Rc::new(Inbox::default());
    let files = inbox.files.clone();
    cx.methods(inbox.api());
    // NSH polls this task in Tokio's context. Unmounting cancels even a
    // pending handshake/send and drops this panel's socket and observer.
    spawn(async move {
        let Some(hint) = route else {
            cx.emit(RemoteTerminalEvent::Status(RemoteStatus::default()));
            return;
        };
        let target = format!("网络 {} · 设备 {}", hint.network, hint.node);
        let publish = |phase, pair: Option<&Pairing>, notice: &str| {
            inbox.transition(phase);
            cx.emit(RemoteTerminalEvent::Status(RemoteStatus {
                phase,
                files_ready: inbox.files.offered(),
                target: target.clone(),
                notice: notice.into(),
                viewer: pair
                    .map(|p| fingerprint(p.viewer.public()))
                    .unwrap_or_default(),
                host: pair.map(|p| fingerprint(&p.host)).unwrap_or_default(),
            }));
        };
        let mut pin = PIN
            .lock()
            .unwrap()
            .as_ref()
            .filter(|p| p.peer == peer(&hint))
            .cloned();
        let mut candidate = None;
        let mut notice = String::new();
        loop {
            let phase = if pin.is_some() {
                Phase::Ready
            } else if candidate.is_some() {
                Phase::Verify
            } else {
                Phase::Unpaired
            };
            publish(phase, pin.as_deref().or(candidate.as_deref()), &notice);
            notice.clear();
            match inbox.next().await {
                Intent::Pair(code) => {
                    publish(Phase::Pairing, None, "");
                    tokio::select! {
                        biased;
                        _ = inbox.stop.notified() => {},
                        result = pair(&hint, Zeroizing::new(code)) => match result {
                            Ok(keys) => candidate = Some(keys),
                            Err(reason) => notice = reason.into(),
                        }
                    }
                }
                Intent::Confirm => {
                    pin = candidate.take();
                    *PIN.lock().unwrap() = pin.clone();
                }
                Intent::Forget => {
                    candidate = None;
                    if let Some(keys) = pin.take() {
                        let _ = PIN.lock().unwrap().take_if(|p| Arc::ptr_eq(p, &keys));
                    }
                }
                Intent::Connect => {
                    let Some(keys) = pin.as_deref() else { continue };
                    publish(Phase::Connecting, Some(keys), "");
                    let result = tokio::select! {
                        biased;
                        _ = inbox.stop.notified() => continue,
                        result = connect(&hint, keys) => result,
                    };
                    let mut client = match result {
                        Ok(client) => client,
                        Err(reason) => {
                            notice = reason.into();
                            continue;
                        }
                    };
                    let Some(api) = screen.api::<SharedScreenApi>() else {
                        break;
                    };
                    let token = api.subscribe(1).expect("nonzero direct stream");
                    notice = stream::run(
                        &mut client,
                        &inbox,
                        |phase| publish(phase, Some(keys), ""),
                        |record| api.receive(&token, record),
                    )
                    .await;
                    api.disconnect(&token);
                }
                _ => unreachable!("only offline intents can be queued here"),
            }
        }
    });
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hint(node: u8) -> RoutingHint {
        RoutingHint {
            network: 1,
            mesh: "home".into(),
            local: Uuid::from_bytes([1; 16]),
            local_ip: [127, 0, 0, 1].into(),
            node: Uuid::from_bytes([node; 16]),
            remote: SocketAddrV4::new([127, 0, 0, 2].into(), 1024),
            lease: Uuid::from_bytes([5; 16]),
        }
    }

    #[tokio::test]
    async fn offer_is_passive_and_does_not_retarget_a_mounted_panel() {
        offer(hint(2));
        let panel = OFFER.lock().unwrap().clone().unwrap();
        offer(hint(3));
        let next = OFFER.lock().unwrap().take().unwrap();
        assert_ne!(peer(&panel), peer(&next));
        let mut replacement = hint(2);
        replacement.lease = Uuid::from_bytes([6; 16]);
        assert_ne!(peer(&panel), peer(&replacement));
        assert_eq!(binding(&panel).device, [2; 16]);
        assert_eq!(binding(&panel).lease, [5; 16]);
        assert!(PIN.lock().unwrap().is_none());
        assert_eq!(
            pair(&panel, Zeroizing::new("invalid".into())).await.err(),
            Some("code")
        );
        assert_eq!(dial(&panel).await.err(), Some("route")); // loopback isn't a TUN
    }

    #[tokio::test]
    async fn pairing_confirmation_and_connection_cannot_be_queued_together() {
        let inbox = Rc::new(Inbox::default());
        let api = inbox.api();
        for phase in [
            Phase::Missing,
            Phase::Unpaired,
            Phase::Pairing,
            Phase::Verify,
        ] {
            inbox.transition(phase);
            assert!(!inbox.submit(Intent::Connect));
            assert!(!inbox.submit(Intent::Control(true)));
            assert!(!api.send_line(String::new()));
            assert!(!api.send_text("x".into()));
            assert!(!api.send_key("Enter".into()));
        }
        assert!(inbox.submit(Intent::Confirm));
        assert!(!inbox.submit(Intent::Connect));
        assert!(matches!(inbox.next().await, Intent::Confirm));
        inbox.transition(Phase::Ready);
        assert!(inbox.submit(Intent::Connect));
        assert!(!inbox.submit(Intent::Connect));
    }

    #[tokio::test]
    async fn bursts_are_bounded_and_disconnect_or_release_fences_the_whole_queue() {
        let inbox = Rc::new(Inbox::default());
        let api = inbox.api();
        inbox.transition(Phase::Control);
        for _ in 0..MAX_PENDING {
            assert!(api.send_key("ArrowUp".into()));
        }
        assert!(!api.send_text("overflow".into()));
        api.control(false);
        assert!(!api.send_key("Enter".into()));
        assert!(matches!(inbox.next().await, Intent::Control(false)));
        assert!(!inbox.has_pending());
        inbox.transition(Phase::Releasing);
        assert!(!api.send_line("too late".into()));

        inbox.transition(Phase::Control);
        assert!(api.send_text("discard".into()));
        assert!(api.send_key("Enter".into()));
        api.disconnect();
        assert!(!api.send_line("stopping".into()));
        assert!(!inbox.has_pending());
        inbox.transition(Phase::Ready);
        assert!(!api.send_key("Enter".into()));
        assert!(inbox.submit(Intent::Connect));
    }
}
