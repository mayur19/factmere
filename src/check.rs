//! Program checking: declarations, arity and column types, range
//! restriction, stratification, and compilation of variables to slots.
//! See docs/SPEC.md §3.

use std::collections::{HashMap, HashSet};

use crate::db::Tuple;
use crate::error::{not_implemented, Error, Result};
use crate::syntax::{self, Atom, CmpOp, ColType, Literal, Program, Term};

/// String interning for `sym` columns.
#[derive(Debug, Clone, Default)]
pub struct Symbols {
    ids: HashMap<String, u64>,
    names: Vec<String>,
}

impl Symbols {
    pub fn intern(&mut self, s: &str) -> u64 {
        if let Some(&id) = self.ids.get(s) {
            return id;
        }
        let id = self.names.len() as u64;
        self.names.push(s.to_string());
        self.ids.insert(s.to_string(), id);
        id
    }

    pub fn lookup(&self, s: &str) -> Option<u64> {
        self.ids.get(s).copied()
    }

    pub fn name(&self, id: u64) -> Option<&str> {
        self.names.get(id as usize).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct RelInfo {
    pub name: String,
    pub cols: Vec<ColType>,
    pub is_input: bool,
    pub is_output: bool,
    pub line: usize,
}

impl RelInfo {
    pub fn arity(&self) -> usize {
        self.cols.len()
    }
}

/// A term after compilation: variables become numbered slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Var(usize),
    Const(u64),
    Wild,
}

#[derive(Debug, Clone)]
pub struct CAtom {
    pub rel: usize,
    pub args: Vec<Slot>,
}

#[derive(Debug, Clone)]
pub enum CLit {
    Pos(CAtom),
    Neg(CAtom),
    Cmp(Slot, CmpOp, Slot),
}

#[derive(Debug, Clone)]
pub struct CRule {
    pub head: CAtom,
    pub body: Vec<CLit>,
    pub var_names: Vec<String>,
    pub line: usize,
}

/// A group of mutually recursive relations, evaluated together.
#[derive(Debug, Clone)]
pub struct Stratum {
    pub rels: Vec<usize>,
    pub rules: Vec<usize>,
    pub recursive: bool,
}

#[derive(Debug, Clone)]
pub struct CheckedProgram {
    pub rels: Vec<RelInfo>,
    pub rel_index: HashMap<String, usize>,
    pub rules: Vec<CRule>,
    pub facts: Vec<(usize, Tuple)>,
    /// Strata in evaluation order (dependencies first).
    pub strata: Vec<Stratum>,
    pub symbols: Symbols,
}

impl CheckedProgram {
    pub fn rel(&self, name: &str) -> Option<&RelInfo> {
        self.rel_index.get(name).map(|&i| &self.rels[i])
    }

    pub fn outputs(&self) -> impl Iterator<Item = &RelInfo> {
        self.rels.iter().filter(|r| r.is_output)
    }

    pub fn inputs(&self) -> impl Iterator<Item = &RelInfo> {
        self.rels.iter().filter(|r| r.is_input)
    }
}

pub fn parse_and_check(src: &str) -> Result<CheckedProgram> {
    check(&syntax::parse(src)?)
}

fn err<T>(line: usize, msg: impl Into<String>) -> Result<T> {
    Err(Error::Check { line, msg: msg.into() })
}

pub fn check(p: &Program) -> Result<CheckedProgram> {
    let mut rels = Vec::new();
    let mut rel_index = HashMap::new();
    for d in &p.decls {
        if rel_index.contains_key(&d.name) {
            return err(d.line, format!("relation '{}' declared twice", d.name));
        }
        rel_index.insert(d.name.clone(), rels.len());
        rels.push(RelInfo {
            name: d.name.clone(),
            cols: d.cols.iter().map(|c| c.1).collect(),
            is_input: false,
            is_output: false,
            line: d.line,
        });
    }
    for (name, line) in &p.inputs {
        let &i = rel_index.get(name).ok_or_else(|| Error::Check { line: *line, msg: format!("input '{name}' is not declared") })?;
        rels[i].is_input = true;
    }
    for (name, line) in &p.outputs {
        let &i = rel_index.get(name).ok_or_else(|| Error::Check { line: *line, msg: format!("output '{name}' is not declared") })?;
        rels[i].is_output = true;
    }

    let mut symbols = Symbols::default();
    let mut facts = Vec::new();
    for f in &p.facts {
        let ri = lookup_atom(&rel_index, &rels, f)?;
        let mut vals = Vec::with_capacity(f.args.len());
        for (k, t) in f.args.iter().enumerate() {
            vals.push(constant(t, rels[ri].cols[k], &mut symbols, f.line)?);
        }
        facts.push((ri, vals.into_boxed_slice()));
    }

    let mut rules = Vec::new();
    for r in &p.rules {
        rules.push(compile_rule(r, &rel_index, &rels, &mut symbols)?);
    }
    let strata = stratify(&rels, &rules)?;
    Ok(CheckedProgram { rels, rel_index, rules, facts, strata, symbols })
}

fn lookup_atom(idx: &HashMap<String, usize>, rels: &[RelInfo], a: &Atom) -> Result<usize> {
    let &i = idx.get(&a.rel).ok_or_else(|| Error::Check { line: a.line, msg: format!("relation '{}' is not declared", a.rel) })?;
    if rels[i].arity() != a.args.len() {
        return err(a.line, format!("'{}' has {} columns but is used with {}", a.rel, rels[i].arity(), a.args.len()));
    }
    Ok(i)
}

fn constant(t: &Term, ty: ColType, symbols: &mut Symbols, line: usize) -> Result<u64> {
    match (t, ty) {
        (Term::Int(n), ColType::U64) => Ok(*n),
        (Term::Str(s), ColType::Sym) => Ok(symbols.intern(s)),
        (Term::Int(_), ColType::Sym) => err(line, "integer used in a sym column"),
        (Term::Str(_), ColType::U64) => err(line, "string used in a u64 column"),
        _ => err(line, "facts must be ground"),
    }
}

struct RuleCompiler<'a> {
    rel_index: &'a HashMap<String, usize>,
    rels: &'a [RelInfo],
    symbols: &'a mut Symbols,
    vars: HashMap<String, usize>,
    var_types: HashMap<String, ColType>,
    names: Vec<String>,
    line: usize,
}

impl RuleCompiler<'_> {
    fn slot(&mut self, t: &Term, ty: Option<ColType>) -> Result<Slot> {
        Ok(match t {
            Term::Wild => Slot::Wild,
            Term::Int(n) => {
                if ty == Some(ColType::Sym) {
                    return err(self.line, "integer used in a sym column");
                }
                Slot::Const(*n)
            }
            Term::Str(s) => {
                if ty == Some(ColType::U64) {
                    return err(self.line, "string used in a u64 column");
                }
                Slot::Const(self.symbols.intern(s))
            }
            Term::Var(v) => {
                if let Some(ty) = ty {
                    match self.var_types.get(v) {
                        Some(&prev) if prev != ty => {
                            return err(self.line, format!("variable {v} is used in both u64 and sym columns"))
                        }
                        _ => {
                            self.var_types.insert(v.clone(), ty);
                        }
                    }
                }
                let next = self.names.len();
                let id = *self.vars.entry(v.clone()).or_insert(next);
                if id == next {
                    self.names.push(v.clone());
                }
                Slot::Var(id)
            }
        })
    }

    fn atom(&mut self, a: &Atom) -> Result<CAtom> {
        let rel = lookup_atom(self.rel_index, self.rels, a)?;
        let cols = self.rels[rel].cols.clone();
        let mut args = Vec::with_capacity(a.args.len());
        for (t, ty) in a.args.iter().zip(cols) {
            args.push(self.slot(t, Some(ty))?);
        }
        Ok(CAtom { rel, args })
    }
}

fn compile_rule(r: &syntax::Rule, idx: &HashMap<String, usize>, rels: &[RelInfo], symbols: &mut Symbols) -> Result<CRule> {
    let mut c = RuleCompiler {
        rel_index: idx,
        rels,
        symbols,
        vars: HashMap::new(),
        var_types: HashMap::new(),
        names: Vec::new(),
        line: r.line,
    };
    // Positive atoms first so that every variable's slot is introduced by a
    // binding occurrence; the original order is kept within each group.
    let mut bound: HashSet<String> = HashSet::new();
    for l in &r.body {
        if let Literal::Pos(a) = l {
            for t in &a.args {
                if let Term::Var(v) = t {
                    bound.insert(v.clone());
                }
            }
        }
    }
    let mut body = Vec::with_capacity(r.body.len());
    for l in &r.body {
        match l {
            Literal::Pos(a) => body.push(CLit::Pos(c.atom(a)?)),
            Literal::Neg(a) => {
                for t in &a.args {
                    if let Term::Var(v) = t {
                        if !bound.contains(v) {
                            return err(r.line, format!("variable {v} in a negated atom is not bound by a positive atom"));
                        }
                    }
                }
                body.push(CLit::Neg(c.atom(a)?));
            }
            Literal::Cmp(a, op, b) => {
                for t in [a, b] {
                    match t {
                        Term::Var(v) if !bound.contains(v) => {
                            return err(r.line, format!("variable {v} in a comparison is not bound by a positive atom"))
                        }
                        Term::Wild => return err(r.line, "'_' cannot appear in a comparison"),
                        _ => {}
                    }
                }
                let sa = c.slot(a, None)?;
                let sb = c.slot(b, None)?;
                body.push(CLit::Cmp(sa, *op, sb));
            }
            Literal::Agg(_) => return not_implemented("FM-801", "aggregate literals"),
        }
    }
    for t in &r.head.args {
        match t {
            Term::Wild => return err(r.line, "'_' cannot appear in a rule head"),
            Term::Var(v) if !bound.contains(v) => {
                return err(r.line, format!("head variable {v} is not bound by a positive body atom"))
            }
            _ => {}
        }
    }
    let head = c.atom(&r.head)?;
    if rels[head.rel].is_input {
        return err(r.line, format!("input relation '{}' cannot be derived by a rule", rels[head.rel].name));
    }
    Ok(CRule { head, body, var_names: c.names, line: r.line })
}

/// Groups relations into strongly connected components of the dependency
/// graph and orders them so every stratum only reads earlier strata or
/// itself. Negation inside a component is rejected.
fn stratify(rels: &[RelInfo], rules: &[CRule]) -> Result<Vec<Stratum>> {
    let n = rels.len();
    // deps[h] = relations that h reads (with a negation flag)
    let mut deps: Vec<Vec<(usize, bool)>> = vec![Vec::new(); n];
    for r in rules {
        for l in &r.body {
            match l {
                CLit::Pos(a) => deps[r.head.rel].push((a.rel, false)),
                CLit::Neg(a) => deps[r.head.rel].push((a.rel, true)),
                CLit::Cmp(..) => {}
            }
        }
    }
    let comp = components(n, &deps);
    for r in rules {
        for l in &r.body {
            if let CLit::Neg(a) = l {
                if comp[a.rel] == comp[r.head.rel] {
                    return err(
                        r.line,
                        format!(
                            "'{}' depends on the negation of '{}' through recursion; the program cannot be stratified",
                            rels[r.head.rel].name, rels[a.rel].name
                        ),
                    );
                }
            }
        }
    }
    // Components come out of `components` in dependency order (a component
    // is numbered after everything it reads), so sorting by id is enough.
    let ncomp = comp.iter().copied().max().map_or(0, |m| m + 1);
    let mut strata: Vec<Stratum> = (0..ncomp).map(|_| Stratum { rels: vec![], rules: vec![], recursive: false }).collect();
    for (rel, &c) in comp.iter().enumerate() {
        strata[c].rels.push(rel);
    }
    for (i, r) in rules.iter().enumerate() {
        let c = comp[r.head.rel];
        strata[c].rules.push(i);
        if r.body.iter().any(|l| matches!(l, CLit::Pos(a) | CLit::Neg(a) if comp[a.rel] == c)) {
            strata[c].recursive = true;
        }
    }
    Ok(strata.into_iter().filter(|s| !s.rules.is_empty()).collect())
}

/// Strongly connected components by depth-first search with a low-link
/// stack, written iteratively so deep dependency chains cannot overflow the
/// call stack. Returns a component id per node; ids are assigned in reverse
/// topological order of the condensed graph, which for "reads" edges means
/// dependencies get smaller ids.
fn components(n: usize, deps: &[Vec<(usize, bool)>]) -> Vec<usize> {
    let mut index: Vec<Option<usize>> = vec![None; n];
    let mut low = vec![0usize; n];
    let mut on = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut comp = vec![0usize; n];
    let (mut next, mut ncomp) = (0usize, 0usize);
    // (node, position in its edge list)
    let mut work: Vec<(usize, usize)> = Vec::new();
    for root in 0..n {
        if index[root].is_some() {
            continue;
        }
        work.push((root, 0));
        while let Some(&mut (v, ref mut k)) = work.last_mut() {
            if *k == 0 && index[v].is_none() {
                index[v] = Some(next);
                low[v] = next;
                next += 1;
                stack.push(v);
                on[v] = true;
            }
            if *k < deps[v].len() {
                let w = deps[v][*k].0;
                *k += 1;
                match index[w] {
                    None => work.push((w, 0)),
                    Some(iw) if on[w] => low[v] = low[v].min(iw),
                    _ => {}
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[v]);
            }
            if Some(low[v]) == index[v] {
                loop {
                    let w = stack.pop().expect("stack holds v");
                    on[w] = false;
                    comp[w] = ncomp;
                    if w == v {
                        break;
                    }
                }
                ncomp += 1;
            }
        }
    }
    comp
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = ".decl edge(a: u64, b: u64)\n.decl node(a: u64)\n.decl reach(a: u64)\n.decl un(a: u64)\n.input edge, node\n.output reach, un\n";

    #[test]
    fn strata_follow_dependencies() {
        let p = parse_and_check(&format!(
            "{HEADER}un(X) :- node(X), !reach(X).\nreach(X) :- node(X), X < 2.\nreach(Y) :- reach(X), edge(X, Y)."
        ))
        .unwrap();
        let names: Vec<Vec<&str>> = p
            .strata
            .iter()
            .map(|s| s.rels.iter().map(|&r| p.rels[r].name.as_str()).collect())
            .collect();
        assert_eq!(names, vec![vec!["reach"], vec!["un"]]);
        assert!(p.strata[0].recursive);
        assert!(!p.strata[1].recursive);
    }

    #[test]
    fn rejects_unstratifiable_and_unsafe_programs() {
        let cases = [
            "reach(X) :- node(X), !reach(X).",
            "reach(X) :- edge(Y, Y).",
            "reach(X) :- node(Y), !edge(X, Y).",
            "reach(X) :- node(X), X < Z.",
            "edge(X, X) :- node(X).",
            "reach(X, Y) :- edge(X, Y).",
            "reach(X) :- nope(X).",
            "reach(\"a\") :- node(_).",
            "reach(_) :- node(_).",
        ];
        for c in cases {
            let r = parse_and_check(&format!("{HEADER}{c}"));
            assert!(matches!(r, Err(Error::Check { .. })), "{c}: {r:?}");
        }
    }

    #[test]
    fn interns_symbols_and_checks_types() {
        let p = parse_and_check(".decl name(id: u64, n: sym)\n.output name\nname(1, \"bolt\").\nname(2, \"nut\").\nname(3, \"bolt\").").unwrap();
        assert_eq!(p.symbols.len(), 2);
        assert_eq!(p.facts[2].1[1], p.symbols.lookup("bolt").unwrap());
        assert!(parse_and_check(".decl a(x: u64, y: sym)\n.decl b(x: u64)\nb(X) :- a(_, X).").is_err());
    }

    #[test]
    fn deep_chains_and_cycles() {
        let mut src = String::from(".decl r0(a: u64)\n.input r0\n");
        for i in 1..=20_000 {
            src.push_str(&format!(".decl r{i}(a: u64)\nr{i}(X) :- r{}(X).\n", i - 1));
        }
        let p = parse_and_check(&src).unwrap();
        assert_eq!(p.strata.len(), 20_000);
        let c = parse_and_check(".decl a(x: u64)\n.decl b(x: u64)\n.decl c(x: u64)\n.input c\na(X) :- b(X).\nb(X) :- a(X).\nb(X) :- c(X).").unwrap();
        assert_eq!(c.strata.len(), 1);
        assert_eq!(c.strata[0].rels.len(), 2);
        assert!(c.strata[0].recursive);
    }

    #[test]
    fn aggregates_are_pending() {
        let r = parse_and_check(".decl a(x: u64)\n.decl n(c: u64)\nn(N) :- N = count : { a(_) }.");
        assert!(matches!(r, Err(Error::NotImplemented { task: "FM-801", .. })));
    }
}
