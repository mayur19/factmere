//! Arranged (sorted, indexed) relation storage for the engine
//! (FM-201 .. FM-212).
//!
//! Planned layout: each relation is a set of immutable sorted runs of
//! fixed-width rows plus a small mutable head; runs are merged in the
//! background; secondary arrangements are sorted by a column permutation so
//! any bound-prefix lookup is a range seek. Rows carry a signed count so
//! the same structure stores both facts and pending changes.

use crate::error::{not_implemented, Result};

/// A sorted run of rows of one arity with signed multiplicities.
#[derive(Debug, Clone, Default)]
pub struct Run {
    pub arity: usize,
    pub rows: Vec<u64>,
    pub counts: Vec<i64>,
}

impl Run {
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// Merges two runs, adding counts of equal rows and dropping zeros.
    pub fn merge(&self, _other: &Run) -> Result<Run> {
        not_implemented("FM-203", "merging sorted runs")
    }

    /// Rows whose first `prefix.len()` columns equal `prefix`.
    pub fn seek(&self, _prefix: &[u64]) -> Result<std::ops::Range<usize>> {
        not_implemented("FM-204", "prefix seek in a sorted run")
    }
}
