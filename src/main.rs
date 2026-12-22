mod ast;
mod checker;
mod eval;
mod vm;
mod sha256;
mod elf_x64;
mod lexer;
mod parser;

use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
        let emit_elf = args.get(1).map(|s| s.as_str()) == Some("--emit-elf");
    if (emit_elf && args.len() < 4) || (!emit_elf && args.len() < 2) {
        eprintln!("Inquisition v0.2.0 — usage: inquisition <file.inq> | inquisition --emit-elf <file.inq> <out>");
        process::exit(1);
    }

    let path = if emit_elf { &args[2] } else { &args[1] };
    let out_path = if emit_elf { Some(args[3].as_str()) } else { None };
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
                            let mut lines = Vec::new();
                            for stmt in &stmts {
                                if let ast::Stmt::Expr(ast::Expr::Call { callee, args }) = stmt {
                                    if matches!(callee.as_str(), "say" | "show" | "print") {
                                        let mut parts = Vec::new();
                                        for a in args {
                                            if let ast::Expr::Str(s) = a {
                                                parts.push(s.as_str());
                                            }
                                        }
                                        if !parts.is_empty() {
                                            lines.push(parts.join(" "));
                                        }
                                    }
                                }
                            }
                            if let Err(err) = elf_x64::emit_print_binary(&lines, out) {
                                eprintln!("Inquisition ELF error: {}", err);
                                process::exit(1);
                            }
                            println!("OK: emitted native x86_64 ELF64 binary '{}' ({} line(s))", out, lines.len());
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
                        eprintln!("Inquisition parse halt! {}:{}:{} — {}", path, e.line, e.col, e.message);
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
