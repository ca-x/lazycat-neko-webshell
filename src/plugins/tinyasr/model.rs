//! Only pinned, verified `TinyASR` weights reach the native model parser.
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, ensure};
use flate2::read::GzDecoder;
use neko_plugin::PluginError;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::{failed, recognizer};
use crate::plugin::asr::model::{download, verify};

pub(super) const SOURCE: &str = "https://raw.githubusercontent.com/dkaraush/tinyasr/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0/models/";
const ACTIVE: &str = "active.json";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Pack {
    pub id: String,
    pub languages: Vec<String>,
    pub compressed_bytes: usize,
    pub bytes: usize,
    #[serde(skip_serializing)]
    compressed_sha256: String,
    #[serde(skip_serializing)]
    sha256: String,
}

pub(super) static PACKS: LazyLock<Vec<Pack>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("models.json")).expect("built-in TinyASR model manifest")
});

pub(super) fn pack(id: &str) -> Result<&'static Pack, PluginError> {
    PACKS
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| PluginError::invalid_argument("unknown TinyASR language pack"))
}

impl Pack {
    fn path(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.tzf", self.id))
    }

    pub async fn fetch(&self) -> Result<Vec<u8>> {
        download(
            &format!("{SOURCE}{}.tzf.gz", self.id),
            self.compressed_bytes,
        )
        .await
    }
}

fn inflate(gzip: &[u8], size: usize) -> Result<Vec<u8>> {
    let mut raw = Vec::with_capacity(size);
    GzDecoder::new(gzip)
        .take(size as u64 + 1)
        .read_to_end(&mut raw)?;
    ensure!(raw.len() == size, "unexpected uncompressed model size");
    Ok(raw)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Selection {
    pub model_id: String,
    pub language: String,
}

pub(super) fn current(dir: &Path) -> Option<Selection> {
    let active: Selection =
        serde_json::from_reader(File::open(dir.join(ACTIVE)).ok()?.take(1024)).ok()?;
    let model = pack(&active.model_id).ok()?;
    let meta = fs::symlink_metadata(model.path(dir)).ok()?;
    (model.languages.contains(&active.language)
        && meta.is_file()
        && meta.len() == model.bytes as u64)
        .then_some(active)
}

pub(super) fn required(dir: &Path) -> Result<Selection, PluginError> {
    current(dir).ok_or_else(|| {
        PluginError::failed_precondition(
            "download or upload a TinyASR model in plugin settings first",
        )
    })
}

impl Selection {
    fn persist(&self, dir: &Path) -> Result<()> {
        stage(dir, &serde_json::to_vec(self)?)?.persist(dir.join(ACTIVE))?;
        Ok(())
    }

    pub fn select(mut self, dir: &Path, id: &str, language: &str) -> Result<(), PluginError> {
        if self.model_id != id || !pack(id)?.languages.iter().any(|lang| lang == language) {
            return Err(PluginError::invalid_argument(
                "unsupported language for the installed TinyASR model",
            ));
        }
        language.clone_into(&mut self.language);
        self.persist(dir).map_err(failed)
    }

    pub async fn transcribe(&self, dir: &Path, samples: Vec<i16>) -> Result<String, PluginError> {
        let model = pack(&self.model_id)?;
        recognizer::run(
            &model.path(dir),
            &model.sha256,
            Some((&self.language, samples)),
        )
        .await
        .map_err(failed)
    }
}

fn stage(dir: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    fs::create_dir_all(dir)?;
    let mut staging = NamedTempFile::new_in(dir)?;
    staging.write_all(bytes)?;
    staging.as_file().sync_all()?;
    Ok(staging)
}

// Match uploads by content, never by a client-supplied filename. Check the compressed
// hash before inflating and the raw hash again before loading or persisting it.
fn unpack(
    bytes: Vec<u8>,
    requested: Option<&'static Pack>,
) -> Result<(&'static Pack, Vec<u8>), PluginError> {
    let invalid = || {
        PluginError::invalid_argument(
            "expected an unmodified official TinyASR .tzf.gz or .tzf from the supported release",
        )
    };
    let gzip = bytes.starts_with(&[0x1f, 0x8b]);
    let model = PACKS
        .iter()
        .find(|model| {
            if requested.is_some_and(|expected| !gzip || expected.id != model.id) {
                return false;
            }
            let (size, hash) = if gzip {
                (model.compressed_bytes, &model.compressed_sha256)
            } else {
                (model.bytes, &model.sha256)
            };
            bytes.len() == size && verify(&bytes, size, hash).is_ok()
        })
        .ok_or_else(invalid)?;
    let raw = if gzip {
        inflate(&bytes, model.bytes).map_err(|_| invalid())?
    } else {
        bytes
    };
    Ok((model, raw))
}

pub(super) async fn install(
    dir: &Path,
    bytes: Vec<u8>,
    requested: Option<&'static Pack>,
) -> Result<(), PluginError> {
    let parent = dir.to_owned();
    let (model, staging) = tokio::task::spawn_blocking(move || {
        let (model, raw) = unpack(bytes, requested)?;
        let staging = stage(&parent, &raw).map_err(failed)?;
        Ok::<_, PluginError>((model, staging))
    })
    .await
    .map_err(failed)??;
    let languages = recognizer::run(staging.path(), &model.sha256, None)
        .await
        .map_err(failed)?;
    if !languages
        .lines()
        .eq(model.languages.iter().map(String::as_str))
    {
        return Err(PluginError::invalid_argument(
            "unexpected TinyASR languages",
        ));
    }
    let previous = current(dir);
    let language = previous
        .as_ref()
        .filter(|old| old.model_id == model.id)
        .map_or_else(|| model.languages[0].clone(), |old| old.language.clone());
    let path = model.path(dir);
    staging.persist(&path).map_err(failed)?;
    // The old pack stays usable until the selection has been committed atomically.
    let active = Selection {
        model_id: model.id.clone(),
        language,
    };
    if let Err(error) = active.persist(dir) {
        if previous.as_ref().is_none_or(|old| old.model_id != model.id) {
            let _ = fs::remove_file(path);
        }
        return Err(failed(error));
    }
    if let Some(old) = previous.filter(|old| old.model_id != model.id) {
        let _ = fs::remove_file(pack(&old.model_id)?.path(dir));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_has_safe_unique_ids_and_language_codes() {
        let mut ids = HashSet::new();
        for p in PACKS.iter() {
            assert!(ids.insert(&p.id));
            assert!(!p.id.is_empty() && p.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
            assert!(!p.languages.is_empty() && p.languages.iter().all(|l| !l.is_empty()));
            assert!(p.compressed_bytes < p.bytes && p.bytes < 64 * 1024 * 1024);
            for hash in [&p.sha256, &p.compressed_sha256] {
                assert!(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
    }

    #[test]
    fn rejects_truncated_or_oversized_inflation() {
        use flate2::{Compression, write::GzEncoder};
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(b"abc").unwrap();
        let data = encoder.finish().unwrap();
        assert_eq!(inflate(&data, 3).unwrap(), b"abc");
        assert!(inflate(&data, 2).is_err());
        assert!(inflate(&data[..data.len() - 1], 3).is_err());
    }
}
