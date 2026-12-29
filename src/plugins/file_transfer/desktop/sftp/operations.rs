// Only a live listing can construct a preview or directory operation. The
// bridge never accepts an absolute target or a shell fragment for either.
const PREVIEW_LIMIT: u64 = 32 * 1024;
const NOT_TEXT: &str = "仅支持预览不含控制字符的 UTF-8 文本";

pub struct Operation {
    parent: String,
    target: Target,
}

enum Target {
    Text(RemoteFile),
    Directory(String),
}

impl Listing {
    pub fn preview(&self, name: &str) -> Result<Operation> {
        let file = self.file(name)?;
        if file.size > PREVIEW_LIMIT {
            return Err("只能预览不超过 32 KiB 的文本文件");
        }
        Ok(Operation {
            parent: self.directory.clone(),
            target: Target::Text(file),
        })
    }

    pub fn mkdir(&self, name: &str) -> Result<Operation> {
        if !valid_name(name) || name == ".neko-remoted-v1" {
            return Err("请输入有效的单级目录名");
        }
        let path = format!("{}/{name}", self.directory.trim_end_matches('/'));
        if !printable(&path) {
            return Err("远端路径过长");
        }
        if self.entries.iter().any(|entry| entry.name == name) {
            return Err("已存在同名文件或目录");
        }
        Ok(Operation {
            parent: self.directory.clone(),
            target: Target::Directory(path),
        })
    }
}

impl Operation {
    pub async fn run(self, host: &str, port: u16) -> Result<Option<String>> {
        let command = client::prepare(host, port).await?;
        timeout(Duration::from_secs(45), self.execute(command))
            .await
            .map_err(|_| "操作超时，请刷新目录核对")?
    }

    async fn execute(self, mut command: Command) -> Result<Option<String>> {
        match self.target {
            Target::Text(file) => {
                // Reuse the exact-length, before/after LSTAT + FSTAT and EOF
                // checks of downloads. Never return partial or lossy text.
                let mut data = Vec::with_capacity(file.size as usize);
                receive(command, &file, &mut data, |_| {}).await?;
                let text = String::from_utf8(data).map_err(|_| NOT_TEXT)?;
                if text.chars().any(|c| {
                    c.is_control() && !matches!(c, '\r' | '\n' | '\t')
                    || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                }) { return Err(NOT_TEXT); }
                Ok(Some(text.replace("\r\n", "\n").replace('\r', "\n")))
            }
            Target::Directory(path) => {
                let mut session = Session::start(&mut command).await?;
                if session.realpath(&self.parent).await? != self.parent
                    || session.lstat(&self.parent).await?.mode.unwrap_or_default() & 0o170000
                        != 0o040000
                {
                    return Err("远端目录已变化，请刷新");
                }
                session.mkdir(&path).await?;
                session.finish().await;
                Ok(None)
            }
        }
    }
}

#[cfg(all(test, unix))]
mod operation_tests {
    use super::super::test_server;
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    #[tokio::test]
    async fn openssh_preview_is_exact_utf8_small_and_listing_bound() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let Some(command) = test_server(root) else {
            return;
        };
        fs::write(root.join("text"), "蓝图\r\n\t$(cat)\r").unwrap();
        fs::write(root.join("empty"), []).unwrap();
        fs::write(root.join("limit"), vec![b'a'; PREVIEW_LIMIT as usize]).unwrap();
        fs::write(root.join("large"), vec![b'a'; PREVIEW_LIMIT as usize + 1]).unwrap();
        fs::write(root.join("nul"), b"abc\0d").unwrap();
        fs::write(root.join("esc"), b"abc\x1b[31m").unwrap();
        fs::write(root.join("bytes"), [0xff]).unwrap();
        fs::write(root.join("bidi"), "a\u{202e}b").unwrap();
        fs::create_dir(root.join("folder")).unwrap();
        symlink("text", root.join("link")).unwrap();
        let listing = list(command(), ".").await.unwrap();
        for invalid in ["large", "other", "link", "folder", "../text", "/text"] {
            assert!(listing.preview(invalid).is_err());
        }
        for invalid in ["nul", "esc", "bytes", "bidi"] {
            assert_eq!(
                listing.preview(invalid).unwrap().execute(command()).await,
                Err(NOT_TEXT)
            );
        }
        for (file, body) in [
            ("text", "蓝图\n\t$(cat)\n".to_owned()),
            ("empty", String::new()),
            ("limit", "a".repeat(PREVIEW_LIMIT as usize)),
        ] {
            assert_eq!(
                listing
                    .preview(file)
                    .unwrap()
                    .execute(command())
                    .await
                    .unwrap(),
                Some(body)
            );
        }
        fs::rename(root.join("text"), root.join("old")).unwrap();
        symlink("old", root.join("text")).unwrap();
        assert_eq!(
            listing.preview("text").unwrap().execute(command()).await,
            Err(CHANGED)
        );
    }

    #[tokio::test]
    async fn openssh_mkdir_is_one_private_child_no_clobber_and_rechecks_parent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let Some(command) = test_server(root) else {
            return;
        };
        let parent = root.join("parent");
        fs::create_dir(&parent).unwrap();
        fs::write(parent.join("file"), b"old").unwrap();
        let listing = list(command(), "parent").await.unwrap();
        for invalid in [
            "",
            ".",
            "..",
            "file",
            "a/b",
            "\\root",
            "bad\n",
            "../parent",
            ".neko-remoted-v1",
        ] {
            assert!(listing.mkdir(invalid).is_err());
        }
        let name = "项目 ' $(literal)";
        assert_eq!(
            listing.mkdir(name).unwrap().execute(command()).await,
            Ok(None)
        );
        assert_eq!(
            parent.join(name).metadata().unwrap().permissions().mode() & 0o077,
            0
        );
        assert!(
            listing
                .mkdir(name)
                .unwrap()
                .execute(command())
                .await
                .is_err()
        );
        fs::write(parent.join("new"), b"existing").unwrap();
        assert!(
            listing
                .mkdir("new")
                .unwrap()
                .execute(command())
                .await
                .is_err()
        );
        assert_eq!(fs::read(parent.join("new")).unwrap(), b"existing");
        fs::rename(&parent, root.join("other")).unwrap();
        symlink("other", &parent).unwrap();
        assert!(
            listing
                .mkdir("moved")
                .unwrap()
                .execute(command())
                .await
                .is_err()
        );
        assert!(!parent.join("moved").exists());
    }
}
