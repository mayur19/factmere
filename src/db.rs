//! Tuples, relations, databases and change batches.
//!
//! This is the simple hash-set storage the reference evaluator and the
//! generators use. The engine will get its own sorted, indexed storage
//! (FM-201 .. FM-212); this module stays as the interchange format.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

/// One row. Every column is a `u64`; `sym` columns hold interned ids.
pub type Tuple = Box<[u64]>;

pub fn tuple(vals: &[u64]) -> Tuple {
    vals.to_vec().into_boxed_slice()
}

/// A set of tuples of one arity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relation {
    pub arity: usize,
    tuples: HashSet<Tuple>,
}

impl Relation {
    pub fn new(arity: usize) -> Self {
        Relation { arity, tuples: HashSet::new() }
    }

    pub fn with_capacity(arity: usize, cap: usize) -> Self {
        Relation { arity, tuples: HashSet::with_capacity(cap) }
    }

    /// Inserts a tuple; returns true if it was not already present.
    pub fn insert(&mut self, t: Tuple) -> bool {
        debug_assert_eq!(t.len(), self.arity);
        self.tuples.insert(t)
    }

    pub fn remove(&mut self, t: &[u64]) -> bool {
        self.tuples.remove(t)
    }

    pub fn contains(&self, t: &[u64]) -> bool {
        self.tuples.contains(t)
    }

    pub fn len(&self) -> usize {
        self.tuples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tuples.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tuple> {
        self.tuples.iter()
    }

    /// All tuples in lexicographic order. Used for comparison and output.
    pub fn sorted(&self) -> Vec<Tuple> {
        let mut v: Vec<Tuple> = self.tuples.iter().cloned().collect();
        v.sort_unstable();
        v
    }
}

/// Named relations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Database {
    pub rels: BTreeMap<String, Relation>,
}

impl Database {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn rel_mut(&mut self, name: &str, arity: usize) -> &mut Relation {
        self.rels.entry(name.to_string()).or_insert_with(|| Relation::new(arity))
    }

    pub fn get(&self, name: &str) -> Option<&Relation> {
        self.rels.get(name)
    }

    pub fn total_tuples(&self) -> usize {
        self.rels.values().map(Relation::len).sum()
    }

    /// Applies a batch in order with set semantics: inserting a present
    /// tuple or deleting an absent one is a no-op.
    pub fn apply(&mut self, batch: &Batch) {
        for ch in &batch.changes {
            let rel = self.rel_mut(&ch.rel, ch.tuple.len());
            if ch.insert {
                rel.insert(ch.tuple.clone());
            } else {
                rel.remove(&ch.tuple);
            }
        }
    }
}

/// One insert or delete of an input fact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub rel: String,
    pub tuple: Tuple,
    pub insert: bool,
}

/// An ordered group of changes, applied atomically.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    pub changes: Vec<Change>,
}

impl Batch {
    pub fn inserts(&self) -> usize {
        self.changes.iter().filter(|c| c.insert).count()
    }

    pub fn deletes(&self) -> usize {
        self.changes.len() - self.inserts()
    }

    /// Text form, one change per line: `+edge 1 2` / `-edge 1 2`.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for c in &self.changes {
            s.push(if c.insert { '+' } else { '-' });
            s.push_str(&c.rel);
            for v in c.tuple.iter() {
                let _ = write!(s, " {v}");
            }
            s.push('\n');
        }
        s
    }
}

/// 64-bit FNV-1a digest over sorted tuples. Two relations with the same
/// contents always have the same digest.
pub fn digest(sorted: &[Tuple]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for t in sorted {
        for v in t.iter() {
            for b in v.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_semantics_and_batches() {
        let mut db = Database::new();
        let b = Batch {
            changes: vec![
                Change { rel: "e".into(), tuple: tuple(&[1, 2]), insert: true },
                Change { rel: "e".into(), tuple: tuple(&[1, 2]), insert: true },
                Change { rel: "e".into(), tuple: tuple(&[2, 3]), insert: true },
                Change { rel: "e".into(), tuple: tuple(&[9, 9]), insert: false },
                Change { rel: "e".into(), tuple: tuple(&[1, 2]), insert: false },
            ],
        };
        db.apply(&b);
        assert_eq!(db.get("e").unwrap().sorted(), vec![tuple(&[2, 3])]);
        assert_eq!((b.inserts(), b.deletes()), (3, 2));
        assert_eq!(b.to_text().lines().next(), Some("+e 1 2"));
    }

    #[test]
    fn digest_depends_on_contents_only() {
        let mut a = Relation::new(2);
        let mut b = Relation::new(2);
        for t in [[1, 2], [3, 4], [5, 6]] {
            a.insert(tuple(&t));
        }
        for t in [[5, 6], [1, 2], [3, 4]] {
            b.insert(tuple(&t));
        }
        assert_eq!(digest(&a.sorted()), digest(&b.sorted()));
        b.remove(&[1, 2]);
        assert_ne!(digest(&a.sorted()), digest(&b.sorted()));
    }
}
