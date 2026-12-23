mod ast;
mod checker;
mod elf_arm64;
mod elf_x64;
mod eval;
mod img_emit;
mod journal;
mod lexer;
mod lower;
mod manifest;
mod obj_link;
mod parser;
mod runner;
mod sha256;
mod telemetry;
mod vm;

use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("");

    if mode == "--ram" {
        telemetry::log_ram("now");
        process::exit(0);
    }

    if mode == "--check-dir" {
        if args.len() < 3 {
            eprintln!("Inquisition — usage: inquisition --check-dir <dir>");
            process::exit(1);
        }
        match checker::check_dir(&args[2]) {
            Ok((files, 0)) => {
                println!("OK: {} file(s) checked, 0 errors in '{}'", files, args[2]);
                process::exit(0);
            }
            Ok((files, errs)) => {
                eprintln!("{} error(s) across {} file(s) in '{}'.", errs, files, args[2]);
                process::exit(1);
            }
            Err(e) => {
                eprintln!("Inquisition scan error: {}", e);
                process::exit(1);
            }
        }
    }

    if mode == "--link-seq" {
        if args.len() < 5 {
            eprintln!("Inquisition — usage: inquisition --link-seq <out> <cleanup:0|1> <chunk1> [chunk2 ...]");
            process::exit(1);
        }
        let cleanup = args[3] == "1" || args[3] == "true";
        let chunks = &args[4..];
        match obj_link::link_sequential(chunks, &args[2], cleanup) {
            Ok(_) => process::exit(0),
            Err(e) => {
                eprintln!("Inquisition link error: {}", e);
                process::exit(1);
            }
        }
    }

    if mode == "--emit-img" {
        if args.len() < 6 {
            eprintln!("Inquisition — usage: inquisition --emit-img <flat|android-v0|android-v4|arm64-hdr> <payload> <ramdisk|none> <out>");
            process::exit(1);
        }
        match img_emit::emit_image(&args[2], &args[3], Some(&args[4]), &args[5]) {
            Ok(_) => process::exit(0),
            Err(e) => {
                eprintln!("Inquisition image error: {}", e);
                process::exit(1);
            }
        }
    }

    if mode == "--run-manifest" {
        if args.len() < 3 {
            eprintln!("Inquisition — usage: inquisition --run-manifest <manifest> [budget_secs]");
            process::exit(1);
        }
        let budget_override = if args.len() >= 4 {
            match args[3].parse::<u64>() {
                Ok(n) => Some(n),
                Err(_) => {
                    eprintln!("Inquisition manifest error: invalid budget_secs '{}'", args[3]);
                    process::exit(1);
                }
            }
        } else {
            None
        };
        match manifest::run_manifest_file(&args[2], budget_override) {
            Ok(runner::RunOutcome::Complete { ran, skipped }) => {
                println!("OK: manifest complete (ran={}, skipped={})", ran, skipped);
                telemetry::log_ram("manifest-done");
                process::exit(0);
            }
            Ok(runner::RunOutcome::Yielded { ran, skipped, next_stage }) => {
                println!("YIELD: ran={}, skipped={}, next={}", ran, skipped, next_stage);
                telemetry::log_ram("manifest-yield");
                process::exit(0);
            }
            Err(e) => {
                eprintln!("Inquisition manifest error: {}", e);
                process::exit(1);
            }
        }
    }

    if mode == "--stage" {
        if args.len() < 9 {
            eprintln!(
                "Inquisition — usage: inquisition --stage <journal> <manifest> <budget_secs> <name> <out_src> <out_dst> <program> [args...]"
            );
            process::exit(1);
        }
        let budget_secs: u64 = match args[4].parse() {
            Ok(n) => n,
            Err(_) => {
                eprintln!("Inquisition stage error: invalid budget_secs '{}'", args[4]);
                process::exit(1);
            }
        };
        let cmd_args: Vec<&str> = args[9..].iter().map(|s| s.as_str()).collect();
        let stage = runner::Stage {
            name: &args[5],
            program: &args[8],
            args: &cmd_args,
            output_src: &args[6],
            output_dst: &args[7],
            expected_sha256: None,
            temp_dir: None,
        };
        match runner::run_stages(&args[2], &args[3], budget_secs, &[stage]) {
            Ok(runner::RunOutcome::Complete { ran, skipped }) => {
                println!("OK: stage complete (ran={}, skipped={})", ran, skipped);
                process::exit(0);
            }
            Ok(runner::RunOutcome::Yielded { ran, skipped, next_stage }) => {
                println!("YIELD: ran={}, skipped={}, next={}", ran, skipped, next_stage);
                process::exit(0);
            }
            Err(e) => {
                eprintln!("Inquisition stage error: {}", e);
                process::exit(1);
            }
        }
    }

    let emit_elf = mode == "--emit-elf";
    let emit_arm64 = mode == "--emit-arm64";
    let is_emit = emit_elf || emit_arm64;
    if (is_emit && args.len() < 4) || (!is_emit && args.len() < 2) {
        eprintln!(
            "Inquisition v{} — usage: inquisition <file.inq> | --emit-elf|--emit-arm64 <file.inq> <out> | --emit-img <fmt> <payload> <rd|none> <out> | --link-seq <out> <0|1> <chunks...> | --check-dir <dir> | --run-manifest <file> [budget] | --ram",
            env!("CARGO_PKG_VERSION")
        );
        process::exit(1);
    }

    let path = if is_emit { &args[2] } else { &args[1] };
    let out_path = if is_emit { Some(args[3].as_str()) } else { None };
    let source = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("Inquisition: could not read '{}': {}", path, err);
            process::exit(1);
        }
    };

    match lexer::tokenize(&source) {
        Ok(tokens) => {
            let errs = checker::check(&tokens);
            if errs.is_empty() {
                println!("OK: {} tokens, 0 errors in '{}'", tokens.len(), path);
                match parser::parse(&tokens) {
                    Ok(stmts) => {
                        if let Some(out) = out_path {
                            let res = if emit_arm64 {
                                elf_arm64::emit_program(&stmts, out)
                            } else {
                                elf_x64::emit_program(&stmts, out)
                            };
                            if let Err(err) = res {
                                eprintln!("Inquisition ELF error: {}", err);
                                process::exit(1);
                            }
                            let arch = if emit_arm64 { "ARM64" } else { "x86_64" };
                            println!("OK: emitted native {} ELF64 binary '{}'", arch, out);
                            telemetry::log_ram("emit-elf");
                        } else {
                            match crate::vm::run(&stmts) {
                                Ok(val) => {
                                    if val != eval::Value::None {
                                        println!("=> {}", val.display());
                                    }
                                }
                                Err(err) => {
                                    eprintln!("Inquisition runtime error: {}", err);
                                    process::exit(1);
                                }
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "Inquisition parse halt! {}:{}:{} — {}",
                            path, e.line, e.col, e.message
                        );
                        process::exit(1);
                    }
                }
            } else {
                for e in &errs {
                    eprintln!("Inquisition halt! {}:{}:{} — {}", path, e.line, e.col, e.message);
                    eprintln!("  Hint: {}", e.hint);
                }
                eprintln!("{} error(s) found. Fix and retry.", errs.len());
                process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("Inquisition halt! {}:{}:{} — {}", path, e.line, e.col, e.message);
            eprintln!("  Hint: {}", e.hint);
            process::exit(1);
        }
    }
}
