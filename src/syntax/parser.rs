//! Recursive-descent parser. Grammar in docs/SPEC.md §2.1.

use super::ast::*;
use super::lexer::{lex, Tok, Token};
use crate::error::{Error, Result};

pub fn parse(src: &str) -> Result<Program> {
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0 };
    p.program()
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        let i = (self.pos + n).min(self.toks.len() - 1);
        &self.toks[i].tok
    }

    fn here(&self) -> (usize, usize) {
        let t = &self.toks[self.pos];
        (t.line, t.col)
    }

    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].tok.clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn fail<T>(&self, msg: impl Into<String>) -> Result<T> {
        let (line, col) = self.here();
        Err(Error::Syntax { line, col, msg: msg.into() })
    }

    fn expect(&mut self, want: Tok, what: &str) -> Result<()> {
        if *self.peek() == want {
            self.bump();
            Ok(())
        } else {
            self.fail(format!("expected {what}, found {:?}", self.peek()))
        }
    }

    fn ident(&mut self, what: &str) -> Result<String> {
        match self.peek().clone() {
            Tok::Ident(s) => {
                self.bump();
                Ok(s)
            }
            other => self.fail(format!("expected {what}, found {other:?}")),
        }
    }

    fn program(&mut self) -> Result<Program> {
        let mut prog = Program::default();
        while *self.peek() != Tok::Eof {
            match self.peek().clone() {
                Tok::Directive(d) => self.directive(&d, &mut prog)?,
                _ => {
                    let rule = self.rule()?;
                    let ground = rule.head.args.iter().all(|t| matches!(t, Term::Int(_) | Term::Str(_)));
                    if rule.body.is_empty() && ground {
                        prog.facts.push(rule.head);
                    } else {
                        prog.rules.push(rule);
                    }
                }
            }
        }
        Ok(prog)
    }

    fn directive(&mut self, d: &str, prog: &mut Program) -> Result<()> {
        let (line, _) = self.here();
        self.bump();
        match d {
            "decl" => {
                let name = self.ident("relation name")?;
                self.expect(Tok::LParen, "'('")?;
                let mut cols = Vec::new();
                if *self.peek() != Tok::RParen {
                    loop {
                        let col = self.ident("column name")?;
                        self.expect(Tok::Colon, "':'")?;
                        let ty = match self.ident("column type")?.as_str() {
                            "u64" => ColType::U64,
                            "sym" => ColType::Sym,
                            other => return self.fail(format!("unknown column type '{other}' (use u64 or sym)")),
                        };
                        cols.push((col, ty));
                        if *self.peek() == Tok::Comma {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(Tok::RParen, "')'")?;
                prog.decls.push(Decl { name, cols, line });
            }
            "input" | "output" => loop {
                let name = self.ident("relation name")?;
                if d == "input" {
                    prog.inputs.push((name, line));
                } else {
                    prog.outputs.push((name, line));
                }
                if *self.peek() == Tok::Comma {
                    self.bump();
                } else {
                    break;
                }
            },
            other => return self.fail(format!("unknown directive '.{other}'")),
        }
        Ok(())
    }

    fn rule(&mut self) -> Result<Rule> {
        let (line, _) = self.here();
        let head = self.atom()?;
        let mut body = Vec::new();
        if *self.peek() == Tok::If {
            self.bump();
            loop {
                body.push(self.literal()?);
                if *self.peek() == Tok::Comma {
                    self.bump();
                } else {
                    break;
                }
            }
        }
        self.expect(Tok::Dot, "'.' at end of rule")?;
        Ok(Rule { head, body, line })
    }

    fn atom(&mut self) -> Result<Atom> {
        let (line, _) = self.here();
        let rel = self.ident("relation name")?;
        self.expect(Tok::LParen, "'('")?;
        let mut args = Vec::new();
        if *self.peek() != Tok::RParen {
            loop {
                args.push(self.term()?);
                if *self.peek() == Tok::Comma {
                    self.bump();
                } else {
                    break;
                }
            }
        }
        self.expect(Tok::RParen, "')'")?;
        Ok(Atom { rel, args, line })
    }

    fn term(&mut self) -> Result<Term> {
        match self.peek().clone() {
            Tok::Var(v) => {
                self.bump();
                Ok(Term::Var(v))
            }
            Tok::Wild => {
                self.bump();
                Ok(Term::Wild)
            }
            Tok::Int(n) => {
                self.bump();
                Ok(Term::Int(n))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Term::Str(s))
            }
            other => self.fail(format!("expected a term, found {other:?}")),
        }
    }

    fn literal(&mut self) -> Result<Literal> {
        match self.peek().clone() {
            Tok::Bang => {
                self.bump();
                Ok(Literal::Neg(self.atom()?))
            }
            Tok::Ident(_) => Ok(Literal::Pos(self.atom()?)),
            Tok::Var(v) if *self.peek_at(1) == Tok::Cmp("=") && matches!(self.peek_at(2), Tok::Ident(_)) => {
                self.bump();
                self.bump();
                self.aggregate(v)
            }
            _ => {
                let a = self.term()?;
                let op = match self.bump() {
                    Tok::Cmp("=") => CmpOp::Eq,
                    Tok::Cmp("!=") => CmpOp::Ne,
                    Tok::Cmp("<") => CmpOp::Lt,
                    Tok::Cmp("<=") => CmpOp::Le,
                    Tok::Cmp(">") => CmpOp::Gt,
                    Tok::Cmp(">=") => CmpOp::Ge,
                    other => return self.fail(format!("expected a comparison, found {other:?}")),
                };
                let b = self.term()?;
                Ok(Literal::Cmp(a, op, b))
            }
        }
    }

    fn aggregate(&mut self, result: String) -> Result<Literal> {
        let func = match self.ident("aggregate")?.as_str() {
            "count" => AggFunc::Count,
            "sum" => AggFunc::Sum,
            "min" => AggFunc::Min,
            "max" => AggFunc::Max,
            other => return self.fail(format!("unknown aggregate '{other}'")),
        };
        let over = match self.peek().clone() {
            Tok::Var(v) => {
                self.bump();
                Some(v)
            }
            _ => None,
        };
        self.expect(Tok::Colon, "':'")?;
        self.expect(Tok::LBrace, "'{'")?;
        let mut body = Vec::new();
        loop {
            body.push(self.atom()?);
            if *self.peek() == Tok::Comma {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Tok::RBrace, "'}'")?;
        Ok(Literal::Agg(Aggregate { result, func, over, body }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACH: &str = r#"
        .decl edge(src: u64, dst: u64)
        .decl source(n: u64)
        .decl reach(n: u64)
        .input edge, source
        .output reach
        source(1).
        reach(X) :- source(X).
        reach(Y) :- reach(X), edge(X, Y), X != Y.
    "#;

    #[test]
    fn parses_program() {
        let p = parse(REACH).unwrap();
        assert_eq!(p.decls.len(), 3);
        assert_eq!(p.inputs.iter().map(|i| i.0.as_str()).collect::<Vec<_>>(), ["edge", "source"]);
        assert_eq!(p.outputs.len(), 1);
        assert_eq!(p.facts.len(), 1);
        assert_eq!(p.rules.len(), 2);
        assert_eq!(p.rules[1].body.len(), 3);
        assert!(matches!(p.rules[1].body[2], Literal::Cmp(_, CmpOp::Ne, _)));
    }

    #[test]
    fn parses_negation_and_aggregate() {
        let p = parse("leaf(P) :- part(P), !has_child(P).\nn(T, N) :- top(T), N = count : { uses(T, _) }.").unwrap();
        assert!(matches!(p.rules[0].body[1], Literal::Neg(_)));
        match &p.rules[1].body[1] {
            Literal::Agg(a) => {
                assert_eq!(a.func, AggFunc::Count);
                assert_eq!(a.result, "N");
                assert_eq!(a.body.len(), 1);
            }
            other => panic!("expected aggregate, got {other:?}"),
        }
    }

    #[test]
    fn rejects_bad_input() {
        for bad in ["a(X) :- b(X)", "a(X) :- .", ".decl a(x: float)", "a(X) :- b(X) c(X).", ".nope a"] {
            assert!(matches!(parse(bad), Err(Error::Syntax { .. })), "{bad}");
        }
    }
}
