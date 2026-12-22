mod ast;
mod checker;
mod eval;
mod lexer;
mod parser;

use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Inquisition v0.2.0 — usage: inquisition <file.inq>");
        process::exit(1);
    }

    let path = &args[1];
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
                        let mut ev = crate::vm::run(&stmts);
                        match ev.run(&stmts) {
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
