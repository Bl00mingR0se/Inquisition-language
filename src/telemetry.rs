use std::fs;

/// Reads Linux/Android `/proc/self/status` and returns `(vm_rss_kb, vm_hwm_kb)`.
/// Returns `None` on non-Linux platforms or if `/proc/self/status` is unavailable.
pub fn read_mem_kb() -> Option<(u64, u64)> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let mut rss = 0u64;
    let mut hwm = 0u64;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss = rest.split_whitespace().next()?.parse().ok()?;
        } else if let Some(rest) = line.strip_prefix("VmHWM:") {
            hwm = rest.split_whitespace().next()?.parse().ok()?;
        }
    }
    Some((rss, hwm))
}

/// Logs current resident RAM (`VmRSS`) and peak high-water mark (`VmHWM`) for `stage`.
pub fn log_ram(stage: &str) {
    match read_mem_kb() {
        Some((rss, hwm)) => {
            println!("RAM  [{}]: rss={} KB, peak={} KB", stage, rss, hwm);
        }
        None => {
            println!("RAM  [{}]: unavailable", stage);
        }
    }
}
