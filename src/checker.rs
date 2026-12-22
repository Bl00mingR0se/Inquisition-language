use crate::lexer::{Token, TokenKind};

#[derive(Debug, Clone)]
pub struct CheckError {
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub hint: String,
}

fn is_value(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::StringLit(_)
            | TokenKind::Number(_)
            | TokenKind::True
            | TokenKind::False
            | TokenKind::None
            | TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::RBrace
    )
}

fn is_value_start(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::StringLit(_)
            | TokenKind::Number(_)
            | TokenKind::True
            | TokenKind::False
            | TokenKind::None
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::LBrace
    )
}

fn matching_closer(open: char) -> char {
    match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        _ => open,
    }
}

pub fn check(tokens: &[Token]) -> Vec<CheckError> {
    let mut errors = Vec::new();
    let mut stack: Vec<(char, usize, usize)> = Vec::new();
    let mut block_kw: Option<(&str, usize, usize)> = None;
    let mut in_if_header = false;
    let mut expect_indent_after: Option<usize> = None;
    let mut prev: Option<&Token> = None;

    for tok in tokens {
        if tok.kind == TokenKind::Comma {
            if let Some(p) = prev {
                if matches!(
                    p.kind,
                    TokenKind::Comma | TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace
                ) {
                    errors.push(CheckError {
                        line: tok.line,
                        col: tok.col,
                        message: "Extra or misplaced ','.".into(),
                        hint: "Remove this ',' or add the missing value before it.".into(),
                    });
                }
            }
        }

        if !stack.is_empty() && is_value_start(&tok.kind) {
            if let Some(p) = prev {
                if p.line == tok.line && is_value(&p.kind) {
                    let allow_call = matches!(p.kind, TokenKind::Ident(_))
                        && matches!(tok.kind, TokenKind::LParen | TokenKind::LBracket);
                    if !allow_call {
                        errors.push(CheckError {
                            line: tok.line,
                            col: tok.col,
                            message: "Missing ',' between values.".into(),
                            hint: "Add a ',' before this item.".into(),
                        });
                    }
                }
            }
        }
        match &tok.kind {
            TokenKind::LParen => stack.push(('(', tok.line, tok.col)),
            TokenKind::LBracket => stack.push(('[', tok.line, tok.col)),
            TokenKind::LBrace => stack.push(('{', tok.line, tok.col)),
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                let closer = match tok.kind {
                    TokenKind::RParen => ')',
                    TokenKind::RBracket => ']',
                    _ => '}',
                };
                match stack.pop() {
                    Some((open, _, _)) if matching_closer(open) == closer => {}
                    Some((open, open_line, open_col)) => {
                        let right = matching_closer(open);
                        errors.push(CheckError {
                            line: tok.line,
                            col: tok.col,
                            message: format!(
                                "Found '{}' but '{}' opened at {}:{} wasn't closed.",
                                closer, open, open_line, open_col
                            ),
                            hint: format!("Use '{}' here (or close '{}' first).", right, open),
                        });
                    }
                    None => {
                        errors.push(CheckError {
                            line: tok.line,
                            col: tok.col,
                            message: format!("Extra '{}' with no matching opener.", closer),
                            hint: "Remove this closing bracket or add its opener.".into(),
                        });
                    }
                }
            }
            TokenKind::Semicolon => {
                errors.push(CheckError {
                    line: tok.line,
                    col: tok.col,
                    message: "Unexpected ';'.".into(),
                    hint: "Inquisition ends statements with newlines — remove ';' or split lines.".into(),
                });
            }
            TokenKind::Eq => {
                if in_if_header {
                    errors.push(CheckError {
                        line: tok.line,
                        col: tok.col,
                        message: "Single '=' used inside an 'if' condition.".into(),
                        hint: "Did you mean '==' to compare values?".into(),
                    });
                }
            }
            TokenKind::Def => block_kw = Some(("def", tok.line, tok.col)),
            TokenKind::If => {
                block_kw = Some(("if", tok.line, tok.col));
                in_if_header = true;
            }
            TokenKind::While => {
                block_kw = Some(("while", tok.line, tok.col));
                in_if_header = true;
            }
            TokenKind::Else => block_kw = Some(("else", tok.line, tok.col)),
            TokenKind::Colon => {
                if let Some(p) = prev {
                    if p.kind == TokenKind::Colon {
                        errors.push(CheckError {
                            line: tok.line,
                            col: tok.col,
                            message: "Double '::' found.".into(),
                            hint: "Remove the extra ':'.".into(),
                        });
                    }
                }
                block_kw = None;
                in_if_header = false;
                if stack.is_empty() {
                    expect_indent_after = Some(tok.line);
                }
            }
            TokenKind::Indent => {
                expect_indent_after = None;
            }
            TokenKind::Newline => {
                if let Some((kw, kw_line, kw_col)) = block_kw.take() {
                    errors.push(CheckError {
                        line: kw_line,
                        col: kw_col,
                        message: format!("'{}' statement is missing ':'.", kw),
                        hint: "Add ':' at the end of this line.".into(),
                    });
                }
                in_if_header = false;
            }
            TokenKind::Eof => break,
            _ => {
                if let Some(colon_line) = expect_indent_after.take() {
                    if tok.line > colon_line {
                        errors.push(CheckError {
                            line: tok.line,
                            col: tok.col,
                            message: format!(
                                "Expected a 3-space indented block after ':' on line {}.",
                                colon_line
                            ),
                            hint: "Add 3 spaces before this line.".into(),
                        });
                    }
                }
            }
        }

        if !matches!(tok.kind, TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent) {
            prev = Some(tok);
        }
    }

    for (open, open_line, open_col) in stack {
        let closer = matching_closer(open);
        errors.push(CheckError {
            line: open_line,
            col: open_col,
            message: format!("'{}' was never closed.", open),
            hint: format!("Add a matching '{}' for the opener at {}:{}.", closer, open_line, open_col),
        });
    }

    errors
}
