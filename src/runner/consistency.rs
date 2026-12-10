//! The consistency runner: after the initial load and after every batch,
//! every output relation of the evaluator under test must equal what the
//! reference computes from scratch. One checkpoint per (workload, step).

use std::time::Instant;

use crate::check::parse_and_check;
use crate::error::Result;
use crate::gen::{build, Profile, WORKLOADS};
use crate::json::Json;
use crate::reference::Reference;
use crate::engine::Evaluator;

use super::{compare_outputs, make_evaluator};

#[derive(Debug, Clone)]
pub struct Options {
    pub profile: Profile,
    pub seed: u64,
    pub evaluator: String,
    pub threads: usize,
    pub workloads: Vec<String>,
    pub verbose: bool,
}

#[derive(Debug, Clone)]
pub struct Checkpoint {
    pub workload: String,
    pub step: usize,
    pub pass: bool,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub profile: &'static str,
    pub evaluator: String,
    pub checkpoints: Vec<Checkpoint>,
    pub seconds: f64,
}

impl Report {
    pub fn passed(&self) -> usize {
        self.checkpoints.iter().filter(|c| c.pass).count()
    }

    pub fn total(&self) -> usize {
        self.checkpoints.len()
    }

    pub fn eligible(&self) -> bool {
        self.profile == "full" && self.evaluator == "incremental"
    }

    pub fn to_json(&self) -> Json {
        let mut per = Vec::new();
        for w in WORKLOADS {
            let cps: Vec<&Checkpoint> = self.checkpoints.iter().filter(|c| c.workload == w).collect();
            if cps.is_empty() {
                continue;
            }
            let failures: Vec<Json> = cps
                .iter()
                .filter(|c| !c.pass)
                .take(20)
                .map(|c| Json::obj(vec![("step", Json::Num(c.step as f64)), ("detail", Json::str(c.detail.clone()))]))
                .collect();
            per.push(Json::obj(vec![
                ("workload", Json::str(w)),
                ("passed", Json::Num(cps.iter().filter(|c| c.pass).count() as f64)),
                ("total", Json::Num(cps.len() as f64)),
                ("first_failures", Json::Arr(failures)),
            ]));
        }
        Json::obj(vec![
            ("runner", Json::str("consistency")),
            ("profile", Json::str(self.profile)),
            ("evaluator", Json::str(self.evaluator.clone())),
            ("eligible", Json::Bool(self.eligible())),
            ("passed", Json::Num(self.passed() as f64)),
            ("total", Json::Num(self.total() as f64)),
            ("seconds", Json::Num((self.seconds * 10.0).round() / 10.0)),
            ("workloads", Json::Arr(per)),
        ])
    }
}

pub fn run(opts: &Options) -> Result<Report> {
    let start = Instant::now();
    let mut checkpoints = Vec::new();
    let names: Vec<String> = if opts.workloads.is_empty() {
        WORKLOADS.iter().map(|s| s.to_string()).collect()
    } else {
        opts.workloads.clone()
    };
    for name in &names {
        let t = Instant::now();
        let mut w = build(name, &opts.profile, opts.seed)?;
        let program = parse_and_check(w.program)?;
        let outputs: Vec<String> = program.outputs().map(|r| r.name.clone()).collect();
        if opts.verbose {
            eprintln!("[{name}] generated {} input facts in {:.1}s", w.edb.total_tuples(), t.elapsed().as_secs_f64());
        }
        let steps = opts.profile.batches + 1;
        let fail_rest = |from: usize, why: String, cps: &mut Vec<Checkpoint>| {
            for step in from..steps {
                cps.push(Checkpoint { workload: name.clone(), step, pass: false, detail: why.clone() });
            }
        };

        let mut cand = make_evaluator(&opts.evaluator, opts.threads)?;
        if let Err(e) = cand.load(&program, &w.edb) {
            fail_rest(0, e.to_string(), &mut checkpoints);
            continue;
        }
        let mut oracle = Reference::new();
        oracle.load(&program, &w.edb)?;
        record(&mut checkpoints, name, 0, compare_outputs(&outputs, cand.as_ref(), &oracle as &dyn Evaluator));

        for step in 1..steps {
            let batch = w.stream.next_batch();
            if let Err(e) = cand.apply(&batch) {
                fail_rest(step, e.to_string(), &mut checkpoints);
                break;
            }
            oracle.apply(&batch)?;
            record(&mut checkpoints, name, step, compare_outputs(&outputs, cand.as_ref(), &oracle as &dyn Evaluator));
            if opts.verbose {
                eprintln!("[{name}] step {step}/{} done at {:.1}s", steps - 1, t.elapsed().as_secs_f64());
            }
        }
    }
    Ok(Report {
        profile: opts.profile.name,
        evaluator: opts.evaluator.clone(),
        checkpoints,
        seconds: start.elapsed().as_secs_f64(),
    })
}

fn record(cps: &mut Vec<Checkpoint>, name: &str, step: usize, cmp: Result<Option<String>>) {
    let (pass, detail) = match cmp {
        Ok(None) => (true, String::new()),
        Ok(Some(d)) => (false, d),
        Err(e) => (false, e.to_string()),
    };
    cps.push(Checkpoint { workload: name.to_string(), step, pass, detail });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(evaluator: &str) -> Options {
        Options {
            profile: Profile { batches: 2, ..Profile::SMOKE },
            seed: 5,
            evaluator: evaluator.into(),
            threads: 1,
            workloads: vec!["reach".into()],
            verbose: false,
        }
    }

    #[test]
    fn harness_passes_reference_against_itself() {
        let r = run(&opts("reference")).unwrap();
        assert_eq!((r.passed(), r.total()), (3, 3));
        assert!(!r.eligible());
    }

    #[test]
    fn engine_scores_zero_today() {
        let r = run(&opts("incremental")).unwrap();
        assert_eq!((r.passed(), r.total()), (0, 3));
        assert!(r.checkpoints[0].detail.contains("FM-"));
    }
}
