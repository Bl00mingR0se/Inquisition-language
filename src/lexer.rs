#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Ident(String),
    StringLit(String),
    Number(String),
    // Keywords
    Def,
    If,
    Else,
    Return,
    True,
    False,
    None,
    // Punctuation
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Semicolon,
    Colon,
    Comma,
    Eq,
    EqEq,
    Plus,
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
            match c {
                ' ' => { i += 1; }
                '#' => break,
                '(' => { tokens.push(Token { kind: TokenKind::LParen, line: line_no, col }); i += 1; }
                ')' => { tokens.push(Token { kind: TokenKind::RParen, line: line_no, col }); i += 1; }
                '[' => { tokens.push(Token { kind: TokenKind::LBracket, line: line_no, col }); i += 1; }
                ']' => { tokens.push(Token { kind: TokenKind::RBracket, line: line_no, col }); i += 1; }
                '{' => { tokens.push(Token { kind: TokenKind::LBrace, line: line_no, col }); i += 1; }
                '}' => { tokens.push(Token { kind: TokenKind::RBrace, line: line_no, col }); i += 1; }
                ':' => { tokens.push(Token { kind: TokenKind::Colon, line: line_no, col }); i += 1; }
                ',' => { tokens.push(Token { kind: TokenKind::Comma, line: line_no, col }); i += 1; }
                '+' => { tokens.push(Token { kind: TokenKind::Plus, line: line_no, col }); i += 1; }
                ';' => { tokens.push(Token { kind: TokenKind::Semicolon, line: line_no, col }); i += 1; }
                '=' => {
                    if i + 1 < chars.len() && chars[i + 1] == '=' {
                        tokens.push(Token { kind: TokenKind::EqEq, line: line_no, col });
                        i += 2;
                    } else {
                        tokens.push(Token { kind: TokenKind::Eq, line: line_no, col });
                        i += 1;
                    }
                }
                '"' | '\'' => {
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
                d if d.is_ascii_digit() => {
                    let mut n = String::new();
                    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                        n.push(chars[i]);
                        i += 1;
                    }
                    tokens.push(Token { kind: TokenKind::Number(n), line: line_no, col });
                }
                a if a.is_ascii_alphabetic() || a == '_' => {
                    let mut word = String::new();
                    while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                        word.push(chars[i]);
                        i += 1;
                    }
                    let kind = match word.as_str() {
                        "def" => TokenKind::Def,
                        "if" => TokenKind::If,
                        "else" => TokenKind::Else,
                        "return" => TokenKind::Return,
                        "True" => TokenKind::True,
                        "False" => TokenKind::False,
                        "None" => TokenKind::None,
                        _ => TokenKind::Ident(word),
                    };
                    tokens.push(Token { kind, line: line_no, col });
                }
                other => {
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
