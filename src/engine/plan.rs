//! Rule compilation into join plans (FM-301 .. FM-312).
//!
//! A plan is a left-deep sequence of steps over arranged relations, one
//! variant per body atom that can carry a delta (the "delta rule" for that
//! atom), with filters pushed to the earliest step where their variables
//! are bound. Join order is chosen from relation statistics (FM-305) and
//! re-chosen when statistics drift (FM-308).

use crate::check::CheckedProgram;
use crate::error::{not_implemented, Result};

/// One compiled rule variant. Fields are placeholders until FM-302 lands.
#[derive(Debug, Clone)]
pub struct RulePlan {
    pub rule: usize,
    /// Index of the body atom that reads the delta, if any.
    pub delta_atom: Option<usize>,
}

/// All plans for a program, grouped by stratum.
#[derive(Debug, Clone, Default)]
pub struct ProgramPlan {
    pub strata: Vec<Vec<RulePlan>>,
}

pub fn compile(p: &CheckedProgram) -> Result<ProgramPlan> {
    if p.rules.is_empty() {
        return Ok(ProgramPlan::default());
    }
    not_implemented("FM-302", "delta-rule variants and join plans")
}
