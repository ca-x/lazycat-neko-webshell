//! Invoke the packaged, independently usable CLI. Only verified language IDs
//! and server-owned paths go into argv. Audio is never written to disk.
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

const OUTPUT_LIMIT: u64 = 64 * 1024;

fn executable() -> Result<PathBuf> {
    #[cfg(test)]
    if let Some(path) = std::env::var_os("NEKO_TINYASR_TEST_BINARY") {
        return Ok(path.into());
    }
    Ok(std::env::current_exe()?
        .with_file_name(format!("neko-tinyasr{}", std::env::consts::EXE_SUFFIX)))
}

pub(super) async fn run(
    model: &Path,
    digest: &str,
    recording: Option<(&str, Vec<i16>)>,
) -> Result<String> {
    tokio::time::timeout(Duration::from_mins(2), async {
        let mut command = Command::new(executable()?);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
            .env_clear()
            .arg(model)
            .arg(digest)
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true);
        if let Some((language, _)) = &recording {
            command.arg(language).stdin(Stdio::piped());
        } else {
            command.stdin(Stdio::null());
        }
        let mut child = command.spawn().context(
            "TinyASR recognizer unavailable; install neko-tinyasr next to the application",
        )?;
        if let Some((_, samples)) = recording {
            let pcm = samples
                .into_iter()
                .flat_map(i16::to_le_bytes)
                .collect::<Vec<_>>();
            let mut input = child.stdin.take().context("missing recognizer input")?;
            input.write_all(&pcm).await?;
        }
        let mut output = Vec::new();
        child
            .stdout
            .take()
            .context("missing recognizer output")?
            .take(OUTPUT_LIMIT + 1)
            .read_to_end(&mut output)
            .await?;
        ensure!(
            output.len() as u64 <= OUTPUT_LIMIT,
            "recognizer output too large"
        );
        ensure!(
            child.wait().await?.success(),
            "TinyASR recognition or model verification failed; check the installed package"
        );
        Ok(String::from_utf8(output)?.trim().to_owned())
    })
    .await
    .context("TinyASR recognition timed out")?
}
