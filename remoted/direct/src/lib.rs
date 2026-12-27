//! One explicitly shared terminal on an already connected TUN socket.
//! There is no target selector, command runner, resize or file operation on
//! this wire. Pairing and attaching are always separate TCP connections.
use anyhow::{Result, ensure};
use neko_remoted_protocol::{
    MAX_CIPHERTEXT,
    crypto::{Channel, Identity, TerminalBinding},
    decode32, pack,
    screen::Frame,
    unpack,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use zeroize::Zeroizing;

const HANDSHAKE: Duration = Duration::from_secs(8);
const WRITE: Duration = Duration::from_secs(4);
const PAIRED: &[u8] = b"pending-owner-approval";
const PAIR: &[u8] = b"NT1P";
const CONNECT: &[u8] = b"NT1C";

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Control { take: bool },
    Input { lease: u64, data: String },
    Ping {},
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Message {
    /// A zero lease always means observation only, even with an operate grant.
    Access {
        operate: bool,
        lease: u64,
    },
    Screen(Frame),
    Pong {},
}

async fn write(socket: &mut TcpStream, bytes: &[u8]) -> Result<()> {
    ensure!(!bytes.is_empty() && bytes.len() <= MAX_CIPHERTEXT);
    socket.write_u16(bytes.len().try_into()?).await?;
    socket.write_all(bytes).await?;
    Ok(())
}

// Used only under the overall handshake deadline. No cancelled handshake is reused.
async fn handshake_record(socket: &mut TcpStream) -> Result<Vec<u8>> {
    let size = usize::from(socket.read_u16().await?);
    ensure!((1..=256).contains(&size));
    let mut record = vec![0; size];
    socket.read_exact(&mut record).await?;
    Ok(record)
}

struct Wire {
    socket: TcpStream,
    channel: Channel,
    // Partial input belongs to the connection, never to a select! future.
    buffer: Vec<u8>,
    have: usize,
}

impl Wire {
    fn new(socket: TcpStream, channel: Channel) -> Self {
        Self {
            socket,
            channel,
            buffer: vec![0; 2],
            have: 0,
        }
    }

    async fn send(&mut self, value: &impl Serialize) -> Result<()> {
        let bytes = self.channel.encrypt(&pack(value)?)?;
        timeout(WRITE, write(&mut self.socket, &bytes)).await?
    }

    async fn recv<T: DeserializeOwned>(&mut self) -> Result<T> {
        loop {
            let n = self.socket.read(&mut self.buffer[self.have..]).await?;
            ensure!(n > 0, "terminal disconnected");
            self.have += n;
            if self.have != self.buffer.len() {
                continue;
            }
            if self.have == 2 {
                let size = usize::from(u16::from_be_bytes([self.buffer[0], self.buffer[1]]));
                ensure!((16..=MAX_CIPHERTEXT).contains(&size));
                self.buffer.resize(2 + size, 0);
                continue;
            }
            let bytes = self.channel.decrypt(&self.buffer[2..])?;
            self.buffer.truncate(2);
            self.have = 0;
            return Ok(unpack(&bytes)?);
        }
    }
}

pub struct Client(Wire);

impl Client {
    /// Both fingerprints must be checked out of band. An authenticated receipt
    /// only means that the owner can now consider this request.
    pub async fn pair(
        mut socket: TcpStream,
        binding: TerminalBinding,
        viewer: &Identity,
        code: &str,
    ) -> Result<[u8; 32]> {
        timeout(HANDSHAKE, async {
            socket.set_nodelay(true)?;
            let mut hs = binding.pairing(viewer, true, &Zeroizing::new(decode32(code)?))?;
            socket.write_all(PAIR).await?;
            write(&mut socket, &hs.write()?).await?;
            hs.read(&handshake_record(&mut socket).await?)?;
            write(&mut socket, &hs.write()?).await?;
            let (mut channel, host) = hs.into_channel()?;
            ensure!(channel.decrypt(&handshake_record(&mut socket).await?)? == PAIRED);
            Ok(host)
        })
        .await?
    }

    pub async fn connect(
        mut socket: TcpStream,
        binding: TerminalBinding,
        viewer: &Identity,
        host: &[u8; 32],
    ) -> Result<Self> {
        timeout(HANDSHAKE, async {
            socket.set_nodelay(true)?;
            let (pending, hello) = binding.initiate(viewer, host)?;
            socket.write_all(CONNECT).await?;
            write(&mut socket, &hello).await?;
            let channel = pending.finish(&handshake_record(&mut socket).await?)?;
            Ok(Self(Wire::new(socket, channel)))
        })
        .await?
    }

    pub async fn send(&mut self, cmd: Command) -> Result<()> {
        self.0.send(&cmd).await
    }
    pub async fn recv(&mut self) -> Result<Message> {
        self.0.recv().await
    }
}

pub enum Incoming {
    Pair(TcpStream),
    Connect(TcpStream),
}

impl Incoming {
    pub async fn read(mut socket: TcpStream) -> Result<Self> {
        socket.set_nodelay(true)?;
        let mut prefix = [0; 4];
        timeout(HANDSHAKE, socket.read_exact(&mut prefix)).await??;
        match prefix.as_slice() {
            PAIR => Ok(Self::Pair(socket)),
            CONNECT => Ok(Self::Connect(socket)),
            _ => anyhow::bail!("unknown terminal protocol"),
        }
    }
}

pub struct Server(Wire);

impl Server {
    /// `consume` atomically exchanges the same still-valid invitation for
    /// a pending public key. Never keep a pairing channel for PTY access.
    pub async fn pair(
        mut socket: TcpStream,
        binding: TerminalBinding,
        host: &Identity,
        code: &[u8; 32],
        consume: impl FnOnce([u8; 32]) -> Result<()>,
    ) -> Result<()> {
        timeout(HANDSHAKE, async {
            let mut hs = binding.pairing(host, false, code)?;
            hs.read(&handshake_record(&mut socket).await?)?;
            write(&mut socket, &hs.write()?).await?;
            hs.read(&handshake_record(&mut socket).await?)?;
            let (mut channel, viewer) = hs.into_channel()?;
            consume(viewer)?;
            write(&mut socket, &channel.encrypt(PAIRED)?).await
        })
        .await?
    }

    pub async fn accept(
        mut socket: TcpStream,
        binding: TerminalBinding,
        host: &Identity,
        approved: &[u8; 32],
    ) -> Result<Self> {
        timeout(HANDSHAKE, async {
            let hello = handshake_record(&mut socket).await?;
            let (channel, reply) = binding.accept(host, approved, &hello)?;
            write(&mut socket, &reply).await?;
            Ok(Self(Wire::new(socket, channel)))
        })
        .await?
    }

    pub async fn send(&mut self, msg: Message) -> Result<()> {
        self.0.send(&msg).await
    }
    pub async fn recv(&mut self) -> Result<Command> {
        self.0.recv().await
    }
}

#[cfg(test)]
mod tests;
