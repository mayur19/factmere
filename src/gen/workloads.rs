//! The three generated workloads and their size profiles.
//!
//! * `reach`    – reachability from 16 sources over a skewed small-world
//!                graph, plus the complement (negation over recursion).
//! * `pointsto` – inclusion-based points-to analysis over generated
//!                program facts (copy, address-of, load, store), with
//!                cross-module flow through chains of import variables.
//! * `bom`      – bill-of-materials containment over product families that
//!                share a pool of standard parts, plus leaf and orphan
//!                parts (negation).

use super::rng::{derive, Rng};
use super::stream::StreamGen;
use crate::db::{tuple, Database, Tuple};
use crate::error::{Error, Result};

pub const WORKLOADS: [&str; 3] = ["reach", "pointsto", "bom"];

/// Size profile. Only `full` runs count toward the bars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    pub name: &'static str,
    pub reach_nodes: u64,
    pub reach_edges: u64,
    pub pts_modules: u64,
    pub bom_families: u64,
    pub bom_family_parts: u64,
    pub bom_family_edges: u64,
    pub batches: usize,
    pub batch_size: usize,
}

impl Profile {
    pub const SMOKE: Profile = Profile {
        name: "smoke",
        reach_nodes: 5_000,
        reach_edges: 25_000,
        pts_modules: 300,
        bom_families: 3,
        bom_family_parts: 2_000,
        bom_family_edges: 8_000,
        batches: 5,
        batch_size: 1_000,
    };
    pub const MEDIUM: Profile = Profile {
        name: "medium",
        reach_nodes: 200_000,
        reach_edges: 1_000_000,
        pts_modules: 12_500,
        bom_families: 20,
        bom_family_parts: 10_000,
        bom_family_edges: 50_000,
        batches: 20,
        batch_size: 1_000,
    };
    pub const FULL: Profile = Profile {
        name: "full",
        reach_nodes: 2_000_000,
        reach_edges: 10_000_000,
        pts_modules: 125_000,
        bom_families: 200,
        bom_family_parts: 10_000,
        bom_family_edges: 50_000,
        batches: 50,
        batch_size: 1_000,
    };

    pub fn by_name(name: &str) -> Result<Profile> {
        match name {
            "smoke" => Ok(Self::SMOKE),
            "medium" => Ok(Self::MEDIUM),
            "full" => Ok(Self::FULL),
            other => Err(Error::Usage(format!("unknown profile '{other}' (smoke, medium, full)"))),
        }
    }

    pub fn eligible(&self) -> bool {
        self.name == "full"
    }
}

pub const REACH_PROGRAM: &str = r#"// Reachability from a set of sources, and the nodes it misses.
.decl node(n: u64)
.decl edge(src: u64, dst: u64)
.decl source(n: u64)
.decl reach(n: u64)
.decl unreached(n: u64)
.input node, edge, source
.output reach, unreached

reach(X) :- source(X).
reach(Y) :- reach(X), edge(X, Y).
unreached(X) :- node(X), !reach(X).
"#;

pub const POINTSTO_PROGRAM: &str = r#"// Inclusion-based points-to analysis.
//   addr_of(P, O)  P = &O
//   copy(P, Q)     P = Q
//   load(P, Q)     P = *Q
//   store(P, Q)    *P = Q
.decl addr_of(p: u64, o: u64)
.decl copy(p: u64, q: u64)
.decl load(p: u64, q: u64)
.decl store(p: u64, q: u64)
.decl pts(p: u64, o: u64)
.input addr_of, copy, load, store
.output pts

pts(P, O) :- addr_of(P, O).
pts(P, O) :- copy(P, Q), pts(Q, O).
pts(P, O) :- load(P, Q), pts(Q, R), pts(R, O).
pts(R, O) :- store(P, Q), pts(P, R), pts(Q, O).
"#;

pub const BOM_PROGRAM: &str = r#"// Bill of materials: which parts each top-level assembly uses.
.decl part(p: u64)
.decl top(p: u64)
.decl contains(parent: u64, child: u64)
.decl uses(top: u64, p: u64)
.decl used(p: u64)
.decl has_child(p: u64)
.decl leaf(p: u64)
.decl orphan(p: u64)
.input part, top, contains
.output uses, leaf, orphan

uses(T, C) :- top(T), contains(T, C).
uses(T, C) :- uses(T, B), contains(B, C).
used(C) :- uses(_, C).
has_child(P) :- contains(P, _).
leaf(P) :- part(P), !has_child(P).
orphan(P) :- part(P), !used(P), !top(P).
"#;

/// Points-to module layout: 24 local variables, 8 import variables and
/// 6 heap objects share one id space per module.
const PTS_LOCAL: u64 = 24;
const PTS_IMPORT: u64 = 8;
const PTS_OBJS: u64 = 6;
const PTS_MODULE: u64 = PTS_LOCAL + PTS_IMPORT + PTS_OBJS;

/// BOM levels as fractions of a family's parts (level 0 = assemblies).
const BOM_LEVELS: [f64; 7] = [0.0, 0.005, 0.03, 0.1, 0.25, 0.5, 1.0];
const BOM_TOPS_PER_FAMILY: u64 = 5;
const BOM_SHARED_PARTS: u64 = 5_000;
const BOM_SHARED_BASE: u64 = 1 << 40;

/// Knows how to make a fresh, well-shaped input fact for a workload.
#[derive(Debug, Clone, Copy)]
pub enum Shape {
    Reach { nodes: u64 },
    PointsTo { modules: u64 },
    Bom { families: u64, parts: u64 },
}

impl Shape {
    pub fn fresh(&self, rel: &str, rng: &mut Rng) -> Tuple {
        match (*self, rel) {
            (Shape::Reach { nodes }, "edge") => reach_edge(nodes, rng),
            (Shape::Reach { nodes }, "source") => tuple(&[rng.below(nodes)]),
            (Shape::PointsTo { modules }, r) => pts_fact(modules, r, rng),
            (Shape::Bom { families, parts }, "contains") => bom_edge(families, parts, rng),
            (Shape::Bom { families, parts }, "top") => {
                let fam = rng.below(families);
                tuple(&[fam * parts + rng.below(level_size(parts, 0))])
            }
            (shape, r) => panic!("no generator for relation {r} in {shape:?}"),
        }
    }
}

/// A generated workload: program text, initial input facts and a stream.
pub struct Workload {
    pub name: &'static str,
    pub program: &'static str,
    pub edb: Database,
    pub stream: StreamGen,
}

pub fn build(name: &str, profile: &Profile, seed: u64) -> Result<Workload> {
    let seed = derive(seed, name);
    let mut rng = Rng::new(seed);
    let w = match name {
        "reach" => {
            let mut db = Database::new();
            let n = profile.reach_nodes;
            let nodes = db.rel_mut("node", 1);
            for i in 0..n {
                nodes.insert(tuple(&[i]));
            }
            let edges = db.rel_mut("edge", 2);
            while (edges.len() as u64) < profile.reach_edges {
                edges.insert(reach_edge(n, &mut rng));
            }
            let sources = db.rel_mut("source", 1);
            while sources.len() < 16 {
                sources.insert(tuple(&[rng.below(n)]));
            }
            let stream = StreamGen::new(&db, &[("edge", 95), ("source", 5)], Shape::Reach { nodes: n }, seed + 1, profile.batch_size);
            Workload { name: "reach", program: REACH_PROGRAM, edb: db, stream }
        }
        "pointsto" => {
            let mut db = Database::new();
            let m = profile.pts_modules;
            let mix: [(&str, u32); 4] = [("addr_of", 10), ("copy", 54), ("load", 8), ("store", 8)];
            for module in 0..m {
                for &(rel, count) in &mix {
                    let r = db.rel_mut(rel, 2);
                    let mut made = 0;
                    while made < count {
                        if r.insert(pts_fact_in(m, module, rel, &mut rng)) {
                            made += 1;
                        }
                    }
                }
            }
            let stream = StreamGen::new(&db, &mix, Shape::PointsTo { modules: m }, seed + 1, profile.batch_size);
            Workload { name: "pointsto", program: POINTSTO_PROGRAM, edb: db, stream }
        }
        "bom" => {
            let mut db = Database::new();
            let (fams, parts) = (profile.bom_families, profile.bom_family_parts);
            let part = db.rel_mut("part", 1);
            for p in 0..fams * parts {
                part.insert(tuple(&[p]));
            }
            for s in 0..BOM_SHARED_PARTS {
                part.insert(tuple(&[BOM_SHARED_BASE + s]));
            }
            let top = db.rel_mut("top", 1);
            for f in 0..fams {
                for t in 0..BOM_TOPS_PER_FAMILY {
                    top.insert(tuple(&[f * parts + t]));
                }
            }
            let contains = db.rel_mut("contains", 2);
            let target = fams * profile.bom_family_edges;
            while (contains.len() as u64) < target {
                contains.insert(bom_edge(fams, parts, &mut rng));
            }
            let stream = StreamGen::new(
                &db,
                &[("contains", 95), ("top", 5)],
                Shape::Bom { families: fams, parts },
                seed + 1,
                profile.batch_size,
            );
            Workload { name: "bom", program: BOM_PROGRAM, edb: db, stream }
        }
        other => return Err(Error::Usage(format!("unknown workload '{other}' ({})", WORKLOADS.join(", ")))),
    };
    Ok(w)
}

fn reach_edge(n: u64, rng: &mut Rng) -> Tuple {
    let src = rng.skewed(n);
    let dst = if rng.chance(0.7) { (src + 1 + rng.below(100)) % n } else { rng.below(n) };
    tuple(&[src, dst])
}

fn pts_fact(modules: u64, rel: &str, rng: &mut Rng) -> Tuple {
    let module = rng.below(modules);
    pts_fact_in(modules, module, rel, rng)
}

/// Local variables only flow among themselves and their module's objects;
/// import variables copy from the parent module (module / 8), so flow
/// across modules follows a tree and stays bounded. See docs/TESTING.md §3.2.
fn pts_fact_in(_modules: u64, module: u64, rel: &str, rng: &mut Rng) -> Tuple {
    let base = module * PTS_MODULE;
    let local = |rng: &mut Rng| base + rng.below(PTS_LOCAL);
    let import = |rng: &mut Rng| base + PTS_LOCAL + rng.below(PTS_IMPORT);
    let obj = |rng: &mut Rng| base + PTS_LOCAL + PTS_IMPORT + rng.below(PTS_OBJS);
    match rel {
        "addr_of" => tuple(&[local(rng), obj(rng)]),
        "load" | "store" => tuple(&[local(rng), local(rng)]),
        "copy" => {
            if rng.chance(0.3) {
                let parent = module / 8;
                let pbase = parent * PTS_MODULE;
                let src = if parent != module && rng.chance(0.5) {
                    pbase + PTS_LOCAL + rng.below(PTS_IMPORT)
                } else if parent != module {
                    pbase + rng.below(PTS_LOCAL)
                } else {
                    local(rng)
                };
                tuple(&[import(rng), src])
            } else {
                tuple(&[local(rng), local(rng)])
            }
        }
        other => panic!("points-to has no input relation {other}"),
    }
}

fn level_size(parts: u64, level: usize) -> u64 {
    let lo = (BOM_LEVELS[level] * parts as f64) as u64;
    let hi = (BOM_LEVELS[level + 1] * parts as f64) as u64;
    (hi - lo).max(1)
}

fn level_start(parts: u64, level: usize) -> u64 {
    (BOM_LEVELS[level] * parts as f64) as u64
}

/// Parent on level l, child on level l+1 of the same family, or (5%) a
/// shared standard part. Containment therefore never forms a cycle.
fn bom_edge(families: u64, parts: u64, rng: &mut Rng) -> Tuple {
    let fam = rng.below(families);
    let l = rng.below(BOM_LEVELS.len() as u64 - 2) as usize;
    let parent = fam * parts + level_start(parts, l) + rng.below(level_size(parts, l));
    let child = if rng.chance(0.05) {
        BOM_SHARED_BASE + rng.below(BOM_SHARED_PARTS)
    } else {
        fam * parts + level_start(parts, l + 1) + rng.below(level_size(parts, l + 1))
    };
    tuple(&[parent, child])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::digest;

    fn fingerprint(w: &Workload) -> Vec<(String, usize, u64)> {
        w.edb.rels.iter().map(|(k, r)| (k.clone(), r.len(), digest(&r.sorted()))).collect()
    }

    #[test]
    fn same_seed_same_data() {
        for name in WORKLOADS {
            let a = build(name, &Profile::SMOKE, 42).unwrap();
            let b = build(name, &Profile::SMOKE, 42).unwrap();
            let c = build(name, &Profile::SMOKE, 43).unwrap();
            assert_eq!(fingerprint(&a), fingerprint(&b), "{name}");
            assert_ne!(fingerprint(&a), fingerprint(&c), "{name}");
        }
    }

    #[test]
    fn sizes_match_profile() {
        let p = Profile::SMOKE;
        let r = build("reach", &p, 1).unwrap();
        assert_eq!(r.edb.get("edge").unwrap().len() as u64, p.reach_edges);
        let t = build("pointsto", &p, 1).unwrap();
        assert_eq!(t.edb.total_tuples() as u64, p.pts_modules * 80);
        let b = build("bom", &p, 1).unwrap();
        assert_eq!(b.edb.get("contains").unwrap().len() as u64, p.bom_families * p.bom_family_edges);
    }

    #[test]
    fn streams_change_real_facts() {
        let mut w = build("bom", &Profile::SMOKE, 9).unwrap();
        let mut db = w.edb.clone();
        let before = db.total_tuples();
        let b = w.stream.next_batch();
        assert_eq!(b.changes.len(), 1_000);
        for c in &b.changes {
            let rel = db.rel_mut(&c.rel, c.tuple.len());
            if c.insert {
                assert!(rel.insert(c.tuple.clone()), "insert of present fact");
            } else {
                assert!(rel.remove(&c.tuple), "delete of absent fact");
            }
        }
        assert_eq!(db.total_tuples(), before + b.inserts() - b.deletes());
    }
}
