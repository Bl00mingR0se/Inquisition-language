use crate::telemetry::log_ram;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

const STREAM_BUF_SIZE: usize = 65536;
const ANDROID_MAGIC: &[u8; 8] = b"ANDROID!";

fn align_up(n: u64, align: u64) -> u64 {
    let rem = n % align;
    if rem == 0 {
        n
    } else {
        n + (align - rem)
    }
}

fn stream_copy(src: &str, writer: &mut File, buf: &mut [u8]) -> Result<u64, String> {
    let mut reader = File::open(src).map_err(|e| format!("open '{}' failed: {}", src, e))?;
    let mut written: u64 = 0;
    loop {
        let n = reader
            .read(buf)
            .map_err(|e| format!("read '{}' failed: {}", src, e))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("write payload failed: {}", e))?;
        written += n as u64;
    }
    Ok(written)
}

fn write_zeros(writer: &mut File, mut count: u64, buf: &[u8]) -> Result<(), String> {
    while count > 0 {
        let chunk = (count as usize).min(buf.len());
        writer
            .write_all(&buf[..chunk])
            .map_err(|e| format!("write padding failed: {}", e))?;
        count -= chunk as u64;
    }
    Ok(())
}

/// Emits a flat binary, Android `ANDROID!` boot/recovery image (v0 or v4),
/// or a 64-byte ARM64 Linux kernel Image header + payload, strictly streaming
/// via a fixed 64 KiB buffer and staging atomically via `.part` -> `rename`.
pub fn emit_image(
    format: &str,
    payload_path: &str,
    ramdisk_path: Option<&str>,
    out_path: &str,
) -> Result<String, String> {
    if let Some(parent) = Path::new(out_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create_dir_all('{}') failed: {}", parent.display(), e))?;
        }
    }

    let payload_sz = fs::metadata(payload_path)
        .map_err(|e| format!("stat '{}' failed: {}", payload_path, e))?
        .len();
    let ramdisk_sz = match ramdisk_path {
        Some(p) if p != "none" && !p.is_empty() => fs::metadata(p)
            .map_err(|e| format!("stat '{}' failed: {}", p, e))?
            .len(),
        _ => 0,
    };

    let part = format!("{}.part", out_path);
    let mut writer =
        File::create(&part).map_err(|e| format!("create '{}' failed: {}", part, e))?;
    let mut buf = [0u8; STREAM_BUF_SIZE];
    let zeros = [0u8; STREAM_BUF_SIZE];

    match format {
        "flat" => {
            stream_copy(payload_path, &mut writer, &mut buf)?;
            if ramdisk_sz > 0 {
                if let Some(rd) = ramdisk_path {
                    stream_copy(rd, &mut writer, &mut buf)?;
                }
            }
        }
        "android-v0" => {
            let page: u64 = 2048;
            let mut hdr = vec![0u8; page as usize];
            hdr[0..8].copy_from_slice(ANDROID_MAGIC);
            hdr[8..12].copy_from_slice(&(payload_sz as u32).to_le_bytes());
            hdr[16..20].copy_from_slice(&(ramdisk_sz as u32).to_le_bytes());
            hdr[36..40].copy_from_slice(&(page as u32).to_le_bytes());
            hdr[40..44].copy_from_slice(&0u32.to_le_bytes()); // header_version = 0
            writer
                .write_all(&hdr)
                .map_err(|e| format!("write header failed: {}", e))?;

            let wrote_k = stream_copy(payload_path, &mut writer, &mut buf)?;
            write_zeros(&mut writer, align_up(wrote_k, page) - wrote_k, &zeros)?;
            if ramdisk_sz > 0 {
                if let Some(rd) = ramdisk_path {
                    let wrote_r = stream_copy(rd, &mut writer, &mut buf)?;
                    write_zeros(&mut writer, align_up(wrote_r, page) - wrote_r, &zeros)?;
                }
            }
        }
        "android-v4" => {
            let page: u64 = 4096;
            let mut hdr = vec![0u8; page as usize];
            hdr[0..8].copy_from_slice(ANDROID_MAGIC);
            hdr[8..12].copy_from_slice(&(payload_sz as u32).to_le_bytes());
            hdr[12..16].copy_from_slice(&(ramdisk_sz as u32).to_le_bytes());
            hdr[40..44].copy_from_slice(&4u32.to_le_bytes()); // header_version = 4
            writer
                .write_all(&hdr)
                .map_err(|e| format!("write header failed: {}", e))?;

            let wrote_k = stream_copy(payload_path, &mut writer, &mut buf)?;
            write_zeros(&mut writer, align_up(wrote_k, page) - wrote_k, &zeros)?;
            if ramdisk_sz > 0 {
                if let Some(rd) = ramdisk_path {
                    let wrote_r = stream_copy(rd, &mut writer, &mut buf)?;
                    write_zeros(&mut writer, align_up(wrote_r, page) - wrote_r, &zeros)?;
                }
            }
        }
        "arm64-hdr" => {
            // Standard 64-byte ARM64 Linux Image header with magic "ARM\x64" at 0x38
            let mut hdr = [0u8; 64];
            let image_size = 64u64 + payload_sz;
            // text_offset = 0x80000 (512 KiB)
            hdr[8..16].copy_from_slice(&0x8_0000u64.to_le_bytes());
            hdr[16..24].copy_from_slice(&image_size.to_le_bytes());
            hdr[56..60].copy_from_slice(&0x644D_5241u32.to_le_bytes()); // "ARM\x64"
            writer
                .write_all(&hdr)
                .map_err(|e| format!("write ARM64 header failed: {}", e))?;
            stream_copy(payload_path, &mut writer, &mut buf)?;
        }
        other => {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "unknown image format '{}'; expected flat, android-v0, android-v4, or arm64-hdr",
                other
            ));
        }
    }

    writer
        .sync_all()
        .map_err(|e| format!("sync '{}' failed: {}", part, e))?;
    drop(writer);

    let digest = crate::sha256::sha256_file(&part)
        .map_err(|e| format!("sha256_file('{}') failed: {}", part, e))?;
    let out_size = fs::metadata(&part)
        .map_err(|e| format!("stat '{}' failed: {}", part, e))?
        .len();
    fs::rename(&part, out_path)
        .map_err(|e| format!("atomic rename '{}' -> '{}' failed: {}", part, out_path, e))?;

    println!(
        "OK: emitted {} image '{}' ({} bytes, sha256={})",
        format, out_path, out_size, digest
    );
    log_ram("emit-img");
    Ok(digest)
}
