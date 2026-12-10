//! Budgets and the bench harness. Budgets live in budgets/budgets.json;
//! each names a metric, a workload and a limit. Only runs at the `full`
//! profile with the incremental evaluator are ELIGIBLE; anything else is
//! printed as NOT ELIGIBLE and never counts as meeting a budget.
//! See docs/TESTING.md §5.

use std::time::Instant;

use crate::check::parse_and_check;
use crate::error::{Error, Result};
use crate::gen::{build, Profile};
use crate::json::{self, Json};

use crate::runner::make_evaluator;

#[derive(Debug, Clone)]
pub struct Budget {
    pub id: String,
    pub metric: String,
    pub workload: Option<String>,
    pub limit: f64,
    /// "max": measured must be <= limit; "min": measured must be >= limit.
    pub direction: String,
    pub insert_ratio: Option<f64>,
    pub task: String,
    pub desc: String,
}

pub fn load_budgets(path: &std::path::Path) -> Result<Vec<Budget>> {
    let v = json::parse(&std::fs::read_to_string(path)?)?;
    let arr = v.get("budgets").and_then(Json::as_arr).ok_or_else(|| Error::Usage("budgets.json: missing 'budgets'".into()))?;
    let mut out = Vec::new();
    for b in arr {
        let s = |k: &str| b.get(k).and_then(Json::as_str).map(str::to_string);
        out.push(Budget {
            id: s("id").ok_or_else(|| Error::Usage("budget without id".into()))?,
            metric: s("metric").ok_or_else(|| Error::Usage("budget without metric".into()))?,
            workload: s("workload"),
            limit: b.get("limit").and_then(Json::as_f64).ok_or_else(|| Error::Usage("budget without limit".into()))?,
            direction: s("direction").unwrap_or_else(|| "max".into()),
            insert_ratio: b.get("insert_ratio").and_then(Json::as_f64),
            task: s("task").unwrap_or_default(),
            desc: s("desc").unwrap_or_default(),
        });
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub budget: Budget,
    pub measured: Option<f64>,
    pub met: bool,
    pub note: String,
}

pub struct Options {
    pub profile: Profile,
    pub seed: u64,
    pub evaluator: String,
    pub threads: usize,
    pub only: Vec<String>,
}

pub fn run(budgets: &[Budget], opts: &Options) -> Result<Vec<Outcome>> {
    let mut out = Vec::new();
    for b in budgets {
        if !opts.only.is_empty() && !opts.only.contains(&b.id) {
            continue;
        }
        let m = measure(b, opts);
        let outcome = match m {
            Ok(v) => {
                let met = if b.direction == "min" { v >= b.limit } else { v <= b.limit };
                Outcome { budget: b.clone(), measured: Some(v), met, note: String::new() }
            }
            Err(e) => Outcome { budget: b.clone(), measured: None, met: false, note: e.to_string() },
        };
        out.push(outcome);
    }
    Ok(out)
}

fn workload_of(b: &Budget) -> Result<&str> {
    b.workload.as_deref().ok_or_else(|| Error::Usage(format!("{}: metric {} needs a workload", b.id, b.metric)))
}

fn measure(b: &Budget, o: &Options) -> Result<f64> {
    match b.metric.as_str() {
        "generate_seconds" => {
            let t = Instant::now();
            let w = build(workload_of(b)?, &o.profile, o.seed)?;
            let secs = t.elapsed().as_secs_f64();
            drop(w);
            Ok(secs)
        }
        "initial_seconds" => {
            let w = build(workload_of(b)?, &o.profile, o.seed)?;
            let p = parse_and_check(w.program)?;
            let mut ev = make_evaluator(&o.evaluator, o.threads)?;
            let t = Instant::now();
            ev.load(&p, &w.edb)?;
            Ok(t.elapsed().as_secs_f64())
        }
        "batch_p99_ms" => {
            let mut w = build(workload_of(b)?, &o.profile, o.seed)?;
            if let Some(r) = b.insert_ratio {
                w.stream.insert_ratio = r;
            }
            let p = parse_and_check(w.program)?;
            let mut ev = make_evaluator(&o.evaluator, o.threads)?;
            ev.load(&p, &w.edb)?;
            let mut times = Vec::with_capacity(o.profile.batches);
            for _ in 0..o.profile.batches {
                let batch = w.stream.next_batch();
                let t = Instant::now();
                ev.apply(&batch)?;
                times.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            Ok(percentile(&mut times, 0.99))
        }
        "check_ms" => {
            let src = wide_program(50_000);
            let t = Instant::now();
            parse_and_check(&src)?;
            Ok(t.elapsed().as_secs_f64() * 1000.0)
        }
        "speedup" => {
            if o.evaluator != "incremental" {
                return Err(Error::Usage("speedup is only measured for the incremental evaluator".into()));
            }
            let w = build(workload_of(b)?, &o.profile, o.seed)?;
            let p = parse_and_check(w.program)?;
            let mut one = make_evaluator(&o.evaluator, 1)?;
            let t = Instant::now();
            one.load(&p, &w.edb)?;
            let t1 = t.elapsed().as_secs_f64();
            drop(one);
            let mut four = make_evaluator(&o.evaluator, 4)?;
            let t = Instant::now();
            four.load(&p, &w.edb)?;
            let t4 = t.elapsed().as_secs_f64();
            Ok(t1 / t4.max(1e-9))
        }
        "peak_rss_gb" => {
            for w in crate::gen::WORKLOADS {
                let wl = build(w, &o.profile, o.seed)?;
                let p = parse_and_check(wl.program)?;
                let mut ev = make_evaluator(&o.evaluator, o.threads)?;
                ev.load(&p, &wl.edb)?;
            }
            peak_rss_gb()
        }
        other => Err(Error::Usage(format!("{}: unknown metric '{other}'", b.id))),
    }
}

/// Nearest-rank percentile.
pub fn percentile(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).expect("finite timings"));
    let rank = ((q * v.len() as f64).ceil() as usize).clamp(1, v.len());
    v[rank - 1]
}

/// Peak resident set from /proc (Linux only; the target machine).
fn peak_rss_gb() -> Result<f64> {
    let s = std::fs::read_to_string("/proc/self/status")
        .map_err(|_| Error::Usage("peak RSS is only measured on Linux (/proc/self/status)".into()))?;
    for line in s.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: f64 = rest.trim().trim_end_matches("kB").trim().parse().map_err(|_| Error::Usage("bad VmHWM".into()))?;
            return Ok(kb / (1024.0 * 1024.0));
        }
    }
    Err(Error::Usage("VmHWM not found".into()))
}

/// A program with `n` rules over a chain of relations, for front-end speed.
pub fn wide_program(n: usize) -> String {
    let mut s = String::with_capacity(n * 80);
    s.push_str(".decl r0(a: u64, b: u64)\n.input r0\n");
    for i in 1..=n {
        s.push_str(&format!(".decl r{i}(a: u64, b: u64)\n"));
        s.push_str(&format!("r{i}(X, Z) :- r{}(X, Y), r{}(Y, Z), X != Z.\n", i - 1, (i - 1) / 2));
    }
    s.push_str(&format!(".output r{n}\n"));
    s
}

pub fn eligible(o: &Options) -> bool {
    o.profile.eligible() && o.evaluator == "incremental"
}

pub fn to_json(outcomes: &[Outcome], o: &Options) -> Json {
    let rows: Vec<Json> = outcomes
        .iter()
        .map(|x| {
            Json::obj(vec![
                ("id", Json::str(x.budget.id.clone())),
                ("metric", Json::str(x.budget.metric.clone())),
                ("workload", x.budget.workload.clone().map_or(Json::Null, Json::Str)),
                ("limit", Json::Num(x.budget.limit)),
                ("direction", Json::str(x.budget.direction.clone())),
                ("measured", x.measured.map_or(Json::Null, |v| Json::Num((v * 1000.0).round() / 1000.0))),
                ("met", Json::Bool(x.met && eligible(o))),
                ("note", Json::str(x.note.clone())),
            ])
        })
        .collect();
    let met = outcomes.iter().filter(|x| x.met).count();
    Json::obj(vec![
        ("runner", Json::str("bench")),
        ("profile", Json::str(o.profile.name)),
        ("evaluator", Json::str(o.evaluator.clone())),
        ("eligible", Json::Bool(eligible(o))),
        ("met", Json::Num(if eligible(o) { met as f64 } else { 0.0 })),
        ("within_limit_not_eligible", Json::Num(if eligible(o) { 0.0 } else { met as f64 })),
        ("total", Json::Num(outcomes.len() as f64)),
        ("results", Json::Arr(rows)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_nearest_rank() {
        let mut v: Vec<f64> = (1..=100).map(|x| x as f64).collect();
        assert_eq!(percentile(&mut v, 0.99), 99.0);
        assert_eq!(percentile(&mut [5.0], 0.99), 5.0);
    }

    #[test]
    fn wide_program_checks() {
        let p = parse_and_check(&wide_program(50)).unwrap();
        assert_eq!(p.rules.len(), 50);
        assert_eq!(p.strata.len(), 50);
    }

    #[test]
    fn shipped_budgets_parse() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("budgets/budgets.json");
        let b = load_budgets(&path).unwrap();
        assert!(b.len() >= 10);
        assert!(b.iter().all(|x| x.task.starts_with("FM-")));
    }
}
