//! Tokeniser for the rule language.

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    /// lower-case identifier: relation names, types, aggregate names
    Ident(String),
    /// upper-case identifier: variables
    Var(String),
    /// `_`
    Wild,
    Int(u64),
    Str(String),
    /// `.decl`, `.input`, `.output`
    Directive(String),
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Dot,
    Colon,
    If,
    Bang,
    Cmp(&'static str),
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    pub col: usize,
}

pub fn lex(src: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let (mut i, mut line, mut col) = (0usize, 1usize, 1usize);
    let err = |line, col, msg: String| Error::Syntax { line, col, msg };
    while i < chars.len() {
        let c = chars[i];
        let (tl, tc) = (line, col);
        let adv = |n: usize, i: &mut usize, col: &mut usize| {
            *i += n;
            *col += n;
        };
        if c == '\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if c.is_whitespace() {
            adv(1, &mut i, &mut col);
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') || c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let push = |out: &mut Vec<Token>, tok| out.push(Token { tok, line: tl, col: tc });
        match c {
            '(' => { push(&mut out, Tok::LParen); adv(1, &mut i, &mut col); }
            ')' => { push(&mut out, Tok::RParen); adv(1, &mut i, &mut col); }
            '{' => { push(&mut out, Tok::LBrace); adv(1, &mut i, &mut col); }
            '}' => { push(&mut out, Tok::RBrace); adv(1, &mut i, &mut col); }
            ',' => { push(&mut out, Tok::Comma); adv(1, &mut i, &mut col); }
            ':' if chars.get(i + 1) == Some(&'-') => { push(&mut out, Tok::If); adv(2, &mut i, &mut col); }
            ':' => { push(&mut out, Tok::Colon); adv(1, &mut i, &mut col); }
            '!' if chars.get(i + 1) == Some(&'=') => { push(&mut out, Tok::Cmp("!=")); adv(2, &mut i, &mut col); }
            '!' => { push(&mut out, Tok::Bang); adv(1, &mut i, &mut col); }
            '=' => { push(&mut out, Tok::Cmp("=")); adv(1, &mut i, &mut col); }
            '<' | '>' => {
                let two = chars.get(i + 1) == Some(&'=');
                let op = match (c, two) {
                    ('<', true) => "<=",
                    ('<', false) => "<",
                    ('>', true) => ">=",
                    _ => ">",
                };
                push(&mut out, Tok::Cmp(op));
                adv(if two { 2 } else { 1 }, &mut i, &mut col);
            }
            '.' => {
                if chars.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic()) {
                    let start = i + 1;
                    let mut j = start;
                    while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                        j += 1;
                    }
                    let word: String = chars[start..j].iter().collect();
                    push(&mut out, Tok::Directive(word));
                    adv(j - i, &mut i, &mut col);
                } else {
                    push(&mut out, Tok::Dot);
                    adv(1, &mut i, &mut col);
                }
            }
            '"' => {
                let mut j = i + 1;
                let mut s = String::new();
                loop {
                    match chars.get(j) {
                        None | Some('\n') => return Err(err(tl, tc, "unterminated string".into())),
                        Some('"') => break,
                        Some('\\') => {
                            match chars.get(j + 1) {
                                Some('"') => s.push('"'),
                                Some('\\') => s.push('\\'),
                                Some('n') => s.push('\n'),
                                Some('t') => s.push('\t'),
                                other => return Err(err(tl, tc, format!("bad escape {other:?}"))),
                            }
                            j += 2;
                        }
                        Some(&ch) => {
                            s.push(ch);
                            j += 1;
                        }
                    }
                }
                push(&mut out, Tok::Str(s));
                adv(j + 1 - i, &mut i, &mut col);
            }
            d if d.is_ascii_digit() => {
                let mut j = i;
                let mut v: u64 = 0;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    let digit = chars[j] as u64 - '0' as u64;
                    v = v
                        .checked_mul(10)
                        .and_then(|v| v.checked_add(digit))
                        .ok_or_else(|| err(tl, tc, "integer does not fit in 64 bits".into()))?;
                    j += 1;
                }
                push(&mut out, Tok::Int(v));
                adv(j - i, &mut i, &mut col);
            }
            a if a.is_ascii_alphabetic() || a == '_' => {
                let mut j = i;
                while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                    j += 1;
                }
                let word: String = chars[i..j].iter().collect();
                let tok = if word == "_" {
                    Tok::Wild
                } else if word.starts_with(|ch: char| ch.is_ascii_uppercase() || ch == '_') {
                    Tok::Var(word)
                } else {
                    Tok::Ident(word)
                };
                push(&mut out, tok);
                adv(j - i, &mut i, &mut col);
            }
            other => return Err(err(tl, tc, format!("unexpected character {other:?}"))),
        }
    }
    out.push(Token { tok: Tok::Eof, line, col });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn lexes_rule() {
        assert_eq!(
            kinds("reach(Y) :- reach(X), edge(X, Y)."),
            vec![
                Tok::Ident("reach".into()), Tok::LParen, Tok::Var("Y".into()), Tok::RParen, Tok::If,
                Tok::Ident("reach".into()), Tok::LParen, Tok::Var("X".into()), Tok::RParen, Tok::Comma,
                Tok::Ident("edge".into()), Tok::LParen, Tok::Var("X".into()), Tok::Comma, Tok::Var("Y".into()),
                Tok::RParen, Tok::Dot, Tok::Eof
            ]
        );
    }

    #[test]
    fn lexes_directives_comparisons_and_comments() {
        assert_eq!(
            kinds(".decl a(x: u64) // trailing\n# whole line\nX != 3, Y <= 4, !b(_)"),
            vec![
                Tok::Directive("decl".into()), Tok::Ident("a".into()), Tok::LParen, Tok::Ident("x".into()),
                Tok::Colon, Tok::Ident("u64".into()), Tok::RParen, Tok::Var("X".into()), Tok::Cmp("!="),
                Tok::Int(3), Tok::Comma, Tok::Var("Y".into()), Tok::Cmp("<="), Tok::Int(4), Tok::Comma,
                Tok::Bang, Tok::Ident("b".into()), Tok::LParen, Tok::Wild, Tok::RParen, Tok::Eof
            ]
        );
    }

    #[test]
    fn reports_positions() {
        let e = lex("a(1).\n  b(\"x").unwrap_err();
        assert_eq!(e, Error::Syntax { line: 2, col: 5, msg: "unterminated string".into() });
        assert!(lex("a(99999999999999999999)").is_err());
    }
}
