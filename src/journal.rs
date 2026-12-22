use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

const STREAM_BUF_SIZE: usize = 65536;

/// Append-only, crash-safe build state journal.
/// Stores `manifest=<rev>` and `<stage>=<sha256>` lines in deterministic sorted order in memory.
pub struct Journal {
    path: String,
    manifest: String,
    completed: BTreeMap<String, String>,
}

impl Journal {
    pub fn open(path: &str, manifest: &str) -> io::Result<Self> {
        let mut completed = BTreeMap::new();
        let mut saved_manifest = String::new();

        if Path::new(path).exists() {
            let content = fs::read_to_string(path)?;
            for raw in content.lines() {
                let line = raw.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    let key = k.trim();
                    let val = v.trim();
                    if key == "manifest" {
                        saved_manifest = val.to_string();
                    } else {
                        completed.insert(key.to_string(), val.to_string());
                    }
                }
            }
        }

        // If manifest changed, refuse stale cache silently: start fresh
        if !saved_manifest.is_empty() && saved_manifest != manifest {
            completed.clear();
            let mut f = File::create(path)?;
            writeln!(f, "manifest={}", manifest)?;
            f.sync_all()?;
        } else if saved_manifest.is_empty() {
            let mut f = OpenOptions::new().create(true).append(true).open(path)?;
            writeln!(f, "manifest={}", manifest)?;
            f.sync_all()?;
        }

        Ok(Self {
            path: path.to_string(),
            manifest: manifest.to_string(),
            completed,
        })
    }

    pub fn manifest(&self) -> &str {
        &self.manifest
    }

    pub fn is_done(&self, stage: &str) -> bool {
        self.completed.contains_key(stage)
    }

    pub fn digest_of(&self, stage: &str) -> Option<&str> {
        self.completed.get(stage).map(|s| s.as_str())
    }

    pub fn mark_done(&mut self, stage: &str, sha256_hex: &str) -> io::Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(&self.path)?;
        writeln!(f, "{}={}", stage, sha256_hex)?;
        f.sync_all()?;
        self.completed
            .insert(stage.to_string(), sha256_hex.to_string());
        Ok(())
    }
}

/// Streams `src` into `<dst>.part`, verifies SHA-256, then atomically renames to `dst`.
/// Works cleanly across mounts (e.g. internal storage -> external `out/`) without `EXDEV`.
pub fn stage_verified(src: &str, dst: &str) -> Result<String, String> {
    stage_verified_expected(src, dst, None)
}

/// Streams `src` into `<dst>.part`, computes SHA-256, optionally checks it against
/// `expected_sha256` (case-insensitive 64-hex), then atomically renames to `dst`.
pub fn stage_verified_expected(
    src: &str,
    dst: &str,
    expected_sha256: Option<&str>,
) -> Result<String, String> {
    if let Some(parent) = Path::new(dst).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create_dir_all('{}') failed: {}", parent.display(), e))?;
        }
    }
    let part = format!("{}.part", dst);
    let mut reader =
        File::open(src).map_err(|e| format!("open src '{}' failed: {}", src, e))?;
    let mut writer =
        File::create(&part).map_err(|e| format!("create part '{}' failed: {}", part, e))?;

    let mut buf = [0u8; STREAM_BUF_SIZE];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("read '{}' failed: {}", src, e))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("write '{}' failed: {}", part, e))?;
    }
    writer
        .sync_all()
        .map_err(|e| format!("sync '{}' failed: {}", part, e))?;
    drop(writer);

    let digest = crate::sha256::sha256_file(&part)
        .map_err(|e| format!("sha256_file('{}') failed: {}", part, e))?;

    if let Some(expected) = expected_sha256 {
        let exp = expected.trim().to_ascii_lowercase();
        if digest != exp {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "SHA-256 mismatch for '{}': expected {}, got {}",
                dst, exp, digest
            ));
        }
    }

    fs::rename(&part, dst)
        .map_err(|e| format!("atomic rename '{}' -> '{}' failed: {}", part, dst, e))?;
    Ok(digest)
}
