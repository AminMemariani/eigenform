//! Tokenizer. Offsets are UTF-16 code units so spans line up with the editor.

use crate::error::{DiagKind, Diagnostic, KResult, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Number(String),
    Str(String),
    Ident(String),
    Let,
    Fn,
    If,
    Else,
    For,
    In,
    While,
    Return,
    True,
    False,
    Null,
    LParen,
    RParen,
    LBrack,
    RBrack,
    LBrace,
    RBrace,
    Comma,
    Dot,
    Semi,
    Newline,
    Assign,
    Arrow, // =>
    Plus,
    Minus,
    Star,
    DotStar,
    Slash,
    DotSlash,
    Caret,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

pub fn lex(src: &str) -> KResult<Vec<Token>> {
    let chars: Vec<char> = src.chars().collect();
    // utf16 offset of each char index
    let mut offs = Vec::with_capacity(chars.len() + 1);
    let mut o = 0;
    for c in &chars {
        offs.push(o);
        o += c.len_utf16();
    }
    offs.push(o);

    let mut out = Vec::new();
    let mut i = 0;
    let n = chars.len();
    let err = |a: usize, b: usize, msg: &str| {
        Diagnostic::new(DiagKind::Parse, msg).with_span(Span::new(offs[a], offs[b.min(n)]))
    };
    while i < n {
        let c = chars[i];
        let start = i;
        let push = |out: &mut Vec<Token>, t: Tok, s: usize, e: usize| {
            out.push(Token { tok: t, span: Span::new(offs[s], offs[e]) })
        };
        match c {
            ' ' | '\t' | '\r' => i += 1,
            '\n' => {
                push(&mut out, Tok::Newline, i, i + 1);
                i += 1;
            }
            '#' => {
                while i < n && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if i + 1 < n && chars[i + 1] == '/' => {
                while i < n && chars[i] != '\n' {
                    i += 1;
                }
            }
            '0'..='9' => {
                while i < n && (chars[i].is_ascii_digit() || chars[i] == '_') {
                    i += 1;
                }
                // fractional part: a '.' followed by a digit (so `1.field` / `.*` are not eaten)
                if i + 1 < n && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                    i += 1;
                    while i < n && (chars[i].is_ascii_digit() || chars[i] == '_') {
                        i += 1;
                    }
                } else if i < n && chars[i] == '.' && !(i + 1 < n && (chars[i + 1].is_alphabetic() || matches!(chars[i + 1], '*' | '/'))) {
                    // trailing dot like `1.` is a decimal literal
                    i += 1;
                }
                if i < n && (chars[i] == 'e' || chars[i] == 'E') {
                    let mut j = i + 1;
                    if j < n && (chars[j] == '+' || chars[j] == '-') {
                        j += 1;
                    }
                    if j < n && chars[j].is_ascii_digit() {
                        while j < n && chars[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                    }
                }
                let text: String = chars[start..i].iter().filter(|c| **c != '_').collect();
                push(&mut out, Tok::Number(text), start, i);
            }
            '"' => {
                i += 1;
                let mut s = String::new();
                loop {
                    if i >= n {
                        return Err(err(start, i, "unterminated string literal").with_hint("add a closing \""));
                    }
                    match chars[i] {
                        '"' => {
                            i += 1;
                            break;
                        }
                        '\\' if i + 1 < n => {
                            s.push(match chars[i + 1] {
                                'n' => '\n',
                                't' => '\t',
                                other => other,
                            });
                            i += 2;
                        }
                        ch => {
                            s.push(ch);
                            i += 1;
                        }
                    }
                }
                push(&mut out, Tok::Str(s), start, i);
            }
            c if c.is_alphabetic() || c == '_' => {
                while i < n && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let t = match word.as_str() {
                    "let" => Tok::Let,
                    "fn" => Tok::Fn,
                    "if" => Tok::If,
                    "else" => Tok::Else,
                    "for" => Tok::For,
                    "in" => Tok::In,
                    "while" => Tok::While,
                    "return" => Tok::Return,
                    "true" => Tok::True,
                    "false" => Tok::False,
                    "null" => Tok::Null,
                    _ => Tok::Ident(word),
                };
                push(&mut out, t, start, i);
            }
            _ => {
                let two = if i + 1 < n { Some(chars[i + 1]) } else { None };
                let (t, len) = match (c, two) {
                    ('=', Some('>')) => (Tok::Arrow, 2),
                    ('=', Some('=')) => (Tok::EqEq, 2),
                    ('!', Some('=')) => (Tok::Ne, 2),
                    ('<', Some('=')) => (Tok::Le, 2),
                    ('>', Some('=')) => (Tok::Ge, 2),
                    ('&', Some('&')) => (Tok::AndAnd, 2),
                    ('|', Some('|')) => (Tok::OrOr, 2),
                    ('.', Some('*')) => (Tok::DotStar, 2),
                    ('.', Some('/')) => (Tok::DotSlash, 2),
                    ('=', _) => (Tok::Assign, 1),
                    ('!', _) => (Tok::Bang, 1),
                    ('<', _) => (Tok::Lt, 1),
                    ('>', _) => (Tok::Gt, 1),
                    ('(', _) => (Tok::LParen, 1),
                    (')', _) => (Tok::RParen, 1),
                    ('[', _) => (Tok::LBrack, 1),
                    (']', _) => (Tok::RBrack, 1),
                    ('{', _) => (Tok::LBrace, 1),
                    ('}', _) => (Tok::RBrace, 1),
                    (',', _) => (Tok::Comma, 1),
                    ('.', _) => (Tok::Dot, 1),
                    (';', _) => (Tok::Semi, 1),
                    ('+', _) => (Tok::Plus, 1),
                    ('-', _) | ('−', _) => (Tok::Minus, 1),
                    ('*', _) | ('·', _) => (Tok::Star, 1),
                    ('/', _) => (Tok::Slash, 1),
                    ('^', _) => (Tok::Caret, 1),
                    _ => {
                        return Err(err(i, i + 1, &format!("unexpected character '{c}'")));
                    }
                };
                push(&mut out, t, i, i + len);
                i += len;
            }
        }
    }
    out.push(Token { tok: Tok::Eof, span: Span::new(offs[n], offs[n]) });
    Ok(out)
}
