use crate::ast::{Expr, Stmt};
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
