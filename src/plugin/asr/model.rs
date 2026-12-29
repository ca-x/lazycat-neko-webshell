//! Shared transport for fixed, provider-owned model sources. Verify before parsing.
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use futures::StreamExt;
use reqwest::{Client, StatusCode, header};
use sha2::{Digest, Sha256};

pub(crate) async fn download(url: &str, size: usize) -> Result<Vec<u8>> {
    let mut builder = Client::builder()
        .no_proxy()
        .http2_adaptive_window(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30));
    // Explicit opt-in for fixed HTTPS model sources only. Never proxy user audio,
    // use ambient proxy settings or accept a proxy from the plugin caller.
    if let Ok(proxy) = std::env::var("NEKO_WEBSHELL_ASR_MODEL_PROXY")
        && !proxy.trim().is_empty()
    {
        builder = builder.proxy(
            reqwest::Proxy::https(proxy.trim())
                .map_err(|_| anyhow::anyhow!("invalid ASR model proxy"))?,
        );
    }
    let client = builder.build()?;
    // A single, explicit install may resume an interrupted transfer. Never persist
    // unverified bytes or extend the overall deadline on a slow connection.
    tokio::time::timeout(Duration::from_mins(4), async {
        let mut bytes = Vec::with_capacity(size);
        for attempt in 0..4 {
            match receive(&client, url, size, &mut bytes).await {
                Ok(()) => return Ok(bytes),
                Err(error)
                    if attempt < 3
                        && error.downcast_ref::<reqwest::Error>().is_some_and(|e| {
                            e.is_request()
                                || e.is_connect()
                                || e.is_timeout()
                                || e.is_body()
                                || e.is_decode()
                                || e.status().is_some_and(|s| s.is_server_error())
                        }) =>
                {
                    tokio::time::sleep(Duration::from_millis(500 << attempt)).await;
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!()
    })
    .await?
}

async fn receive(client: &Client, url: &str, size: usize, bytes: &mut Vec<u8>) -> Result<()> {
    let start = bytes.len();
    let mut request = client.get(url);
    if start > 0 && start < size {
        request = request.header(header::RANGE, format!("bytes={start}-"));
    }
    let response = request.send().await?.error_for_status()?;
    match response.status() {
        StatusCode::OK => bytes.clear(), // Server ignored Range; restart from zero.
        StatusCode::PARTIAL_CONTENT if start > 0 && start < size => {
            let range = format!("bytes {start}-{}/{size}", size - 1);
            ensure!(
                response
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .is_some_and(|h| h == &range),
                "unexpected model byte range"
            );
        }
        _ => bail!("unexpected model response: {}", response.status()),
    }
    if response
        .content_length()
        .is_some_and(|length| length != (size - bytes.len()) as u64)
    {
        bail!("unexpected model package length");
    }
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if chunk.len() > size.saturating_sub(bytes.len()) {
            bail!("model package exceeds its pinned size");
        }
        bytes.extend_from_slice(&chunk);
    }
    ensure!(bytes.len() == size, "incomplete model package");
    Ok(())
}

pub(crate) fn verify(bytes: &[u8], size: usize, expected: &str) -> Result<()> {
    let digest = Sha256::digest(bytes);
    let matches_hash = expected.len() == digest.len() * 2
        && digest
            .iter()
            .zip(expected.as_bytes().as_chunks::<2>().0)
            .all(|(byte, pair)| {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                *pair == [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 15)]]
            });
    if bytes.len() != size || !matches_hash {
        bail!("model integrity check failed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    async fn interrupted_download(second: &'static str) -> Result<Vec<u8>> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/pack", listener.local_addr()?);
        let server = tokio::spawn(async move {
            for (i, response) in ["200 OK\r\nContent-Length: 6\r\n\r\nabc", second]
                .iter()
                .enumerate()
            {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut line = String::new();
                let mut range = false;
                loop {
                    line.clear();
                    assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    range |= line.trim().eq_ignore_ascii_case("Range: bytes=3-");
                }
                assert_eq!(range, i == 1);
                socket
                    .write_all(format!("HTTP/1.1 {response}").as_bytes())
                    .await
                    .unwrap();
                socket.shutdown().await.unwrap();
            }
        });
        let result = download(&url, 6).await;
        server.await.unwrap();
        result
    }

    #[tokio::test]
    async fn resumes_only_matching_ranges_and_restarts_on_full_response() {
        for response in [
            "206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\n\r\ndef",
            "200 OK\r\nContent-Length: 6\r\n\r\nabcdef",
        ] {
            assert_eq!(interrupted_download(response).await.unwrap(), b"abcdef");
        }
        assert!(
            interrupted_download(
                "206 Partial Content\r\nContent-Range: bytes 1-3/6\r\nContent-Length: 3\r\n\r\nbcd"
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("range")
        );
    }
}
