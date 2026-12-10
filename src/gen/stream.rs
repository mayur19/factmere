//! Update streams: batches of inserts and deletes against input relations.

use std::collections::HashSet;

use super::rng::Rng;
use super::workloads::Shape;
use crate::db::{Batch, Change, Database, Tuple};

struct StreamRel {
    name: String,
    weight: u32,
    tuples: Vec<Tuple>,
    present: HashSet<Tuple>,
}

/// Produces batches that always delete facts that are currently present
/// and insert facts that are currently absent, so every change is real.
pub struct StreamGen {
    rels: Vec<StreamRel>,
    shape: Shape,
    rng: Rng,
    pub insert_ratio: f64,
    pub batch_size: usize,
}

impl StreamGen {
    /// `weights` lists the input relations the stream touches and how
    /// often each is picked.
    pub fn new(edb: &Database, weights: &[(&str, u32)], shape: Shape, seed: u64, batch_size: usize) -> Self {
        let rels = weights
            .iter()
            .map(|&(name, weight)| {
                let tuples: Vec<Tuple> = edb.get(name).map(|r| r.sorted()).unwrap_or_default();
                let present = tuples.iter().cloned().collect();
                StreamRel { name: name.to_string(), weight, tuples, present }
            })
            .collect();
        StreamGen { rels, shape, rng: Rng::new(seed), insert_ratio: 0.6, batch_size }
    }

    fn pick_rel(&mut self) -> usize {
        let total: u64 = self.rels.iter().map(|r| r.weight as u64).sum();
        let mut x = self.rng.below(total.max(1));
        for (i, r) in self.rels.iter().enumerate() {
            if x < r.weight as u64 {
                return i;
            }
            x -= r.weight as u64;
        }
        self.rels.len() - 1
    }

    pub fn next_batch(&mut self) -> Batch {
        let mut changes = Vec::with_capacity(self.batch_size);
        while changes.len() < self.batch_size {
            let i = self.pick_rel();
            let insert = self.rels[i].tuples.is_empty() || self.rng.chance(self.insert_ratio);
            if insert {
                for _ in 0..16 {
                    let t = self.shape.fresh(&self.rels[i].name, &mut self.rng);
                    if self.rels[i].present.insert(t.clone()) {
                        self.rels[i].tuples.push(t.clone());
                        changes.push(Change { rel: self.rels[i].name.clone(), tuple: t, insert: true });
                        break;
                    }
                }
            } else {
                let k = self.rng.below(self.rels[i].tuples.len() as u64) as usize;
                let t = self.rels[i].tuples.swap_remove(k);
                self.rels[i].present.remove(&t);
                changes.push(Change { rel: self.rels[i].name.clone(), tuple: t, insert: false });
            }
        }
        Batch { changes }
    }
}
