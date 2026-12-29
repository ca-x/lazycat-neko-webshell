// SPDX-License-Identifier: GPL-3.0-or-later
//! Standalone command-line recognizer. Without LANG, list a verified model's
//! languages. With LANG, read signed 16-bit little-endian mono PCM on stdin.
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use anyhow::{Result, bail, ensure};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tinyasr::{Files, Models, Transcription};

const VAD: &[u8] = include_bytes!("silero_vad.onnx.gz");
const VAD_SIZE: usize = 2_204_103;
const MAX_MODEL: usize = 64 * 1024 * 1024;
const MAX_AUDIO: usize = 16_000 * 60 * 2;
const USAGE: &str = "Usage: neko-tinyasr MODEL.tzf SHA256 [LANG]\nOmit LANG to list languages, or provide 16 kHz mono s16le audio on stdin (max 60s).";

fn bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "input too large");
    Ok(bytes)
}

fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn load(path: &Path, sha256: &str) -> Result<Models> {
    let asr = bounded(File::open(path)?, MAX_MODEL)?;
    ensure!(digest(&asr) == sha256, "model integrity check failed");
    let vad = bounded(GzDecoder::new(VAD), VAD_SIZE)?;
    ensure!(vad.len() == VAD_SIZE, "unexpected VAD model size");
    let mut models = Models::load(Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(anyhow::Error::msg)?;
    models.set_threads(2);
    Ok(models)
}

fn transcribe(models: &Models, language: &str) -> Result<String> {
    // An unknown language would otherwise silently try every language.
    ensure!(models.langs().contains(&language), "unsupported language");
    let bytes = bounded(io::stdin().lock(), MAX_AUDIO)?;
    let (samples, rest) = bytes.as_chunks::<2>();
    ensure!(
        !samples.is_empty() && rest.is_empty(),
        "expected s16le audio"
    );
    let pcm: Vec<_> = samples
        .iter()
        .map(|&v| f32::from(i16::from_le_bytes(v)) / 32768.0)
        .collect();
    let mut text = String::new();
    for word in Transcription::new(models, &pcm, &[language], tinyasr::DEFAULT_BEAM).flatten() {
        if !word.join && !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    Ok(text.trim().replace(['\r', '\n'], " "))
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [arg] if arg == "--version" => println!(
            "neko-tinyasr {} (GPL-3.0-or-later)",
            env!("CARGO_PKG_VERSION")
        ),
        [arg] if arg == "--help" => println!("{USAGE}"),
        [path, hash, tail @ ..] if tail.len() <= 1 => {
            let models = load(Path::new(path), &hash.to_string_lossy())?;
            if let Some(language) = tail.first() {
                println!("{}", transcribe(&models, &language.to_string_lossy())?);
            } else {
                println!("{}", models.langs().join("\n"));
            }
        }
        _ => bail!(USAGE),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_vad_and_decompression_bounds() {
        assert_eq!(
            digest(VAD),
            "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"
        );
        assert!(bounded(GzDecoder::new(VAD), 128).is_err());
        assert!(bounded(GzDecoder::new(&VAD[..100]), VAD_SIZE).is_err());
        assert_eq!(
            bounded(GzDecoder::new(VAD), VAD_SIZE).unwrap().len(),
            VAD_SIZE
        );
    }
}
