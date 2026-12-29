//! App-private write-ahead intents. The host's SavedHc is coupled to its
//! resource grants and name registry; NSH exposes only opaque local UUIDs.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, File, TryLockError},
    io::{ErrorKind, Read},
    path::Path,
    time::Duration,
};
use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

const JOURNAL: &str = "sessions.json";
const MAX_BYTES: u64 = 128 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journal {
    pub namespace: Uuid,
    core_id: Option<String>,
    pub terminals: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub id: Uuid,
    pub address: Option<String>,
}

impl Journal {
    pub fn new() -> Self {
        Self {
            namespace: Uuid::new_v4(),
            core_id: None,
            terminals: Vec::new(),
        }
    }

    pub fn bind_core(&mut self, hello: &Value) -> Result<()> {
        let id = hello["core"]["id"]
            .as_str()
            .context("hc omitted core identity")?;
        check_core(id)?;
        ensure!(
            self.core_id.as_deref().is_none_or(|saved| saved == id),
            "hc core identity changed; refusing to create or attach"
        );
        self.core_id = Some(id.to_owned());
        Ok(())
    }

    pub fn is_bound(&self) -> bool {
        self.core_id.is_some()
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            self.namespace.get_version_num() == 4,
            "invalid hc namespace"
        );
        if let Some(id) = &self.core_id {
            check_core(id)?;
        } else {
            ensure!(
                self.terminals.is_empty(),
                "hc sessions have no core identity"
            );
        }
        let mut ids = HashSet::new();
        let mut addresses = HashSet::new();
        for item in &self.terminals {
            ensure!(
                item.id.get_version_num() == 4 && ids.insert(item.id),
                "invalid or duplicate hc UUID"
            );
            if let Some(address) = &item.address {
                ensure!(
                    local_address(address) && addresses.insert(address),
                    "invalid or duplicate hc address"
                );
            }
        }
        Ok(())
    }

    pub fn read(dir: &Path) -> Result<Option<Self>> {
        ensure!(local(dir), "hc state directory must be local and absolute");
        if !private(dir, true)? {
            return Ok(None);
        }
        let path = dir.join(JOURNAL);
        if !private(&path, false)? {
            ensure!(
                !private(&dir.join("owner"), false)?,
                "hc session journal is missing"
            );
            return Ok(None);
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX_BYTES, "hc journal exceeds limit");
        let saved: Self = serde_json::from_slice(&bytes).context("invalid hc journal")?;
        saved.validate()?;
        let owner = dir.join("owner");
        if private(&owner, false)? {
            let mut marker = String::new();
            File::open(owner)?.take(37).read_to_string(&mut marker)?;
            ensure!(
                marker == saved.namespace.to_string(),
                "hc state namespace changed"
            );
        } else {
            ensure!(!saved.is_bound(), "hc namespace owner is missing");
            // Interrupted very first commit. No connection or intent could
            // have used this namespace before the marker was installed.
            return Ok(None);
        }
        Ok(Some(saved))
    }

    // Only stage and fsync asynchronously. Keep the actual rename synchronous
    // under the lock: cancellation cannot publish stale state after unlocking.
    pub async fn write(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        let bytes = serde_json::to_vec(self)?;
        // A pending null must always have room to become a quoted t + up to
        // seven digits. Never send a run whose address we couldn't commit.
        let pending = self
            .terminals
            .iter()
            .filter(|t| t.address.is_none())
            .count();
        ensure!(
            (bytes.len() + 6 * pending) as u64 <= MAX_BYTES,
            "hc journal is full"
        );
        stage(dir, &bytes).await?.persist(dir.join(JOURNAL))?;
        // Same marker as host Launch::prepare, on both platforms. Commit the
        // namespace before allowing hc to put any data in this directory.
        let owner = dir.join("owner");
        if !private(&owner, false)? {
            stage(dir, self.namespace.to_string().as_bytes())
                .await?
                .persist_noclobber(owner)?;
        }
        #[cfg(unix)]
        tokio::fs::File::open(dir).await?.sync_all().await?;
        Ok(())
    }
}

async fn stage(dir: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let file = NamedTempFile::new_in(dir)?;
    let mut writer = tokio::fs::File::from_std(file.as_file().try_clone()?);
    writer.write_all(bytes).await?;
    writer.flush().await?;
    writer.sync_all().await?;
    Ok(file)
}

impl Record {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            address: None,
        }
    }

    pub fn name(&self) -> String {
        format!("n-{}", &self.id.simple().to_string()[..30])
    }

    pub fn labels(&self, namespace: Uuid) -> Value {
        json!({"neko_native": namespace, "neko_session": self.id})
    }

    pub fn resolve(&self, namespace: Uuid, mut list: Value) -> Result<Value> {
        let labels = self.labels(namespace);
        let mut matching = list["terminals"]
            .as_array_mut()
            .context("hc omitted terminal list")?
            .iter_mut()
            .filter(|item| same_labels(&item["labels"], &labels));
        let terminal = matching
            .next()
            .context("hc creation outcome unknown or terminal missing; it was not recreated")?;
        ensure!(matching.next().is_none(), "ambiguous hc session identity");
        Ok(terminal.take())
    }

    pub fn verify<'a>(&self, namespace: Uuid, terminal: &'a Value) -> Result<&'a str> {
        let address = terminal["address"]
            .as_str()
            .context("hc omitted terminal address")?;
        ensure!(
            local_address(address)
                && self.address.as_deref().is_none_or(|saved| address == saved)
                && same_labels(&terminal["labels"], &self.labels(namespace))
                && terminal.get("name").is_none_or(|name| name == &self.name()),
            "hc terminal identity does not match the saved session"
        );
        Ok(address)
    }
}

pub(super) fn same_labels(labels: &Value, expected: &Value) -> bool {
    labels["neko_native"] == expected["neko_native"]
        && labels["neko_session"] == expected["neko_session"]
}

fn check_core(id: &str) -> Result<()> {
    ensure!(
        !id.trim().is_empty() && id.len() <= 256 && !id.chars().any(char::is_control),
        "invalid hc core identity"
    );
    Ok(())
}

// Local hc addresses: t, a nonzero digit, then base-30 digits/consonants.
// Never pass a machine-qualified address or a name back to the core.
fn local_address(address: &str) -> bool {
    let [b't', first @ b'1'..=b'9', tail @ ..] = address.as_bytes() else {
        return false;
    };
    // hc numbers t1..t9, t10..t1z, t20..., up to a positive u32 counter.
    tail.iter()
        .try_fold(u32::from(first - b'0'), |counter, byte| {
            let digit = match byte {
                b'0'..=b'9' => u32::from(byte - b'0'),
                _ => 10 + b"bcdfghjkmnpqrstvwxyz".iter().position(|b| b == byte)? as u32,
            };
            (counter - 1).checked_mul(30)?.checked_add(10 + digit)
        })
        .is_some()
}

pub(super) fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(), Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return false;
        }
    }
    path.is_absolute()
}

pub(super) fn private(path: &Path, directory: bool) -> Result<bool> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    ensure!(
        if directory {
            metadata.is_dir()
        } else {
            metadata.is_file()
        },
        "unexpected hc state file type"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            metadata.uid() == rustix::process::geteuid().as_raw() && metadata.mode() & 0o077 == 0,
            "hc state is not private to this user"
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            metadata.file_attributes() & 0x400 == 0,
            "hc state is a reparse point"
        );
    }
    Ok(true)
}

pub(super) async fn lock(dir: &Path) -> Result<File> {
    ensure!(local(dir), "hc state directory must be local and absolute");
    let mut builder = fs::DirBuilder::new();
    let mut options = File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        builder.mode(0o700);
        options
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    }
    builder.recursive(true).create(dir)?;
    ensure!(private(dir, true)?, "hc state directory disappeared");
    let path = dir.join("sessions.lock");
    private(&path, false)?;
    let file = options
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) => {
                    tokio::time::sleep(Duration::from_millis(25)).await
                }
                Err(TryLockError::Error(error)) => return Err(error.into()),
            }
        }
    })
    .await
    .context("hc session journal is busy")?
}
