//! Pass/total runners. Every runner prints one line per failure and a
//! final `score: passed/total`, and can write a JSON report.

pub mod consistency;
pub mod fixtures;

use crate::engine::{Evaluator, Incremental};
use crate::error::{Error, Result};
use crate::reference::Reference;

/// Builds the evaluator under test. `reference` runs the harness against
/// a second copy of the reference, which checks the harness, not the
/// engine.
pub fn make_evaluator(kind: &str, threads: usize) -> Result<Box<dyn Evaluator>> {
    match kind {
        "incremental" => Ok(Box::new(Incremental::new(threads))),
        "reference" => Ok(Box::new(Reference::new())),
        other => Err(Error::Usage(format!("unknown evaluator '{other}' (incremental, reference)"))),
    }
}

/// Compares every output relation of two evaluators. Returns a description
/// of the first difference, if any.
pub fn compare_outputs(
    outputs: &[String],
    got: &dyn Evaluator,
    want: &dyn Evaluator,
) -> Result<Option<String>> {
    for name in outputs {
        let g = got.relation(name)?;
        let w = want.relation(name)?;
        if g != w {
            return Ok(Some(describe_diff(name, &g, &w)));
        }
    }
    Ok(None)
}

pub fn describe_diff(name: &str, got: &[crate::db::Tuple], want: &[crate::db::Tuple]) -> String {
    let (mut i, mut j) = (0, 0);
    while i < got.len() && j < want.len() && got[i] == want[j] {
        i += 1;
        j += 1;
    }
    let first = match (got.get(i), want.get(j)) {
        (Some(g), Some(w)) if g < w => format!("extra {name}{g:?}"),
        (Some(_), Some(w)) => format!("missing {name}{w:?}"),
        (Some(g), None) => format!("extra {name}{g:?}"),
        (None, Some(w)) => format!("missing {name}{w:?}"),
        (None, None) => "identical".into(),
    };
    format!("{name}: got {} tuples, want {}; first difference: {first}", got.len(), want.len())
}
