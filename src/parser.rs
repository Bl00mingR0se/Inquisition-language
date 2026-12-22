use crate::ast::{BinOp, Expr, Stmt};
use crate::lexer::{Token, TokenKind};

#[derive(Debug, Clone)]
pub struct ParseError {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

pub struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    pub fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        tok
    }

    fn err(&self, message: impl Into<String>) -> ParseError {
        let tok = self.peek();
        ParseError {
            line: tok.line,
            col: tok.col,
            message: message.into(),
        }
    }

    fn skip_newlines(&mut self) {
        while self.peek().kind == TokenKind::Newline {
            self.advance();
        }
    }

    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<Token, ParseError> {
        if self.peek().kind == expected {
            Ok(self.advance())
        } else {
            Err(self.err(format!("Expected {}.", label)))
        }
    }

    pub fn parse_program(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while self.peek().kind != TokenKind::Eof {
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        Ok(stmts)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        self.expect(TokenKind::Colon, "':'")?;
        self.skip_newlines();
        self.expect(TokenKind::Indent, "a 3-space indented block")?;
        let mut body = Vec::new();
        self.skip_newlines();
        while !matches!(self.peek().kind, TokenKind::Dedent | TokenKind::Eof) {
            body.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        if self.peek().kind == TokenKind::Dedent {
            self.advance();
        }
        Ok(body)
    }
    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        match self.peek().kind.clone() {
            TokenKind::Def => {
                self.advance();
                let name = match self.advance().kind {
                    TokenKind::Ident(s) => s,
                    _ => return Err(self.err("Expected a function name after 'def'.")),
                };
                self.expect(TokenKind::LParen, "'('")?;
                let mut params = Vec::new();
                if self.peek().kind != TokenKind::RParen {
                    loop {
                        match self.advance().kind {
                            TokenKind::Ident(p) => params.push(p),
                            _ => return Err(self.err("Expected a parameter name.")),
                        }
                        if self.peek().kind == TokenKind::Comma {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(TokenKind::RParen, "')'")?;
                let body = self.parse_block()?;
                Ok(Stmt::Def { name, params, body })
            }
            TokenKind::If => {
                self.advance();
                let cond = self.parse_expr()?;
                let then_body = self.parse_block()?;
                self.skip_newlines();
                let else_body = if self.peek().kind == TokenKind::Else {
                    self.advance();
                    self.parse_block()?
                } else {
                    Vec::new()
                };
                Ok(Stmt::If { cond, then_body, else_body })
            }
            TokenKind::While => {
                self.advance();
                let cond = self.parse_expr()?;
                let body = self.parse_block()?;
                Ok(Stmt::While { cond, body })
            }
            TokenKind::Break => { self.advance(); Ok(Stmt::Break) }
            TokenKind::Continue => { self.advance(); Ok(Stmt::Continue) }
            TokenKind::Return => {
                self.advance();
                if matches!(self.peek().kind, TokenKind::Newline | TokenKind::Eof | TokenKind::Dedent) {
                    Ok(Stmt::Return(None))
                } else {
                    Ok(Stmt::Return(Some(self.parse_expr()?)))
                }
            }
            TokenKind::Ident(name) => {
                if self.tokens.get(self.pos + 1).map(|t| &t.kind) == Some(&TokenKind::Eq) {
                    self.advance(); // ident
                    self.advance(); // =
                    let value = self.parse_expr()?;
                    Ok(Stmt::Assign { name, value })
                } else if self.tokens.get(self.pos + 1).map(|t| &t.kind) == Some(&TokenKind::LBracket) {
                    let saved = self.pos;
                    self.advance(); // ident
                    self.advance(); // [
                    let index = self.parse_expr()?;
                    if self.peek().kind == TokenKind::RBracket
                        && self.tokens.get(self.pos + 1).map(|t| &t.kind) == Some(&TokenKind::Eq)
                    {
                        self.advance(); // ]
                        self.advance(); // =
                        let value = self.parse_expr()?;
                        Ok(Stmt::IndexAssign { name, index, value })
                    } else {
                        self.pos = saved;
                        Ok(Stmt::Expr(self.parse_expr()?))
                    }
                } else {
                    Ok(Stmt::Expr(self.parse_expr()?))
                }
            }
            _ => Ok(Stmt::Expr(self.parse_expr()?)),
        }
    }


    fn parse_bin<F>(&mut self, mut next: F, ops: &[(TokenKind, BinOp)]) -> Result<Expr, ParseError>
    where
        F: FnMut(&mut Self) -> Result<Expr, ParseError>,
    {
        let mut expr = next(self)?;
        while let Some((_, op)) = ops.iter().find(|(k, _)| *k == self.peek().kind) {
            let op = *op;
            self.advance();
            let rhs = next(self)?;
            expr = Expr::Binary { op, left: Box::new(expr), right: Box::new(rhs) };
        }
        Ok(expr)
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> { self.parse_or() }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_and, &[(TokenKind::Or, BinOp::Or)])
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_not, &[(TokenKind::And, BinOp::And)])
    }

    fn parse_not(&mut self) -> Result<Expr, ParseError> {
        if self.peek().kind == TokenKind::Not {
            self.advance();
            let inner = self.parse_not()?;
            return Ok(Expr::Not(Box::new(inner)));
        }
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_bitor, &[
            (TokenKind::EqEq, BinOp::Eq),
            (TokenKind::NotEq, BinOp::NotEq),
            (TokenKind::Lt, BinOp::Lt),
            (TokenKind::Gt, BinOp::Gt),
            (TokenKind::LtEq, BinOp::LtEq),
            (TokenKind::GtEq, BinOp::GtEq),
        ])
    }

    fn parse_bitor(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_bitxor, &[(TokenKind::Pipe, BinOp::BitOr)])
    }

    fn parse_bitxor(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_bitand, &[(TokenKind::Caret, BinOp::BitXor)])
    }

    fn parse_bitand(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_shift, &[(TokenKind::Amp, BinOp::BitAnd)])
    }

    fn parse_shift(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_add, &[
            (TokenKind::Shl, BinOp::Shl),
            (TokenKind::Shr, BinOp::Shr),
        ])
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_mul, &[
            (TokenKind::Plus, BinOp::Add),
            (TokenKind::Minus, BinOp::Sub),
        ])
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        self.parse_bin(Self::parse_primary, &[
            (TokenKind::Star, BinOp::Mul),
            (TokenKind::Slash, BinOp::Div),
            (TokenKind::Percent, BinOp::Mod),
        ])
    }

        fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let tok = self.advance();
        let mut expr = match tok.kind {
            TokenKind::StringLit(s) => Expr::Str(s),
            TokenKind::Number(n) => Expr::Num(n.parse::<f64>().unwrap_or(0.0)),
            TokenKind::True => Expr::Bool(true),
            TokenKind::False => Expr::Bool(false),
            TokenKind::None => Expr::None,
            TokenKind::LBracket => {
                let mut items = Vec::new();
                if self.peek().kind != TokenKind::RBracket {
                    loop {
                        items.push(self.parse_expr()?);
                        if self.peek().kind == TokenKind::Comma {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(TokenKind::RBracket, "']'")?;
                Expr::List(items)
            }
            TokenKind::Ident(name) => {
                if self.peek().kind == TokenKind::LParen {
                    self.advance();
                    let mut args = Vec::new();
                    if self.peek().kind != TokenKind::RParen {
                        loop {
                            args.push(self.parse_expr()?);
                            if self.peek().kind == TokenKind::Comma {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(TokenKind::RParen, "')'")?;
                    Expr::Call { callee: name, args }
                } else {
                    Expr::Ident(name)
                }
            }
            TokenKind::LParen => {
                let inner = self.parse_expr()?;
                self.expect(TokenKind::RParen, "')'")?;
                inner
            }
            _ => return Err(ParseError {
                line: tok.line,
                col: tok.col,
                message: format!("Unexpected token {:?} in expression.", tok.kind),
            }),
        };
        while self.peek().kind == TokenKind::LBracket {
            self.advance();
            let index = self.parse_expr()?;
            self.expect(TokenKind::RBracket, "']'")?;
            expr = Expr::Index { target: Box::new(expr), index: Box::new(index) };
        }
        Ok(expr)
    }
}

pub fn parse(tokens: &[Token]) -> Result<Vec<Stmt>, ParseError> {
    Parser::new(tokens).parse_program()
}
