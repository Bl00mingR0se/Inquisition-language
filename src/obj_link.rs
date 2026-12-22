use crate::telemetry::log_ram;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

const STREAM_BUF_SIZE: usize = 65536;

/// Streams object/chunk files one at a time into `out_path` (atomic `.part` -> `rename`),
/// verifies final SHA-256, logs live/peak RAM after each chunk, and optionally removes
/// each consumed chunk immediately to keep peak disk strictly bounded.
pub fn link_sequential(
    chunks: &[String],
    out_path: &str,
    cleanup_chunks: bool,
) -> Result<String, String> {
    if chunks.is_empty() {
        return Err("link_sequential requires at least one chunk file".to_string());
    }
    if let Some(parent) = Path::new(out_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create_dir_all('{}') failed: {}", parent.display(), e))?;
        }
    }

    let part = format!("{}.part", out_path);
    let mut writer =
        File::create(&part).map_err(|e| format!("create '{}' failed: {}", part, e))?;
    let mut buf = [0u8; STREAM_BUF_SIZE];
    let mut total_bytes: u64 = 0;

    for (idx, chunk) in chunks.iter().enumerate() {
        let mut reader =
            File::open(chunk).map_err(|e| format!("open chunk '{}' failed: {}", chunk, e))?;
        let mut chunk_bytes: u64 = 0;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("read chunk '{}' failed: {}", chunk, e))?;
            if n == 0 {
                break;
            }
            writer
                .write_all(&buf[..n])
                .map_err(|e| format!("write '{}' failed: {}", part, e))?;
            chunk_bytes += n as u64;
        }
        drop(reader);
        total_bytes += chunk_bytes;
        println!(
            "LINK [{}/{}]: {} ({} bytes)",
            idx + 1,
            chunks.len(),
            chunk,
            chunk_bytes
        );
        log_ram("link-chunk");

        if cleanup_chunks {
            fs::remove_file(chunk)
                .map_err(|e| format!("cleanup chunk '{}' failed: {}", chunk, e))?;
            println!("FREE [{}]", chunk);
        }
    }

    writer
        .sync_all()
        .map_err(|e| format!("sync '{}' failed: {}", part, e))?;
    drop(writer);

    let digest = crate::sha256::sha256_file(&part)
        .map_err(|e| format!("sha256_file('{}') failed: {}", part, e))?;
    fs::rename(&part, out_path)
        .map_err(|e| format!("atomic rename '{}' -> '{}' failed: {}", part, out_path, e))?;

    println!(
        "OK: linked {} chunk(s) -> '{}' ({} bytes, sha256={})",
        chunks.len(),
        out_path,
        total_bytes,
        digest
    );
    log_ram("link-done");
    Ok(digest)
}
