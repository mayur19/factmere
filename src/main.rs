//! `fm` command line. Run `fm help` for usage.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use factmere::bench;
use factmere::check::{check, parse_and_check};
use factmere::db::Database;
use factmere::engine::Evaluator;
use factmere::error::{Error, Result};
use factmere::gen::{build, Profile};
use factmere::reference::Reference;
use factmere::runner::{consistency, fixtures};
use factmere::{server, syntax};

const USAGE: &str = "\
fm – incremental recursive rules engine

usage:
  fm parse FILE                       check a program and print its strata
  fm eval FILE                        evaluate a program (facts inline) with the reference
  fm gen --workload W [--profile P] [--seed N] [--out DIR] [--batches N]
                                      write a generated workload to disk
  fm fixtures [--evaluator E] [--dir DIR] [--json FILE]
                                      run the hand-checked fixtures (pass/total)
  fm consistency [--profile P] [--seed N] [--evaluator E] [--workload W]
                 [--threads N] [--json FILE] [-v]
                                      incremental results vs full recompute after every batch
  fm bench [--profile P] [--seed N] [--evaluator E] [--threads N]
           [--budgets FILE] [--only B01,B02] [--json FILE]
                                      measure against budgets/budgets.json
  fm serve [--addr HOST:PORT] [--web DIR]
                                      local explorer

profiles: smoke, medium, full (only full is ELIGIBLE)
evaluators: incremental (default), reference (checks the harness itself)
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fm: {e}");
            ExitCode::from(2)
        }
    }
}

struct Flags {
    named: HashMap<String, String>,
    positional: Vec<String>,
    verbose: bool,
}

fn flags(args: &[String]) -> Result<Flags> {
    let mut f = Flags { named: HashMap::new(), positional: Vec::new(), verbose: false };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "-v" || a == "--verbose" {
            f.verbose = true;
        } else if let Some(k) = a.strip_prefix("--") {
            let v = args.get(i + 1).ok_or_else(|| Error::Usage(format!("--{k} needs a value")))?;
            f.named.insert(k.to_string(), v.clone());
            i += 1;
        } else {
            f.positional.push(a.clone());
        }
        i += 1;
    }
    Ok(f)
}

impl Flags {
    fn get(&self, k: &str, default: &str) -> String {
        self.named.get(k).cloned().unwrap_or_else(|| default.to_string())
    }

    fn num<T: std::str::FromStr>(&self, k: &str, default: T) -> Result<T> {
        match self.named.get(k) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| Error::Usage(format!("--{k}: not a number: {v}"))),
        }
    }
}

fn write_json(path: Option<&String>, v: &factmere::json::Json) -> Result<()> {
    if let Some(p) = path {
        if let Some(dir) = Path::new(p).parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)?;
            }
        }
        std::fs::write(p, v.pretty())?;
    }
    Ok(())
}

fn not_eligible_banner(profile: &Profile, evaluator: &str) {
    if !profile.eligible() || evaluator != "incremental" {
        println!(
            "NOT ELIGIBLE: profile '{}' with evaluator '{}' (only profile 'full' with the incremental evaluator counts)",
            profile.name, evaluator
        );
    }
}

fn run(args: &[String]) -> Result<ExitCode> {
    let Some(cmd) = args.first() else {
        print!("{USAGE}");
        return Ok(ExitCode::from(2));
    };
    let f = flags(&args[1..])?;
    match cmd.as_str() {
        "help" | "-h" | "--help" => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        "parse" => {
            let file = f.positional.first().ok_or_else(|| Error::Usage("parse needs a FILE".into()))?;
            let p = parse_and_check(&std::fs::read_to_string(file)?)?;
            println!("{} relations, {} rules, {} facts", p.rels.len(), p.rules.len(), p.facts.len());
            for (i, s) in p.strata.iter().enumerate() {
                let names: Vec<&str> = s.rels.iter().map(|&r| p.rels[r].name.as_str()).collect();
                println!("stratum {i}: {} ({} rules{})", names.join(", "), s.rules.len(), if s.recursive { ", recursive" } else { "" });
            }
            Ok(ExitCode::SUCCESS)
        }
        "eval" => {
            let file = f.positional.first().ok_or_else(|| Error::Usage("eval needs a FILE".into()))?;
            let p = check(&syntax::parse(&std::fs::read_to_string(file)?)?)?;
            let mut r = Reference::new();
            r.load(&p, &Database::new())?;
            let out = std::io::stdout();
            let mut out = out.lock();
            for rel in p.outputs() {
                for t in r.relation(&rel.name)? {
                    let cells: Vec<String> = t
                        .iter()
                        .zip(&rel.cols)
                        .map(|(v, ty)| match ty {
                            syntax::ColType::Sym => format!("{:?}", p.symbols.name(*v).unwrap_or("?")),
                            syntax::ColType::U64 => v.to_string(),
                        })
                        .collect();
                    writeln!(out, "{}({})", rel.name, cells.join(", "))?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        "gen" => {
            let name = f.named.get("workload").ok_or_else(|| Error::Usage("gen needs --workload".into()))?;
            let profile = Profile::by_name(&f.get("profile", "smoke"))?;
            let seed = f.num("seed", 1u64)?;
            let batches = f.num("batches", profile.batches)?;
            let out = PathBuf::from(f.get("out", "data")).join(format!("{name}-{}", profile.name));
            let mut w = build(name, &profile, seed)?;
            std::fs::create_dir_all(out.join("input"))?;
            std::fs::create_dir_all(out.join("batches"))?;
            std::fs::write(out.join("program.fm"), w.program)?;
            for (rel, r) in &w.edb.rels {
                let mut s = String::with_capacity(r.len() * 16);
                for t in r.sorted() {
                    let cells: Vec<String> = t.iter().map(u64::to_string).collect();
                    s.push_str(&cells.join("\t"));
                    s.push('\n');
                }
                std::fs::write(out.join("input").join(format!("{rel}.tsv")), s)?;
            }
            for i in 1..=batches {
                std::fs::write(out.join("batches").join(format!("{i:04}.txt")), w.stream.next_batch().to_text())?;
            }
            println!("wrote {} input facts and {batches} batches to {}", w.edb.total_tuples(), out.display());
            Ok(ExitCode::SUCCESS)
        }
        "fixtures" => {
            let ev = f.get("evaluator", "incremental");
            let results = fixtures::run_dir(Path::new(&f.get("dir", "tests/fixtures")), &ev)?;
            for r in results.iter().filter(|r| !r.pass) {
                println!("FAIL {} {}: {}", r.name, r.block, r.detail);
            }
            let passed = results.iter().filter(|r| r.pass).count();
            println!("fixtures ({ev}) score: {passed}/{}", results.len());
            write_json(f.named.get("json"), &fixtures::to_json(&results, &ev))?;
            Ok(if passed == results.len() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        "consistency" => {
            let opts = consistency::Options {
                profile: Profile::by_name(&f.get("profile", "smoke"))?,
                seed: f.num("seed", 1u64)?,
                evaluator: f.get("evaluator", "incremental"),
                threads: f.num("threads", 4usize)?,
                workloads: f.named.get("workload").map(|w| w.split(',').map(str::to_string).collect()).unwrap_or_default(),
                verbose: f.verbose,
            };
            not_eligible_banner(&opts.profile, &opts.evaluator);
            let r = consistency::run(&opts)?;
            let mut shown = 0;
            for c in r.checkpoints.iter().filter(|c| !c.pass) {
                if shown < 10 {
                    println!("FAIL {} step {}: {}", c.workload, c.step, c.detail);
                }
                shown += 1;
            }
            if shown > 10 {
                println!("... and {} more failures", shown - 10);
            }
            println!(
                "consistency ({}, {}) score: {}/{}  [{:.1}s]{}",
                r.profile,
                r.evaluator,
                r.passed(),
                r.total(),
                r.seconds,
                if r.eligible() { "" } else { "  NOT ELIGIBLE" }
            );
            write_json(f.named.get("json"), &r.to_json())?;
            Ok(if r.passed() == r.total() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        "bench" => {
            let opts = bench::Options {
                profile: Profile::by_name(&f.get("profile", "smoke"))?,
                seed: f.num("seed", 1u64)?,
                evaluator: f.get("evaluator", "incremental"),
                threads: f.num("threads", 4usize)?,
                only: f.named.get("only").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default(),
            };
            let budgets = bench::load_budgets(Path::new(&f.get("budgets", "budgets/budgets.json")))?;
            not_eligible_banner(&opts.profile, &opts.evaluator);
            let outcomes = bench::run(&budgets, &opts)?;
            let eligible = bench::eligible(&opts);
            for o in &outcomes {
                let cmp = if o.budget.direction == "min" { ">=" } else { "<=" };
                let status = match (o.measured, o.met, eligible) {
                    (None, _, _) => "MISS".to_string(),
                    (Some(_), true, true) => "MET".to_string(),
                    (Some(_), false, _) => "MISS".to_string(),
                    (Some(_), true, false) => "within limit (NOT ELIGIBLE)".to_string(),
                };
                let measured = o.measured.map_or("-".to_string(), |v| format!("{v:.3}"));
                let note = if o.note.is_empty() { String::new() } else { format!("  [{}]", o.note) };
                println!(
                    "{} {:<17} {:<9} measured {:>10} {cmp} {:<8} {status}{note}",
                    o.budget.id,
                    o.budget.metric,
                    o.budget.workload.clone().unwrap_or_default(),
                    measured,
                    o.budget.limit
                );
            }
            let met = if eligible { outcomes.iter().filter(|o| o.met).count() } else { 0 };
            println!("budgets met: {met}/{}{}", outcomes.len(), if eligible { "" } else { "  NOT ELIGIBLE" });
            write_json(f.named.get("json"), &bench::to_json(&outcomes, &opts))?;
            Ok(if met == outcomes.len() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        "serve" => {
            server::serve(&f.get("addr", "127.0.0.1:7340"), Path::new(&f.get("web", "web")))?;
            Ok(ExitCode::SUCCESS)
        }
        other => Err(Error::Usage(format!("unknown command '{other}'; try 'fm help'"))),
    }
}
