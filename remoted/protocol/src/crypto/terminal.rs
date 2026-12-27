//! Paired terminal connections over an already established non-Relay carrier.
use super::{Channel, Error, Handshake, Identity, Mode};

/// UUID bytes of the publishing device and its current short-lived advertisement.
/// Both are public routing data, not grants. The host must derive this from its
/// own live publication and check the target and authorization independently.
#[derive(Clone, Copy)]
pub struct TerminalBinding {
    pub device: [u8; 16],
    pub lease: [u8; 16],
}

/// One pending IK exchange. No application data is accepted in the handshake.
pub struct TerminalInitiator(Handshake, [u8; 32]);

impl TerminalBinding {
    fn prologue(self, mode: Mode) -> Result<Vec<u8>, Error> {
        if self.device == [0; 16] || self.lease == [0; 16] {
            return Err(Error::Handshake);
        }
        Ok(serde_json::to_vec(&(
            "neko-terminal/v1",
            crate::VERSION,
            mode,
            self.device,
            self.lease,
        ))?)
    }

    /// A separate, invitation-authenticated exchange. The channel can only
    /// acknowledge the key exchange; permission still requires owner approval
    /// and a new paired IK connection bound to the current publication.
    pub fn pairing(
        self,
        id: &Identity,
        initiator: bool,
        invitation: &[u8; 32],
    ) -> Result<Handshake, Error> {
        let mode = Mode::Pair;
        Handshake::with_prologue(
            id,
            &self.prologue(mode)?,
            mode,
            initiator,
            Some(invitation),
            None,
        )
    }

    fn handshake(self, id: &Identity, host: Option<&[u8; 32]>) -> Result<Handshake, Error> {
        let mode = Mode::Connect;
        Handshake::with_prologue(id, &self.prologue(mode)?, mode, host.is_some(), None, host)
    }

    /// Pin the host key from pairing, never a key advertised by discovery.
    pub fn initiate(
        self,
        viewer: &Identity,
        paired_host: &[u8; 32],
    ) -> Result<(TerminalInitiator, Vec<u8>), Error> {
        let mut handshake = self.handshake(viewer, Some(paired_host))?;
        let hello = handshake.write()?;
        Ok((TerminalInitiator(handshake, *paired_host), hello))
    }

    /// Release neither the IK reply nor a channel to an unapproved viewer.
    pub fn accept(
        self,
        host: &Identity,
        approved_viewer: &[u8; 32],
        hello: &[u8],
    ) -> Result<(Channel, Vec<u8>), Error> {
        let mut handshake = self.handshake(host, None)?;
        handshake.read(hello)?;
        if handshake.0.get_remote_static() != Some(approved_viewer.as_slice()) {
            return Err(Error::Handshake);
        }
        let response = handshake.write()?;
        let (channel, _) = handshake.into_channel()?;
        Ok((channel, response))
    }
}

impl TerminalInitiator {
    pub fn finish(mut self, response: &[u8]) -> Result<Channel, Error> {
        self.0.read(response)?;
        let (channel, remote) = self.0.into_channel()?;
        if remote != self.1 {
            return Err(Error::Handshake);
        }
        Ok(channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVE: TerminalBinding = TerminalBinding {
        device: [1; 16],
        lease: [2; 16],
    };

    #[test]
    fn only_paired_keys_can_exchange_terminal_records() -> Result<(), Error> {
        let viewer = Identity::generate()?;
        let host = Identity::generate()?;
        let other = Identity::generate()?;
        let (_, unknown) = ACTIVE.initiate(&other, host.public())?;
        assert!(matches!(
            ACTIVE.accept(&host, viewer.public(), &unknown),
            Err(Error::Handshake)
        ));
        let (_, misdirected) = ACTIVE.initiate(&viewer, other.public())?;
        assert!(ACTIVE.accept(&host, viewer.public(), &misdirected).is_err());

        let (pending, hello) = ACTIVE.initiate(&viewer, host.public())?;
        let (mut server, response) = ACTIVE.accept(&host, viewer.public(), &hello)?;
        let mut client = pending.finish(&response)?;
        let request = client.encrypt(b"probe")?;
        assert_eq!(server.decrypt(&request)?, b"probe");
        assert_eq!(client.decrypt(&server.encrypt(b"ack")?)?, b"ack");
        assert!(server.decrypt(&request).is_err());
        assert!(server.encrypt(b"ack").is_err());
        Ok(())
    }

    #[test]
    fn rejects_other_devices_old_leases_and_stale_responses() -> Result<(), Error> {
        let viewer = Identity::generate()?;
        let host = Identity::generate()?;
        for stale in [
            TerminalBinding {
                device: [3; 16],
                ..ACTIVE
            },
            TerminalBinding {
                lease: [4; 16],
                ..ACTIVE
            },
        ] {
            let (_, hello) = stale.initiate(&viewer, host.public())?;
            assert!(ACTIVE.accept(&host, viewer.public(), &hello).is_err());
        }
        let (_, hello) = ACTIVE.initiate(&viewer, host.public())?;
        let (_, response) = ACTIVE.accept(&host, viewer.public(), &hello)?;
        let (new, _) = ACTIVE.initiate(&viewer, host.public())?;
        assert!(new.finish(&response).is_err());
        Ok(())
    }
}
