//! The incremental engine.
//!
//! Target design (docs/SPEC.md §5): rules are compiled into join plans
//! over sorted, indexed storage; the initial fixpoint is computed by
//! batch evaluation over deltas only; each input batch is then pushed
//! through the plans as signed changes, with recursive strata maintained by
//! counting derivations per iteration so deletions retract exactly the
//! facts that lost their last derivation. Almost all of it is pending.

pub mod arrange;
pub mod plan;
pub mod retract;

use crate::check::CheckedProgram;
use crate::db::{Batch, Database, Tuple};
use crate::error::{not_implemented, Error, Result};

/// Anything that can hold a program's answers and keep them current.
/// Implemented by the reference (recompute everything) and the engine.
pub trait Evaluator {
    fn name(&self) -> &'static str;
    /// Loads a checked program with its initial input facts and computes
    /// the first fixpoint.
    fn load(&mut self, program: &CheckedProgram, edb: &Database) -> Result<()>;
    /// Applies one batch of input changes and brings every derived relation
    /// up to date.
    fn apply(&mut self, batch: &Batch) -> Result<()>;
    /// Current contents of a relation, sorted.
    fn relation(&self, name: &str) -> Result<Vec<Tuple>>;
}

/// Input facts may only target `.input` relations with the right arity.
pub fn validate_edb(p: &CheckedProgram, edb: &Database) -> Result<()> {
    for (name, rel) in &edb.rels {
        check_target(p, name, rel.arity)?;
    }
    Ok(())
}

pub fn validate_batch(p: &CheckedProgram, b: &Batch) -> Result<()> {
    for c in &b.changes {
        check_target(p, &c.rel, c.tuple.len())?;
    }
    Ok(())
}

fn check_target(p: &CheckedProgram, name: &str, arity: usize) -> Result<()> {
    match p.rel(name) {
        None => Err(Error::Usage(format!("input data names unknown relation '{name}'"))),
        Some(r) if !r.is_input => Err(Error::Usage(format!("'{name}' is not an .input relation"))),
        Some(r) if r.arity() != arity => {
            Err(Error::Usage(format!("'{name}' has {} columns, input data has {arity}", r.arity())))
        }
        Some(_) => Ok(()),
    }
}

/// The incremental engine. Configuration is real; evaluation is pending.
pub struct Incremental {
    pub threads: usize,
    loaded: bool,
}

impl Incremental {
    pub fn new(threads: usize) -> Self {
        Incremental { threads: threads.max(1), loaded: false }
    }
}

impl Evaluator for Incremental {
    fn name(&self) -> &'static str {
        "incremental"
    }

    fn load(&mut self, program: &CheckedProgram, edb: &Database) -> Result<()> {
        validate_edb(program, edb)?;
        let _plans = plan::compile(program)?;
        self.loaded = true;
        not_implemented("FM-401", "initial fixpoint by delta evaluation")
    }

    fn apply(&mut self, _batch: &Batch) -> Result<()> {
        if !self.loaded {
            return Err(Error::Usage("no program loaded".into()));
        }
        not_implemented("FM-501", "incremental insert propagation")
    }

    fn relation(&self, _name: &str) -> Result<Vec<Tuple>> {
        not_implemented("FM-206", "reading a relation from engine storage")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::parse_and_check;

    #[test]
    fn engine_reports_pending_work() {
        let p = parse_and_check(".decl e(a: u64, b: u64)\n.decl t(a: u64, b: u64)\n.input e\n.output t\nt(X, Y) :- e(X, Y).").unwrap();
        let mut e = Incremental::new(4);
        let err = e.load(&p, &Database::new()).unwrap_err();
        assert!(err.is_not_implemented(), "{err}");
    }
}
