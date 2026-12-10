//! The reference evaluator.
//!
//! Deliberately simple and slow: after every batch it throws away all
//! derived facts and recomputes the whole fixpoint, stratum by stratum,
//! re-running every rule against the full relations until nothing new
//! appears. No deltas, no clever join order, no incremental anything.
//! Its only job is to be obviously correct so the consistency runner can
//! use it as the answer key. Do not optimise it; build speed into
//! `engine` instead (see docs/TESTING.md §2).

use std::collections::{HashMap, HashSet};

use crate::check::{CAtom, CLit, CRule, CheckedProgram, Slot};
use crate::db::{Batch, Database, Relation, Tuple};
use crate::engine::{validate_batch, validate_edb, Evaluator};
use crate::error::{Error, Result};

#[derive(Debug, Default, Clone, Copy)]
pub struct RefStats {
    pub recomputes: u64,
    pub iterations: u64,
}

#[derive(Default)]
pub struct Reference {
    prog: Option<CheckedProgram>,
    edb: Database,
    rels: Vec<Relation>,
    pub stats: RefStats,
}

impl Reference {
    pub fn new() -> Self {
        Self::default()
    }

    fn program(&self) -> Result<&CheckedProgram> {
        self.prog.as_ref().ok_or_else(|| Error::Usage("no program loaded".into()))
    }

    fn recompute(&mut self) -> Result<()> {
        let p = self.prog.take().ok_or_else(|| Error::Usage("no program loaded".into()))?;
        let mut rels: Vec<Relation> = p.rels.iter().map(|r| Relation::new(r.arity())).collect();
        for (i, info) in p.rels.iter().enumerate() {
            if let Some(src) = self.edb.get(&info.name) {
                for t in src.iter() {
                    rels[i].insert(t.clone());
                }
            }
        }
        for (rel, t) in &p.facts {
            rels[*rel].insert(t.clone());
        }
        for stratum in &p.strata {
            let own: HashSet<usize> = stratum.rels.iter().copied().collect();
            let plans: Vec<Plan> = stratum.rules.iter().map(|&i| Plan::new(&p.rules[i])).collect();
            let mut cache = IndexCache::default();
            loop {
                self.stats.iterations += 1;
                cache.invalidate(&own);
                let mut fresh: Vec<(usize, Tuple)> = Vec::new();
                for plan in &plans {
                    let mut binding = vec![0u64; plan.nvars];
                    let mut ctx = Ctx { rels: &rels, cache: &mut cache, out: &mut fresh, plan };
                    ctx.step(0, &mut binding);
                }
                let mut changed = false;
                for (rel, t) in fresh {
                    changed |= rels[rel].insert(t);
                }
                if !changed || !stratum.recursive {
                    break;
                }
            }
        }
        self.rels = rels;
        self.prog = Some(p);
        self.stats.recomputes += 1;
        Ok(())
    }
}

impl Evaluator for Reference {
    fn name(&self) -> &'static str {
        "reference"
    }

    fn load(&mut self, program: &CheckedProgram, edb: &Database) -> Result<()> {
        validate_edb(program, edb)?;
        self.prog = Some(program.clone());
        self.edb = edb.clone();
        self.recompute()
    }

    fn apply(&mut self, batch: &Batch) -> Result<()> {
        validate_batch(self.program()?, batch)?;
        self.edb.apply(batch);
        self.recompute()
    }

    fn relation(&self, name: &str) -> Result<Vec<Tuple>> {
        let p = self.program()?;
        let &i = p.rel_index.get(name).ok_or_else(|| Error::Usage(format!("unknown relation '{name}'")))?;
        Ok(self.rels[i].sorted())
    }
}

/// Hash indexes keyed by (relation, key columns). Indexes of relations
/// outside the current stratum stay valid for the whole stratum; the
/// stratum's own relations are re-indexed every iteration.
#[derive(Default)]
struct IndexCache {
    map: HashMap<(usize, Vec<usize>), HashMap<Vec<u64>, Vec<Tuple>>>,
}

impl IndexCache {
    fn invalidate(&mut self, rels: &HashSet<usize>) {
        self.map.retain(|(r, _), _| !rels.contains(r));
    }

    fn get(&mut self, rels: &[Relation], rel: usize, cols: &[usize]) -> &HashMap<Vec<u64>, Vec<Tuple>> {
        self.map.entry((rel, cols.to_vec())).or_insert_with(|| {
            let mut idx: HashMap<Vec<u64>, Vec<Tuple>> = HashMap::new();
            for t in rels[rel].iter() {
                idx.entry(cols.iter().map(|&c| t[c]).collect()).or_default().push(t.clone());
            }
            idx
        })
    }
}

enum Op {
    /// Join with a positive atom; `key` lists the columns already bound
    /// when this step runs.
    Scan { atom: CAtom, key: Vec<usize> },
    Neg { atom: CAtom, key: Vec<usize> },
    Cmp(Slot, crate::syntax::CmpOp, Slot),
}

struct Plan {
    ops: Vec<Op>,
    head: CAtom,
    nvars: usize,
}

fn vars_of(lit: &CLit) -> Vec<usize> {
    let slots: Vec<Slot> = match lit {
        CLit::Pos(a) | CLit::Neg(a) => a.args.clone(),
        CLit::Cmp(a, _, b) => vec![*a, *b],
    };
    slots.into_iter().filter_map(|s| if let Slot::Var(v) = s { Some(v) } else { None }).collect()
}

fn key_cols(atom: &CAtom, bound: &HashSet<usize>) -> Vec<usize> {
    atom.args
        .iter()
        .enumerate()
        .filter(|(_, s)| match s {
            Slot::Const(_) => true,
            Slot::Var(v) => bound.contains(v),
            Slot::Wild => false,
        })
        .map(|(i, _)| i)
        .collect()
}

impl Plan {
    /// Positive atoms in source order; each filter (negation, comparison)
    /// runs as soon as all of its variables are bound.
    fn new(rule: &CRule) -> Plan {
        let mut bound: HashSet<usize> = HashSet::new();
        let mut pending: Vec<&CLit> = rule.body.iter().filter(|l| !matches!(l, CLit::Pos(_))).collect();
        let mut ops = Vec::new();
        let flush = |bound: &HashSet<usize>, pending: &mut Vec<&CLit>, ops: &mut Vec<Op>| {
            pending.retain(|l| {
                if vars_of(l).iter().all(|v| bound.contains(v)) {
                    ops.push(match l {
                        CLit::Neg(a) => Op::Neg { atom: a.clone(), key: key_cols(a, bound) },
                        CLit::Cmp(a, op, b) => Op::Cmp(*a, *op, *b),
                        CLit::Pos(_) => unreachable!(),
                    });
                    false
                } else {
                    true
                }
            });
        };
        flush(&bound, &mut pending, &mut ops);
        for l in &rule.body {
            if let CLit::Pos(a) = l {
                ops.push(Op::Scan { atom: a.clone(), key: key_cols(a, &bound) });
                bound.extend(vars_of(l));
                flush(&bound, &mut pending, &mut ops);
            }
        }
        debug_assert!(pending.is_empty(), "checker guarantees every filter variable is bound");
        Plan { ops, head: rule.head.clone(), nvars: rule.var_names.len() }
    }
}

struct Ctx<'a> {
    rels: &'a [Relation],
    cache: &'a mut IndexCache,
    out: &'a mut Vec<(usize, Tuple)>,
    plan: &'a Plan,
}

fn value(s: Slot, b: &[u64]) -> u64 {
    match s {
        Slot::Const(c) => c,
        Slot::Var(v) => b[v],
        Slot::Wild => unreachable!("wildcards are never evaluated"),
    }
}

/// Binds the unbound variables of `atom` from `t`; false if `t` conflicts
/// with constants, bound values or a repeated variable.
fn unify(atom: &CAtom, key: &[usize], t: &[u64], b: &mut [u64], set: &mut Vec<usize>) -> bool {
    set.clear();
    for (i, s) in atom.args.iter().enumerate() {
        match *s {
            Slot::Wild => {}
            Slot::Const(c) => {
                if t[i] != c {
                    return false;
                }
            }
            Slot::Var(v) => {
                if key.contains(&i) || set.contains(&v) {
                    if b[v] != t[i] {
                        return false;
                    }
                } else {
                    b[v] = t[i];
                    set.push(v);
                }
            }
        }
    }
    true
}

impl Ctx<'_> {
    fn step(&mut self, k: usize, b: &mut Vec<u64>) {
        let plan = self.plan;
        if k == plan.ops.len() {
            let t: Tuple = plan.head.args.iter().map(|&s| value(s, b)).collect();
            self.out.push((plan.head.rel, t));
            return;
        }
        match &plan.ops[k] {
            Op::Cmp(x, op, y) => {
                if op.eval(value(*x, b), value(*y, b)) {
                    self.step(k + 1, b);
                }
            }
            Op::Neg { atom, key } => {
                let exists = if key.len() == atom.args.len() {
                    let t: Vec<u64> = atom.args.iter().map(|&s| value(s, b)).collect();
                    self.rels[atom.rel].contains(&t)
                } else {
                    let probe: Vec<u64> = key.iter().map(|&c| value(atom.args[c], b)).collect();
                    let idx = self.cache.get(self.rels, atom.rel, key);
                    idx.get(&probe).is_some_and(|v| !v.is_empty())
                };
                if !exists {
                    self.step(k + 1, b);
                }
            }
            Op::Scan { atom, key } => {
                let mut set = Vec::new();
                if key.is_empty() {
                    let rels = self.rels;
                    for t in rels[atom.rel].iter() {
                        if unify(atom, key, t, b, &mut set) {
                            self.step(k + 1, b);
                        }
                    }
                } else {
                    let probe: Vec<u64> = key.iter().map(|&c| value(atom.args[c], b)).collect();
                    let matches: Vec<Tuple> =
                        self.cache.get(self.rels, atom.rel, key).get(&probe).cloned().unwrap_or_default();
                    for t in &matches {
                        if unify(atom, key, t, b, &mut set) {
                            self.step(k + 1, b);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::parse_and_check;
    use crate::db::{tuple, Change};

    const REACH: &str = r#"
        .decl edge(a: u64, b: u64)
        .decl node(a: u64)
        .decl source(a: u64)
        .decl reach(a: u64)
        .decl unreached(a: u64)
        .input edge, node
        .output reach, unreached
        source(1).
        reach(X) :- source(X).
        reach(Y) :- reach(X), edge(X, Y).
        unreached(X) :- node(X), !reach(X).
    "#;

    fn edb(edges: &[[u64; 2]], nodes: u64) -> Database {
        let mut db = Database::new();
        for e in edges {
            db.rel_mut("edge", 2).insert(tuple(e));
        }
        for n in 1..=nodes {
            db.rel_mut("node", 1).insert(tuple(&[n]));
        }
        db
    }

    fn flat(v: Vec<Tuple>) -> Vec<u64> {
        v.into_iter().map(|t| t[0]).collect()
    }

    #[test]
    fn reachability_with_inserts_and_deletes() {
        let p = parse_and_check(REACH).unwrap();
        let mut r = Reference::new();
        r.load(&p, &edb(&[[1, 2], [2, 3], [4, 5]], 5)).unwrap();
        assert_eq!(flat(r.relation("reach").unwrap()), vec![1, 2, 3]);
        assert_eq!(flat(r.relation("unreached").unwrap()), vec![4, 5]);
        let b = Batch {
            changes: vec![
                Change { rel: "edge".into(), tuple: tuple(&[3, 4]), insert: true },
                Change { rel: "edge".into(), tuple: tuple(&[1, 2]), insert: false },
            ],
        };
        r.apply(&b).unwrap();
        assert_eq!(flat(r.relation("reach").unwrap()), vec![1]);
        assert_eq!(flat(r.relation("unreached").unwrap()), vec![2, 3, 4, 5]);
    }

    #[test]
    fn repeated_variables_constants_and_cycles() {
        let p = parse_and_check(
            ".decl e(a: u64, b: u64)\n.decl loop(a: u64)\n.decl tc(a: u64, b: u64)\n.decl from7(b: u64)\n.input e\n.output loop, tc, from7\n\
             loop(X) :- e(X, X).\ntc(X, Y) :- e(X, Y).\ntc(X, Z) :- tc(X, Y), e(Y, Z).\nfrom7(Y) :- tc(7, Y), Y != 7.",
        )
        .unwrap();
        let mut db = Database::new();
        for e in [[7, 8], [8, 9], [9, 7], [5, 5]] {
            db.rel_mut("e", 2).insert(tuple(&e));
        }
        let mut r = Reference::new();
        r.load(&p, &db).unwrap();
        assert_eq!(flat(r.relation("loop").unwrap()), vec![5]);
        assert_eq!(r.relation("tc").unwrap().len(), 10);
        assert_eq!(flat(r.relation("from7").unwrap()), vec![8, 9]);
    }

    #[test]
    fn rejects_unknown_input_relations() {
        let p = parse_and_check(REACH).unwrap();
        let mut db = Database::new();
        db.rel_mut("reach", 1).insert(tuple(&[1]));
        assert!(Reference::new().load(&p, &db).is_err());
    }
}
