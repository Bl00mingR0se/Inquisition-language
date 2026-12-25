#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Ident(String),
    StringLit(String),
    Number(String),
    // Keywords
    Def,
    If,
    Else,
    Elif,
    While,
    Break,
    Continue,
    Return,
    True,
    False,
    None,
    And,
    Or,
    Not,
    Mod,
    Struct,
    Iface,
    Defer,
    // Punctuation & operators
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Semicolon,
    Colon,
    Comma,
    Dot,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Shl,
    Shr,
    // Structure
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone)]
pub struct LexError {
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub hint: String,
}

const INDENT_WIDTH: usize = 3; // Rule of three (Tri-force)

pub fn tokenize(source: &str) -> Result<Vec<Token>, LexError> {
    let mut tokens = Vec::new();
    let mut indent_stack: Vec<usize> = vec![0];

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim_start_matches(' ');

        // Skip empty lines and # comments
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if raw_line.starts_with('\t') || trimmed.starts_with('\t') {
            return Err(LexError {
                line: line_no,
                col: 1,
                message: "Tab character found in indentation.".into(),
                hint: format!("Inquisition uses {} spaces per indent (no tabs).", INDENT_WIDTH),
            });
        }

        let spaces = raw_line.len() - trimmed.len();
        if spaces % INDENT_WIDTH != 0 {
            let rem = spaces % INDENT_WIDTH;
            let add = INDENT_WIDTH - rem;
            return Err(LexError {
                line: line_no,
                col: spaces + 1,
                message: format!("Found {} leading spaces (not a multiple of {}).", spaces, INDENT_WIDTH),
                hint: format!("Remove {} space(s) or add {} space(s) to match the 3-space grid.", rem, add),
            });
        }

        let current = *indent_stack.last().unwrap();
        if spaces > current {
            if spaces - current != INDENT_WIDTH {
                return Err(LexError {
                    line: line_no,
                    col: spaces + 1,
                    message: format!("Jumped from {} to {} spaces.", current, spaces),
                    hint: format!("Indent one level at a time ({} spaces).", current + INDENT_WIDTH),
                });
            }
            indent_stack.push(spaces);
            tokens.push(Token { kind: TokenKind::Indent, line: line_no, col: 1 });
        } else {
            while spaces < *indent_stack.last().unwrap() {
                indent_stack.pop();
                tokens.push(Token { kind: TokenKind::Dedent, line: line_no, col: 1 });
            }
            if spaces != *indent_stack.last().unwrap() {
                return Err(LexError {
                    line: line_no,
                    col: spaces + 1,
                    message: format!("Dedent to {} spaces doesn't match any open block.", spaces),
                    hint: format!("Expected one of {:?}.", indent_stack),
                });
            }
        }
        let chars: Vec<char> = trimmed.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let col = spaces + i + 1;
            let c = chars[i];
            let next = chars.get(i + 1).copied();

            if c == ' ' {
                i += 1;
                continue;
            }
            if c == '#' {
                break;
            }

            let simple = match c {
                '(' => Some(TokenKind::LParen),
                ')' => Some(TokenKind::RParen),
                '[' => Some(TokenKind::LBracket),
                ']' => Some(TokenKind::RBracket),
                '{' => Some(TokenKind::LBrace),
                '}' => Some(TokenKind::RBrace),
                ':' => Some(TokenKind::Colon),
                ',' => Some(TokenKind::Comma),
                '.' => Some(TokenKind::Dot),
                '+' => Some(TokenKind::Plus),
                '-' => Some(TokenKind::Minus),
                '*' => Some(TokenKind::Star),
                '/' => Some(TokenKind::Slash),
                '%' => Some(TokenKind::Percent),
                '&' => Some(TokenKind::Amp),
                '|' => Some(TokenKind::Pipe),
                '^' => Some(TokenKind::Caret),
                ';' => Some(TokenKind::Semicolon),
                _ => None,
            };
            if let Some(kind) = simple {
                tokens.push(Token { kind, line: line_no, col });
                i += 1;
                continue;
            }

            match (c, next) {
                ('=', Some('=')) => { tokens.push(Token { kind: TokenKind::EqEq, line: line_no, col }); i += 2; }
                ('=', _) => { tokens.push(Token { kind: TokenKind::Eq, line: line_no, col }); i += 1; }
                ('!', Some('=')) => { tokens.push(Token { kind: TokenKind::NotEq, line: line_no, col }); i += 2; }
                ('<', Some('<')) => { tokens.push(Token { kind: TokenKind::Shl, line: line_no, col }); i += 2; }
                ('<', Some('=')) => { tokens.push(Token { kind: TokenKind::LtEq, line: line_no, col }); i += 2; }
                ('<', _) => { tokens.push(Token { kind: TokenKind::Lt, line: line_no, col }); i += 1; }
                ('>', Some('>')) => { tokens.push(Token { kind: TokenKind::Shr, line: line_no, col }); i += 2; }
                ('>', Some('=')) => { tokens.push(Token { kind: TokenKind::GtEq, line: line_no, col }); i += 2; }
                ('>', _) => { tokens.push(Token { kind: TokenKind::Gt, line: line_no, col }); i += 1; }
                ('!', _) => {
                    return Err(LexError {
                        line: line_no,
                        col,
                        message: "Unexpected '!'.".into(),
                        hint: "Use '!=' to compare inequality.".into(),
                    });
                }
                ('"' | '\'', _) => {
                    let quote = c;
                    i += 1;
                    let mut s = String::new();
                    let mut closed = false;
                    while i < chars.len() {
                        if chars[i] == quote {
                            closed = true;
                            i += 1;
                            break;
                        }
                        s.push(chars[i]);
                        i += 1;
                    }
                    if !closed {
                        return Err(LexError {
                            line: line_no,
                            col,
                            message: "Unclosed string literal.".into(),
                            hint: format!("Add a closing {} before the end of line {}.", quote, line_no),
                        });
                    }
                    tokens.push(Token { kind: TokenKind::StringLit(s), line: line_no, col });
                }
                ('0', Some('x' | 'X')) => {
                    i += 2;
                    let mut hex = String::new();
                    while i < chars.len() && chars[i].is_ascii_hexdigit() {
                        hex.push(chars[i]);
                        i += 1;
                    }
                    if hex.is_empty() {
                        return Err(LexError {
                            line: line_no,
                            col,
                            message: "Incomplete hex literal.".into(),
                            hint: "Add at least one hex digit after '0x' (e.g. 0xFF).".into(),
                        });
                    }
                    let val = u64::from_str_radix(&hex, 16).map_err(|_| LexError {
                        line: line_no,
                        col,
                        message: format!("Hex literal '0x{}' is too large.", hex),
                        hint: "Keep hex literals within 64 bits.".into(),
                    })?;
                    tokens.push(Token { kind: TokenKind::Number(val.to_string()), line: line_no, col });
                }
                (d, _) if d.is_ascii_digit() => {
                    let mut n = String::new();
                    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                        n.push(chars[i]);
                        i += 1;
                    }
                    tokens.push(Token { kind: TokenKind::Number(n), line: line_no, col });
                }
                (a, _) if a.is_ascii_alphabetic() || a == '_' => {
                    let mut word = String::new();
                    while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                        word.push(chars[i]);
                        i += 1;
                    }
                    let kind = match word.as_str() {
                        "fun" => TokenKind::Def,
                        "if" => TokenKind::If,
                        "else" => TokenKind::Else,
                        "elif" => TokenKind::Elif,
                        "cyc" => TokenKind::While,
                        "stop" => TokenKind::Break,
                        "skip" => TokenKind::Continue,
                        "return" => TokenKind::Return,
                        "true" => TokenKind::True,
                        "false" => TokenKind::False,
                        "none" => TokenKind::None,
                        "and" => TokenKind::And,
                        "or" => TokenKind::Or,
                        "not" => TokenKind::Not,
                        "mod" => TokenKind::Mod,
                        "struct" => TokenKind::Struct,
                        "iface" => TokenKind::Iface,
                        "defer" => TokenKind::Defer,
                        _ => TokenKind::Ident(word),
                    };
                    tokens.push(Token { kind, line: line_no, col });
                }
                (other, _) => {
                    return Err(LexError {
                        line: line_no,
                        col,
                        message: format!("Unexpected character '{}'.", other),
                        hint: "Check for a stray symbol or typo on this line.".into(),
                    });
                }
            }
        }
        tokens.push(Token { kind: TokenKind::Newline, line: line_no, col: raw_line.len() + 1 });
    }

    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(Token { kind: TokenKind::Dedent, line: source.lines().count() + 1, col: 1 });
    }
    tokens.push(Token { kind: TokenKind::Eof, line: source.lines().count() + 1, col: 1 });
    Ok(tokens)
}
