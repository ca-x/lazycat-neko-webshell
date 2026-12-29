use super::*;
use neko_remoted_protocol::{
    FILE_CHUNK, encode,
    screen::{Event, MAX_OUTPUT},
};
use tokio::net::TcpListener;

const ACTIVE: TerminalBinding = TerminalBinding {
    device: [1; 16],
    lease: [2; 16],
};

async fn sockets() -> Result<(TcpStream, TcpStream)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let client = TcpStream::connect(listener.local_addr()?).await?;
    Ok((client, listener.accept().await?.0))
}

async fn pairing(binding: TerminalBinding, code: [u8; 32], accept: bool) -> Result<bool> {
    let viewer = Identity::generate()?;
    let host = Identity::generate()?;
    let (client, server) = sockets().await?;
    let mut consumed = false;
    let code = encode(&code);
    let receive = async {
        let Incoming::Pair(socket) = Incoming::read(server).await? else {
            panic!()
        };
        Server::pair(socket, ACTIVE, &host, &[3; 32], |public| {
            assert_eq!(&public, viewer.public());
            ensure!(accept);
            consumed = true;
            Ok(())
        })
        .await
    };
    let (client, server) = tokio::join!(Client::pair(client, binding, &viewer, &code), receive);
    assert_eq!(client.is_ok(), server.is_ok());
    assert_eq!(consumed, client.is_ok());
    if let Ok(public) = client {
        assert_eq!(&public, host.public());
    }
    Ok(consumed)
}

#[tokio::test]
async fn receipt_requires_same_invitation_publication_and_owner_consumption() -> Result<()> {
    assert!(pairing(ACTIVE, [3; 32], true).await?);
    assert!(!pairing(ACTIVE, [3; 32], false).await?);
    assert!(!pairing(ACTIVE, [4; 32], true).await?);
    assert!(
        !pairing(
            TerminalBinding {
                lease: [5; 16],
                ..ACTIVE
            },
            [3; 32],
            true
        )
        .await?
    );
    Ok(())
}

async fn channel() -> Result<(Client, Server)> {
    let viewer = Identity::generate()?;
    let host = Identity::generate()?;
    let (client, server) = sockets().await?;
    tokio::try_join!(
        Client::connect(client, ACTIVE, &viewer, host.public()),
        async {
            let Incoming::Connect(socket) = Incoming::read(server).await? else {
                panic!()
            };
            Server::accept(socket, ACTIVE, &host, viewer.public()).await
        }
    )
}

#[tokio::test]
async fn nt2c_distinguishes_uploads_and_fits_a_whole_chunk() -> Result<()> {
    let viewer = Identity::generate()?;
    let host = Identity::generate()?;
    let (client, server) = sockets().await?;
    let (mut client, mut server) = tokio::try_join!(
        Client::connect_files(client, ACTIVE, &viewer, host.public()),
        async {
            let Incoming::ConnectFiles(socket) = Incoming::read(server).await? else {
                panic!("expected NT2C")
            };
            Server::accept(socket, ACTIVE, &host, viewer.public()).await
        }
    )?;
    server.send(Message::UploadReady { lease: 9 }).await?;
    assert!(matches!(
        client.recv().await?,
        Message::UploadReady { lease: 9 }
    ));
    let expected = encode(&[0xff; FILE_CHUNK]);
    let request = Command::UploadChunk {
        lease: 9,
        id: u64::MAX,
        offset: u64::MAX,
        data: expected.clone(),
    };
    let (_, received) = tokio::try_join!(client.send(request), server.recv())?;
    assert!(
        matches!(received, Command::UploadChunk { lease: 9, id: u64::MAX, offset: u64::MAX, data } if data == expected)
    );
    assert_eq!(
        pack(&Message::UploadProgress { id: 1, offset: 0 })?,
        br#"{"type":"upload_progress","id":1,"offset":0}"#
    );
    assert!(
        unpack::<Command>(br#"{"type":"upload_commit","id":1,"lease":9,"overwrite":true}"#)
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn authenticated_access_input_and_largest_frame() -> Result<()> {
    let (mut client, mut server) = channel().await?;
    server
        .send(Message::Access {
            operate: true,
            lease: 7,
        })
        .await?;
    assert!(matches!(
        client.recv().await?,
        Message::Access {
            operate: true,
            lease: 7
        }
    ));
    client
        .send(Command::Input {
            lease: 7,
            data: encode(b"abc"),
        })
        .await?;
    assert!(matches!(server.recv().await?,Command::Input{lease:7,data} if data==encode(b"abc")));
    let expected = encode(&[0xff; MAX_OUTPUT]);
    let message = Message::Screen(Frame {
        stream: 1,
        sequence: u64::MAX,
        event: Event::Output {
            data: expected.clone(),
        },
    });
    let (_, received) = tokio::try_join!(server.send(message), client.recv())?;
    assert!(
        matches!(received,Message::Screen(Frame{stream:1,sequence:u64::MAX,event:Event::Output{data}}) if data==expected)
    );
    Ok(())
}

#[tokio::test]
async fn cancelled_reads_keep_partial_header_and_record() -> Result<()> {
    let (mut client, mut server) = channel().await?;
    let cipher = client.0.channel.encrypt(&pack(&Command::Ping {})?)?;
    let mut bytes = u16::try_from(cipher.len())?.to_be_bytes().to_vec();
    bytes.extend(cipher);
    for (part, have) in [(&bytes[..1], 1), (&bytes[1..6], 6)] {
        client.0.socket.write_all(part).await?;
        assert!(
            timeout(Duration::from_millis(50), server.recv())
                .await
                .is_err()
        );
        assert_eq!(server.0.have, have);
    }
    client.0.socket.write_all(&bytes[6..]).await?;
    assert!(matches!(server.recv().await?, Command::Ping {}));
    client.0.socket.write_u16(0).await?;
    assert!(server.recv().await.is_err());
    Ok(())
}
