mod lexer;

use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Inquisition v0.1.0 — usage: inquisition <file.inq>");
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
        Ok(tokens) => println!("OK: {} tokens from '{}'", tokens.len(), path),
        Err(e) => {
            eprintln!("Inquisition halt! {}:{}:{} — {}", path, e.line, e.col, e.message);
            eprintln!("  Hint: {}", e.hint);
            process::exit(1);
        }
    }
}
