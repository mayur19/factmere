//! Hand-checked fixtures. Each `NAME.fm` holds a program whose facts for
//! `.input` relations are the initial input; `NAME.expect` lists the full
//! contents of every output relation after the load and after each step:
//!
//! ```text
//! @initial
//! reach(1)
//! @step +edge(2, 3) -edge(1, 2)
//! reach(1)
//! ```
//!
//! One checkpoint per block. See docs/TESTING.md §4.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::check::{check, CheckedProgram};
use crate::db::{Batch, Change, Database, Tuple};
use crate::error::{Error, Result};
use crate::json::Json;
use crate::syntax::{self, Term};

use super::make_evaluator;

#[derive(Debug, Clone)]
pub struct FixtureResult {
    pub name: String,
    pub block: String,
    pub pass: bool,
    pub detail: String,
}

struct Block {
    label: String,
    changes: Vec<(bool, String)>,
    facts: Vec<String>,
}

pub fn run_dir(dir: &Path, evaluator: &str) -> Result<Vec<FixtureResult>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".fm").map(str::to_string))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let src = std::fs::read_to_string(dir.join(format!("{name}.fm")))?;
        let exp = std::fs::read_to_string(dir.join(format!("{name}.expect")))
            .map_err(|e| Error::Io(format!("{name}.expect: {e}")))?;
        out.extend(run_one(&name, &src, &exp, evaluator)?);
    }
    Ok(out)
}

pub fn run_one(name: &str, src: &str, expect: &str, evaluator: &str) -> Result<Vec<FixtureResult>> {
    let blocks = parse_expect(expect).map_err(|e| Error::Usage(format!("{name}.expect: {e}")))?;
    let mut program = check(&syntax::parse(src)?)?;
    let edb = split_input_facts(&mut program);
    let outputs: Vec<String> = program.outputs().map(|r| r.name.clone()).collect();
    let mut results = Vec::new();
    let fail_from = |from: usize, why: &str, results: &mut Vec<FixtureResult>| {
        for b in &blocks[from..] {
            results.push(FixtureResult { name: name.into(), block: b.label.clone(), pass: false, detail: why.into() });
        }
    };
    let mut ev = make_evaluator(evaluator, 1)?;
    if let Err(e) = ev.load(&program, &edb) {
        fail_from(0, &e.to_string(), &mut results);
        return Ok(results);
    }
    for (k, block) in blocks.iter().enumerate() {
        if !block.changes.is_empty() {
            let batch = to_batch(&block.changes, &mut program)?;
            if let Err(e) = ev.apply(&batch) {
                fail_from(k, &e.to_string(), &mut results);
                return Ok(results);
            }
        }
        let mut want: BTreeMap<String, BTreeSet<Tuple>> = outputs.iter().map(|o| (o.clone(), BTreeSet::new())).collect();
        for f in &block.facts {
            let (rel, t) = ground(f, &mut program)?;
            match want.get_mut(&rel) {
                Some(set) => {
                    set.insert(t);
                }
                None => return Err(Error::Usage(format!("{name}.expect: '{rel}' is not an output relation"))),
            }
        }
        let mut detail = String::new();
        for (rel, set) in &want {
            let w: Vec<Tuple> = set.iter().cloned().collect();
            match ev.relation(rel) {
                Ok(g) if g == w => {}
                Ok(g) => {
                    detail = super::describe_diff(rel, &g, &w);
                    break;
                }
                Err(e) => {
                    detail = e.to_string();
                    break;
                }
            }
        }
        results.push(FixtureResult { name: name.into(), block: block.label.clone(), pass: detail.is_empty(), detail });
    }
    Ok(results)
}

/// Facts written in the program for `.input` relations become the initial
/// input database, so steps can delete them.
fn split_input_facts(p: &mut CheckedProgram) -> Database {
    let mut db = Database::new();
    let facts = std::mem::take(&mut p.facts);
    for (rel, t) in facts {
        let info = &p.rels[rel];
        if info.is_input {
            db.rel_mut(&info.name, info.arity()).insert(t);
        } else {
            p.facts.push((rel, t));
        }
    }
    db
}

fn parse_expect(src: &str) -> std::result::Result<Vec<Block>, String> {
    let mut blocks: Vec<Block> = Vec::new();
    for (n, raw) in src.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(rest) = line.strip_prefix('@') {
            let (kind, args) = rest.split_once(' ').unwrap_or((rest, ""));
            let mut changes = Vec::new();
            match kind {
                "initial" if blocks.is_empty() => {}
                "step" if !blocks.is_empty() => {
                    for c in split_changes(args) {
                        let insert = match c.chars().next() {
                            Some('+') => true,
                            Some('-') => false,
                            _ => return Err(format!("line {}: change must start with + or -: {c}", n + 1)),
                        };
                        changes.push((insert, c[1..].to_string()));
                    }
                    if changes.is_empty() {
                        return Err(format!("line {}: @step without changes", n + 1));
                    }
                }
                _ => return Err(format!("line {}: expected @initial first, then @step blocks", n + 1)),
            }
            blocks.push(Block { label: line.to_string(), changes, facts: Vec::new() });
        } else {
            match blocks.last_mut() {
                Some(b) => b.facts.push(line.to_string()),
                None => return Err(format!("line {}: fact before @initial", n + 1)),
            }
        }
    }
    if blocks.is_empty() {
        return Err("no @initial block".into());
    }
    Ok(blocks)
}

/// Splits `+a(1, 2) -b("x y")` on top-level whitespace.
fn split_changes(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut depth, mut in_str) = (String::new(), 0i32, false);
    for c in s.chars() {
        match c {
            '"' => in_str = !in_str,
            '(' if !in_str => depth += 1,
            ')' if !in_str => depth -= 1,
            c if c.is_whitespace() && depth == 0 && !in_str => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn ground(fact: &str, p: &mut CheckedProgram) -> Result<(String, Tuple)> {
    let parsed = syntax::parse(&format!("{fact}."))?;
    let atom = parsed.facts.first().ok_or_else(|| Error::Usage(format!("not a ground fact: {fact}")))?;
    let info = p.rel(&atom.rel).ok_or_else(|| Error::Usage(format!("unknown relation in fixture: {}", atom.rel)))?;
    if info.arity() != atom.args.len() {
        return Err(Error::Usage(format!("wrong arity in fixture fact: {fact}")));
    }
    let mut vals = Vec::new();
    for t in &atom.args {
        vals.push(match t {
            Term::Int(n) => *n,
            Term::Str(s) => p.symbols.intern(s),
            _ => return Err(Error::Usage(format!("not a ground fact: {fact}"))),
        });
    }
    Ok((atom.rel.clone(), vals.into_boxed_slice()))
}

fn to_batch(changes: &[(bool, String)], p: &mut CheckedProgram) -> Result<Batch> {
    let mut out = Vec::new();
    for (insert, f) in changes {
        let (rel, tuple) = ground(f, p)?;
        out.push(Change { rel, tuple, insert: *insert });
    }
    Ok(Batch { changes: out })
}

pub fn to_json(results: &[FixtureResult], evaluator: &str) -> Json {
    let passed = results.iter().filter(|r| r.pass).count();
    let failures: Vec<Json> = results
        .iter()
        .filter(|r| !r.pass)
        .map(|r| {
            Json::obj(vec![
                ("fixture", Json::str(r.name.clone())),
                ("block", Json::str(r.block.clone())),
                ("detail", Json::str(r.detail.clone())),
            ])
        })
        .collect();
    Json::obj(vec![
        ("runner", Json::str("fixtures")),
        ("evaluator", Json::str(evaluator)),
        ("passed", Json::Num(passed as f64)),
        ("total", Json::Num(results.len() as f64)),
        ("failures", Json::Arr(failures)),
    ])
}
