use crate::runner::{run_stages, RunOutcome, Stage};
use std::fs;

/// Parsed multi-stage build manifest (pure-Rust INI format, zero dependencies).
///
/// Format:
/// ```text
/// manifest = build-v1
/// journal = target/build.inq_state
/// budget_secs = 0
///
/// [stage.prepare]
/// cmd = mkdir -p target/work
/// out_src = target/work/stamp.txt
/// out_dst = target/out/stamp.txt
/// sha256 = <optional 64-hex expected digest>
/// temp_dir = <optional directory to remove after DONE>
/// ```
pub struct Manifest {
    pub id: String,
    pub journal: String,
    pub budget_secs: u64,
    pub stages: Vec<StageSpec>,
}

pub struct StageSpec {
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    pub out_src: String,
    pub out_dst: String,
    pub sha256: Option<String>,
    pub temp_dir: Option<String>,
}

struct StageBuilder {
    name: String,
    line: usize,
    cmd: Option<String>,
    out_src: Option<String>,
    out_dst: Option<String>,
    sha256: Option<String>,
    temp_dir: Option<String>,
}

impl StageBuilder {
    fn new(name: String, line: usize) -> Self {
        Self {
            name,
            line,
            cmd: None,
            out_src: None,
            out_dst: None,
            sha256: None,
            temp_dir: None,
        }
    }

    fn finish(self, path: &str) -> Result<StageSpec, String> {
        let cmd_raw = self.cmd.ok_or_else(|| {
            format!(
                "{}:{}:1 — stage '{}' is missing required key 'cmd'",
                path, self.line, self.name
            )
        })?;
        let parts = split_cmd(&cmd_raw).map_err(|e| {
            format!(
                "{}:{}:1 — stage '{}' invalid cmd: {}",
                path, self.line, self.name, e
            )
        })?;
        if parts.is_empty() {
            return Err(format!(
                "{}:{}:1 — stage '{}' has empty 'cmd'",
                path, self.line, self.name
            ));
        }
        let out_src = self.out_src.ok_or_else(|| {
            format!(
                "{}:{}:1 — stage '{}' is missing required key 'out_src'",
                path, self.line, self.name
            )
        })?;
        let out_dst = self.out_dst.ok_or_else(|| {
            format!(
                "{}:{}:1 — stage '{}' is missing required key 'out_dst'",
                path, self.line, self.name
            )
        })?;

        if let Some(ref digest) = self.sha256 {
            let trimmed = digest.trim();
            if trimmed.len() != 64 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!(
                    "{}:{}:1 — stage '{}' invalid sha256 '{}': expected 64 hex chars",
                    path, self.line, self.name, trimmed
                ));
            }
        }

        let program = parts[0].clone();
        let args = parts[1..].to_vec();
        Ok(StageSpec {
            name: self.name,
            program,
            args,
            out_src,
            out_dst,
            sha256: self.sha256.map(|s| s.trim().to_ascii_lowercase()),
            temp_dir: self.temp_dir,
        })
    }
}

/// Splits a command string into argv tokens without invoking a shell.
/// Supports single quotes, double quotes, and backslash escaping.
pub fn split_cmd(input: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if q == '"' && c == '\\' {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    } else {
                        return Err("trailing backslash inside double quotes".to_string());
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                        in_token = true;
                    } else {
                        return Err("trailing backslash".to_string());
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        args.push(cur.clone());
                        cur.clear();
                        in_token = false;
                    }
                }
                _ => {
                    cur.push(c);
                    in_token = true;
                }
            },
        }
    }

    if quote.is_some() {
        return Err("unclosed quote in cmd".to_string());
    }
    if in_token {
        args.push(cur);
    }
    Ok(args)
}

pub fn load_manifest(path: &str) -> Result<Manifest, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("could not read manifest '{}': {}", path, e))?;

    let mut id: Option<String> = None;
    let mut journal: Option<String> = None;
    let mut budget_secs: u64 = 0;
    let mut stages: Vec<StageSpec> = Vec::new();
    let mut current: Option<StageBuilder> = None;

    for (idx, raw) in content.lines().enumerate() {
        let lineno = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            if let Some(builder) = current.take() {
                stages.push(builder.finish(path)?);
            }
            let section = line[1..line.len() - 1].trim();
            if let Some(name) = section.strip_prefix("stage.") {
                let name = name.trim();
                if name.is_empty() {
                    return Err(format!("{}:{}:1 — empty stage name", path, lineno));
                }
                current = Some(StageBuilder::new(name.to_string(), lineno));
                continue;
            }
            return Err(format!(
                "{}:{}:1 — unknown section '[{}]'; expected '[stage.<name>]'",
                path, lineno, section
            ));
        }

        let (key, val) = line.split_once('=').ok_or_else(|| {
            format!(
                "{}:{}:1 — expected 'key = value', got '{}'",
                path, lineno, line
            )
        })?;
        let k = key.trim();
        let v = val.trim();

        if let Some(ref mut builder) = current {
            match k {
                "cmd" => builder.cmd = Some(v.to_string()),
                "out_src" => builder.out_src = Some(v.to_string()),
                "out_dst" => builder.out_dst = Some(v.to_string()),
                "sha256" => {
                    if !v.is_empty() {
                        builder.sha256 = Some(v.to_string());
                    }
                }
                "temp_dir" => {
                    if !v.is_empty() {
                        builder.temp_dir = Some(v.to_string());
                    }
                }
                _ => {
                    return Err(format!(
                        "{}:{}:1 — unknown stage key '{}' in stage '{}'",
                        path, lineno, k, builder.name
                    ));
                }
            }
        } else {
            match k {
                "manifest" => id = Some(v.to_string()),
                "journal" => journal = Some(v.to_string()),
                "budget_secs" => {
                    budget_secs = v.parse::<u64>().map_err(|_| {
                        format!(
                            "{}:{}:1 — invalid budget_secs '{}': expected non-negative integer",
                            path, lineno, v
                        )
                    })?;
                }
                _ => {
                    return Err(format!(
                        "{}:{}:1 — unknown header key '{}'; expected manifest, journal, or budget_secs",
                        path, lineno, k
                    ));
                }
            }
        }
    }

    if let Some(builder) = current.take() {
        stages.push(builder.finish(path)?);
    }

    let id = id.ok_or_else(|| format!("{}:1:1 — missing required key 'manifest'", path))?;
    if id.is_empty() {
        return Err(format!("{}:1:1 — 'manifest' value cannot be empty", path));
    }
    let journal = journal.ok_or_else(|| format!("{}:1:1 — missing required key 'journal'", path))?;
    if journal.is_empty() {
        return Err(format!("{}:1:1 — 'journal' value cannot be empty", path));
    }
    if stages.is_empty() {
        return Err(format!("{}:1:1 — manifest defines zero [stage.<name>] sections", path));
    }

    Ok(Manifest {
        id,
        journal,
        budget_secs,
        stages,
    })
}

pub fn run_manifest_file(path: &str, budget_override: Option<u64>) -> Result<RunOutcome, String> {
    let manifest = load_manifest(path)?;
    let arg_refs: Vec<Vec<&str>> = manifest
        .stages
        .iter()
        .map(|s| s.args.iter().map(|a| a.as_str()).collect())
        .collect();
    let stages: Vec<Stage<'_>> = manifest
        .stages
        .iter()
        .zip(arg_refs.iter())
        .map(|(spec, refs)| Stage {
            name: spec.name.as_str(),
            program: spec.program.as_str(),
            args: refs.as_slice(),
            output_src: spec.out_src.as_str(),
            output_dst: spec.out_dst.as_str(),
            expected_sha256: spec.sha256.as_deref(),
            temp_dir: spec.temp_dir.as_deref(),
        })
        .collect();

    let budget = budget_override.unwrap_or(manifest.budget_secs);
    run_stages(&manifest.journal, &manifest.id, budget, &stages)
}
