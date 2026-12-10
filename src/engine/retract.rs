//! Deletion through recursion (FM-601 .. FM-614).
//!
//! Deleting an input fact must remove exactly the derived facts that no
//! longer have any derivation, including facts that were only supported
//! through a cycle that the deletion breaks. Planned approach: keep
//! per-iteration derivation counts for recursive strata so a retraction is
//! replayed iteration by iteration (FM-604), with an over-delete-then-
//! re-derive fallback for strata whose history is too large to keep
//! (FM-607). Both must agree with the reference on every batch.

use crate::db::Batch;
use crate::error::{not_implemented, Result};

/// Summary of one propagated batch.
#[derive(Debug, Clone, Default)]
pub struct RetractStats {
    pub retracted: u64,
    pub rederived: u64,
}

pub fn propagate(_batch: &Batch) -> Result<RetractStats> {
    not_implemented("FM-603", "propagating deletions through recursive strata")
}
