use crate::journal::{stage_verified_expected, Journal};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub struct Stage<'a> {
    pub name: &'a str,
    pub program: &'a str,
    pub args: &'a [&'a str],
    pub output_src: &'a str,
    pub output_dst: &'a str,
    pub expected_sha256: Option<&'a str>,
    pub temp_dir: Option<&'a str>,
}

pub enum RunOutcome {
    Complete { ran: usize, skipped: usize },
    Yielded { ran: usize, skipped: usize, next_stage: String },
}

/// Runs stages sequentially with:
/// - pinned manifest journal resume (skips already-verified stages)
/// - wall-clock budget yield (exits cleanly before CI / OS timeouts)
/// - streaming 64 KiB staging + SHA-256 verification + atomic rename
/// - immediate temp directory cleanup after each stage
pub fn run_stages(
    journal_path: &str,
    manifest: &str,
    budget_secs: u64,
    stages: &[Stage<'_>],
) -> Result<RunOutcome, String> {
    let mut journal = Journal::open(journal_path, manifest)
        .map_err(|e| format!("Journal open '{}' failed: {}", journal_path, e))?;
    let start = Instant::now();
    let budget = Duration::from_secs(budget_secs);
    let mut ran = 0usize;
    let mut skipped = 0usize;

    println!("JOURNAL manifest={} ({})", journal.manifest(), journal_path);
    for stage in stages {
        if journal.is_done(stage.name) && Path::new(stage.output_dst).exists() {
            println!(
                "SKIP [{}] (verified {})",
                stage.name,
                journal.digest_of(stage.name).unwrap_or("")
            );
            skipped += 1;
            continue;
        }

        if budget_secs > 0 && start.elapsed() >= budget {
            println!(
                "YIELD before [{}] (budget {}s reached)",
                stage.name, budget_secs
            );
            return Ok(RunOutcome::Yielded {
                ran,
                skipped,
                next_stage: stage.name.to_string(),
            });
        }

        println!(
            "RUN  [{}]: {} {}",
            stage.name,
            stage.program,
            stage.args.join(" ")
        );
        let status = Command::new(stage.program)
            .args(stage.args)
            .status()
            .map_err(|e| format!("Stage '{}' exec failed: {}", stage.name, e))?;
        if !status.success() {
            return Err(format!(
                "Stage '{}' exited with status {}",
                stage.name,
                status.code().unwrap_or(-1)
            ));
        }

        let digest = stage_verified_expected(
            stage.output_src,
            stage.output_dst,
            stage.expected_sha256,
        )?;
        journal
            .mark_done(stage.name, &digest)
            .map_err(|e| format!("Journal update failed for '{}': {}", stage.name, e))?;
        println!("DONE [{}] sha256={}", stage.name, digest);

        if let Some(tmp) = stage.temp_dir {
            let p = Path::new(tmp);
            if p.is_dir() {
                fs::remove_dir_all(p)
                    .map_err(|e| format!("Cleanup '{}' failed: {}", tmp, e))?;
            }
        }
        ran += 1;
    }

    Ok(RunOutcome::Complete { ran, skipped })
}
