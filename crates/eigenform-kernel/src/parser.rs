//! Pratt parser.
//!
//! Precedence (low → high): `||`, `&&`, comparisons, `+ -`, `* / .* ./`, unary `- !`,
//! `^` (right-associative, so `-2^2 == -4`), postfix call / index / field.
//! Newlines separate statements except inside `(...)` and `[...]`, or after a binary operator.

use crate::ast::*;
use crate::error::{DiagKind, Diagnostic, KResult, Span};
use crate::lexer::{lex, Tok, Token};

pub fn parse(src: &str) -> KResult<Program> {
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0, nl_insignificant: vec![false], depth: 0 };
    let stmts = p.stmts_until(&Tok::Eof)?;
    Ok(Program { stmts })
}

/// Maximum syntactic nesting, protects the recursive-descent stack.
const MAX_DEPTH: usize = 256;

struct Parser {
    toks: Vec<Token>,
    pos: usize,
    nl_insignificant: Vec<bool>,
    depth: usize,
}

fn perr(span: Span, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagKind::Parse, msg).with_span(span)
}

impl Parser {
    fn skip_nl_if_needed(&mut self) {
        if *self.nl_insignificant.last().unwrap() {
            while self.toks[self.pos].tok == Tok::Newline {
                self.pos += 1;
            }
        }
    }
    fn peek(&mut self) -> &Tok {
        self.skip_nl_if_needed();
        &self.toks[self.pos].tok
    }
    fn span(&mut self) -> Span {
        self.skip_nl_if_needed();
        self.toks[self.pos].span
    }
    fn prev_span(&self) -> Span {
        self.toks[self.pos.saturating_sub(1)].span
    }
    fn next(&mut self) -> Token {
        self.skip_nl_if_needed();
        let t = self.toks[self.pos].clone();
        if t.tok != Tok::Eof {
            self.pos += 1;
        }
        t
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == t {
            self.next();
            true
        } else {
            false
        }
    }
    fn skip_newlines(&mut self) {
        while matches!(self.toks[self.pos].tok, Tok::Newline | Tok::Semi) {
            self.pos += 1;
        }
    }
    fn expect(&mut self, t: &Tok, what: &str) -> KResult<Span> {
        let sp = self.span();
        if self.peek() == t {
            self.next();
            Ok(sp)
        } else {
            let found = format!("{:?}", self.peek());
            Err(perr(sp, format!("expected {what}, found {found}")).with_hint(format!("insert {what}")))
        }
    }
    fn ident(&mut self, what: &str) -> KResult<String> {
        let sp = self.span();
        match self.next().tok {
            Tok::Ident(s) => Ok(s),
            other => Err(perr(sp, format!("expected {what}, found {other:?}"))),
        }
    }

    fn stmts_until(&mut self, end: &Tok) -> KResult<Vec<Stmt>> {
        let mut out = Vec::new();
        loop {
            self.skip_newlines();
            if &self.toks[self.pos].tok == end {
                break;
            }
            if self.toks[self.pos].tok == Tok::Eof {
                return Err(perr(self.toks[self.pos].span, "unexpected end of input").with_hint("close the open block with '}'"));
            }
            out.push(self.stmt()?);
            match &self.toks[self.pos].tok {
                Tok::Newline | Tok::Semi => {}
                t if t == end => {}
                _ => {
                    let sp = self.toks[self.pos].span;
                    return Err(perr(sp, format!("unexpected {:?} after statement", self.toks[self.pos].tok))
                        .with_hint("put each statement on its own line or separate them with ';'"));
                }
            }
        }
        Ok(out)
    }

    fn stmt(&mut self) -> KResult<Stmt> {
        let start = self.span();
        let kind = match self.peek().clone() {
            Tok::Let => {
                self.next();
                let name = self.ident("a variable name")?;
                self.expect(&Tok::Assign, "'='")?;
                StmtKind::Let(name, self.expr()?)
            }
            Tok::Fn if matches!(self.toks.get(self.pos + 1).map(|t| &t.tok), Some(Tok::Ident(_))) => {
                self.next();
                let name = self.ident("a function name")?;
                let params = self.params()?;
                let body = self.fn_body()?;
                StmtKind::FnDef(name, params, body)
            }
            Tok::For => {
                self.next();
                let var = self.ident("a loop variable")?;
                self.expect(&Tok::In, "'in'")?;
                let iter = self.expr()?;
                let body = self.block()?;
                StmtKind::For(var, iter, body)
            }
            Tok::While => {
                self.next();
                let cond = self.expr()?;
                let body = self.block()?;
                StmtKind::While(cond, body)
            }
            Tok::Return => {
                self.next();
                if matches!(self.toks[self.pos].tok, Tok::Newline | Tok::Semi | Tok::RBrace | Tok::Eof) {
                    StmtKind::Return(None)
                } else {
                    StmtKind::Return(Some(self.expr()?))
                }
            }
            Tok::Ident(name) if self.toks.get(self.pos + 1).map(|t| &t.tok) == Some(&Tok::Assign) => {
                self.next();
                self.next();
                StmtKind::Assign(name, self.expr()?)
            }
            _ => StmtKind::Expr(self.expr()?),
        };
        Ok(Stmt { kind, span: start.join(self.prev_span()) })
    }

    fn params(&mut self) -> KResult<Vec<String>> {
        self.expect(&Tok::LParen, "'('")?;
        self.nl_insignificant.push(true);
        let mut ps = Vec::new();
        if !self.eat(&Tok::RParen) {
            loop {
                ps.push(self.ident("a parameter name")?);
                if self.eat(&Tok::Comma) {
                    continue;
                }
                self.nl_insignificant.pop();
                self.expect(&Tok::RParen, "')'")?;
                return Ok(ps);
            }
        }
        self.nl_insignificant.pop();
        Ok(ps)
    }

    fn fn_body(&mut self) -> KResult<Expr> {
        if self.eat(&Tok::Arrow) {
            self.skip_newlines();
            self.expr()
        } else {
            self.block()
        }
    }

    fn block(&mut self) -> KResult<Expr> {
        let start = self.expect(&Tok::LBrace, "'{'")?;
        self.nl_insignificant.push(false);
        let stmts = self.stmts_until(&Tok::RBrace)?;
        self.nl_insignificant.pop();
        let end = self.expect(&Tok::RBrace, "'}'")?;
        Ok(Expr { kind: ExprKind::Block(stmts), span: start.join(end) })
    }

    pub fn expr(&mut self) -> KResult<Expr> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            let sp = self.span();
            return Err(Diagnostic::limit("expression nesting is too deep").with_span(sp).with_hint("split the expression using intermediate 'let' bindings"));
        }
        let r = self.binary(0);
        self.depth -= 1;
        r
    }

    fn binop(t: &Tok) -> Option<BinOp> {
        Some(match t {
            Tok::OrOr => BinOp::Or,
            Tok::AndAnd => BinOp::And,
            Tok::EqEq => BinOp::Eq,
            Tok::Ne => BinOp::Ne,
            Tok::Lt => BinOp::Lt,
            Tok::Le => BinOp::Le,
            Tok::Gt => BinOp::Gt,
            Tok::Ge => BinOp::Ge,
            Tok::Plus => BinOp::Add,
            Tok::Minus => BinOp::Sub,
            Tok::Star => BinOp::Mul,
            Tok::DotStar => BinOp::EMul,
            Tok::Slash => BinOp::Div,
            Tok::DotSlash => BinOp::EDiv,
            Tok::Caret => BinOp::Pow,
            _ => return None,
        })
    }

    fn binary(&mut self, min_prec: u8) -> KResult<Expr> {
        let mut lhs = self.unary()?;
        loop {
            let t = self.peek().clone();
            let Some(op) = Self::binop(&t) else { break };
            let p = op.precedence();
            if p < min_prec || op == BinOp::Pow {
                break; // ^ handled in unary/power level
            }
            self.next();
            self.skip_newlines_after_op();
            let rhs = self.binary(p + 1)?;
            let span = lhs.span.join(rhs.span);
            lhs = Expr { kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), span };
        }
        Ok(lhs)
    }

    fn skip_newlines_after_op(&mut self) {
        while self.toks[self.pos].tok == Tok::Newline {
            self.pos += 1;
        }
    }

    fn unary(&mut self) -> KResult<Expr> {
        let sp = self.span();
        match self.peek() {
            Tok::Minus => {
                self.next();
                let e = self.unary()?;
                let span = sp.join(e.span);
                Ok(Expr { kind: ExprKind::Neg(Box::new(e)), span })
            }
            Tok::Plus => {
                self.next();
                self.unary()
            }
            Tok::Bang => {
                self.next();
                let e = self.unary()?;
                let span = sp.join(e.span);
                Ok(Expr { kind: ExprKind::Not(Box::new(e)), span })
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> KResult<Expr> {
        let base = self.postfix()?;
        if self.eat(&Tok::Caret) {
            self.skip_newlines_after_op();
            let exp = self.unary()?; // right assoc, allows 2^-3
            let span = base.span.join(exp.span);
            return Ok(Expr { kind: ExprKind::Binary(BinOp::Pow, Box::new(base), Box::new(exp)), span });
        }
        Ok(base)
    }

    fn postfix(&mut self) -> KResult<Expr> {
        let mut e = self.primary()?;
        loop {
            // postfix operators must be on the same line
            match self.toks[self.pos].tok {
                Tok::LParen => {
                    self.next();
                    self.nl_insignificant.push(true);
                    let mut args = Vec::new();
                    if !self.eat(&Tok::RParen) {
                        loop {
                            let name = match (self.peek().clone(), self.toks.get(self.pos + 1).map(|t| t.tok.clone())) {
                                (Tok::Ident(n), Some(Tok::Assign)) => {
                                    self.next();
                                    self.next();
                                    Some(n)
                                }
                                _ => None,
                            };
                            let value = self.expr()?;
                            args.push(Arg { name, value });
                            if self.eat(&Tok::Comma) {
                                if self.peek() == &Tok::RParen {
                                    self.next();
                                    break;
                                }
                                continue;
                            }
                            self.expect(&Tok::RParen, "')' or ','")?;
                            break;
                        }
                    }
                    self.nl_insignificant.pop();
                    let span = e.span.join(self.prev_span());
                    // with_precision(n) { block }
                    if let ExprKind::Ident(name) = &e.kind {
                        if name == "with_precision" && self.toks[self.pos].tok == Tok::LBrace {
                            if args.len() != 1 || args[0].name.is_some() {
                                return Err(perr(span, "with_precision takes exactly one argument: the number of decimal digits"));
                            }
                            let body = self.block()?;
                            let span = span.join(body.span);
                            e = Expr { kind: ExprKind::WithPrecision(Box::new(args.remove(0).value), Box::new(body)), span };
                            continue;
                        }
                        if name == "hold" && args.len() == 1 && args[0].name.is_none() {
                            e = Expr { kind: ExprKind::Hold(Box::new(args.remove(0).value)), span };
                            continue;
                        }
                    }
                    e = Expr { kind: ExprKind::Call(Box::new(e), args), span };
                }
                Tok::LBrack => {
                    self.next();
                    self.nl_insignificant.push(true);
                    let idx = self.expr()?;
                    self.nl_insignificant.pop();
                    let end = self.expect(&Tok::RBrack, "']'")?;
                    let span = e.span.join(end);
                    e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(idx)), span };
                }
                Tok::Dot => {
                    self.next();
                    let name = self.ident("a field name")?;
                    let span = e.span.join(self.prev_span());
                    e = Expr { kind: ExprKind::Field(Box::new(e), name), span };
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn primary(&mut self) -> KResult<Expr> {
        let sp = self.span();
        let t = self.next();
        let kind = match t.tok {
            Tok::Number(s) => ExprKind::Number(s),
            Tok::Str(s) => ExprKind::Str(s),
            Tok::True => ExprKind::Bool(true),
            Tok::False => ExprKind::Bool(false),
            Tok::Null => ExprKind::Null,
            Tok::Ident(s) => ExprKind::Ident(s),
            Tok::LParen => {
                self.nl_insignificant.push(true);
                let e = self.expr()?;
                self.nl_insignificant.pop();
                let end = self.expect(&Tok::RParen, "')'")?;
                return Ok(Expr { kind: e.kind, span: sp.join(end) });
            }
            Tok::LBrack => {
                self.nl_insignificant.push(true);
                let mut items = Vec::new();
                if !self.eat(&Tok::RBrack) {
                    loop {
                        items.push(self.expr()?);
                        if self.eat(&Tok::Comma) {
                            if self.eat(&Tok::RBrack) {
                                break;
                            }
                            continue;
                        }
                        self.expect(&Tok::RBrack, "']' or ','")?;
                        break;
                    }
                }
                self.nl_insignificant.pop();
                ExprKind::List(items)
            }
            Tok::LBrace => {
                self.pos -= 1;
                return self.block();
            }
            Tok::Fn => {
                let params = self.params()?;
                let body = self.fn_body()?;
                ExprKind::Lambda(params, Box::new(body))
            }
            Tok::If => {
                let cond = self.expr()?;
                let then = self.block()?;
                // allow `else` on the next line after a closing brace
                let save = self.pos;
                while self.toks[self.pos].tok == Tok::Newline {
                    self.pos += 1;
                }
                let els = if self.toks[self.pos].tok == Tok::Else {
                    self.pos += 1;
                    if self.peek() == &Tok::If {
                        Some(Box::new(self.primary()?))
                    } else {
                        Some(Box::new(self.block()?))
                    }
                } else {
                    self.pos = save;
                    None
                };
                ExprKind::If(Box::new(cond), Box::new(then), els)
            }
            Tok::Eof => return Err(perr(sp, "unexpected end of input").with_hint("complete the expression")),
            other => return Err(perr(sp, format!("unexpected {other:?}"))),
        };
        Ok(Expr { kind, span: sp.join(self.prev_span()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(s: &str) -> String {
        let p = parse(s).unwrap();
        match &p.stmts[0].kind {
            StmtKind::Expr(e) => e.to_source(),
            _ => panic!(),
        }
    }

    #[test]
    fn precedence() {
        assert_eq!(src("1 + 2 * 3"), "1 + 2*3");
        assert_eq!(src("(1 + 2) * 3"), "(1 + 2)*3");
        assert_eq!(src("-2^2"), "-2^2");
        assert_eq!(src("2^3^2"), "2^3^2");
        assert_eq!(src("a .* b + c"), "a .* b + c");
    }

    #[test]
    fn multiline_and_blocks() {
        let p = parse("let H = [[1, 2],\n [3, 4]]\nlet x = 1 +\n 2\nwith_precision(100) {\n let a = 1\n a\n}").unwrap();
        assert_eq!(p.stmts.len(), 3);
    }

    #[test]
    fn errors_have_spans() {
        let e = parse("let x = (1 + 2").unwrap_err();
        assert!(e.span.is_some());
        let e = parse("1 + * 2").unwrap_err();
        assert_eq!(e.span.unwrap().start, 4);
    }

    #[test]
    fn kwargs_and_fields() {
        let s = src("scatter([0, 1], E, y_offset = e0, y_label = \"E − 1\")");
        assert!(s.contains("y_offset = e0"));
        assert_eq!(src("sort(eigh(H).values)[1]"), "sort(eigh(H).values)[1]");
    }
}
