# Factmere

Factmere is a rules engine for recursive queries that keeps its answers correct while the input changes.

You write rules like these:

```
reach(X) :- source(X).
reach(Y) :- reach(X), edge(X, Y).
unreached(X) :- node(X), !reach(X).
```

Then you load ten million edges, and after that you keep sending batches like "add these 600 edges, delete those 400". After every batch, `reach` and `unreached` must be exactly what you'd get by recomputing from scratch, but arriving in milliseconds instead of a minute.

Inserts are the easy half. Deletes are where it gets hard. Removing one edge can quietly take away the only support for thousands of derived facts. Sometimes every remaining "proof" of a fact runs in a circle through the edge you just deleted. The engine has to find exactly those facts, without walking the whole graph again. On top of that, negation turns inserts into deletes one stratum down. It all has to work on four cores in 16 GB.

## Status

This is an early starter. The language front end, the slow reference evaluator, the generators and all the scoring tools work. The incremental engine itself is mostly empty: every engine entry point returns `NotImplemented` with a task ID from [docs/TASKS.md](docs/TASKS.md).

| Area | Done | Pending |
|---|---|---|
| Language | lexer, parser, declarations and types, range restriction, stratification | arithmetic, modules, aggregates, formatter, lints |
| Reference evaluator | naive full recompute per batch, stratified negation, string columns | aggregates (FM-801), a faster parallel variant (FM-1110) |
| Engine storage | interfaces only | sorted runs with signed counts, arrangements, compaction, compression |
| Planner | none | delta-rule variants, join ordering, re-planning, multi-way joins |
| First fixpoint | none | delta evaluation, vectorised joins, spilling |
| Incremental inserts | none | propagation through recursive and negated strata |
| Incremental deletes | none | iteration history, over-delete and re-derive, giant regions |
| Aggregates | parsed, rejected with FM-801 | everything |
| Parallelism | none | partitioned joins, thread-count invariance |
| Persistence | none | checkpoints, write-ahead log, crash runner, live program changes |
| Provenance | none | why / why-not, change explanations |
| Generators | reach, points-to and bill-of-materials workloads at three sizes, update streams | two more workloads, more stream shapes |
| Runners | fixtures, consistency, bench with budgets | crash and provenance runners |
| Server and explorer | static server with loopback checks, workload list, program view | sessions, batch API, relation browser, stream player, explain view |

That works out to 13 of 178 tasks done.

## The bars

All data is generated from a seed. Only a `full` run with the incremental evaluator counts. Anything smaller prints `NOT ELIGIBLE`.

| Bar | What it checks | Today |
|---|---|---|
| Fixtures | 12 hand-checked programs, 39 checkpoints across inserts and deletes | engine 0/39 (reference 39/39) |
| Consistency | after the initial load and after each of 50 batches of 1,000 changes, every output equals a from-scratch recompute; 3 workloads at 10M input facts each | engine 0/153 (reference against itself passes at smoke, 18/18) |
| Budgets | 12 limits in `budgets/budgets.json`: first-fixpoint time, p99 batch latency (normal and delete-heavy), peak memory, 4-thread speed-up, generator speed, front-end speed | 0/12 |

Some full-scale budgets, with the reference's own numbers for comparison:

| Budget | Limit | Reference today |
|---|---|---|
| B01 reach first fixpoint | 6 s | 36 s |
| B02 points-to first fixpoint | 25 s | 18.5 min |
| B03 bill-of-materials first fixpoint | 15 s | 77 s |
| B04 reach batch p99 | 40 ms | one full recompute per batch (about 36 s) |
| B09 peak memory | 12 GB | |

The front end currently checks a generated 50,000-rule program in about 250 ms, against a 60 ms limit (B12). Generating the full reach workload takes about 5 s, against 2.5 s (B11).

## Getting started

You need Rust (cargo 1.75 or newer). The explorer also needs Node 22 with `tsc`.

```
make build
make test
./target/release/fm fixtures --evaluator reference      # 39/39
./target/release/fm fixtures                            # the engine: 0/39 today
./target/release/fm consistency --profile smoke
./target/release/fm bench --profile smoke
./target/release/fm eval tests/fixtures/tc_cycle.fm     # run any program with the reference
./target/release/fm gen --workload reach --profile medium --out data
make serve                                              # http://127.0.0.1:7340/
```

## Stack

- **Rust**, standard library only, with no crates, so it builds offline. One crate: `src/` holds the library and the `fm` binary.
- **TypeScript** for the explorer, compiled with `tsc` alone, no framework and no bundler. The server is a small HTTP/1.1 server from Rust's standard library.
- Data formats are plain text: `.fm` programs, TSV inputs and line-based batches. Reports are JSON.

## Repository map

- `src/syntax/`: the rule language
- `src/check.rs`: checking and stratification
- `src/reference.rs`: the answer key
- `src/engine/`: the incremental engine, mostly stubs
- `src/gen/`: workloads and update streams
- `src/runner/`, `src/bench/`: the bars
- `tests/fixtures/`: hand-checked programs
- `docs/`: [SPEC](docs/SPEC.md), [TESTING](docs/TESTING.md), [TASKS](docs/TASKS.md)

## Desktop limits

The target is a 4-core, 16 GB Linux machine with no GPU, and everything is sized for it.

Two caveats:
- **Full consistency runs are slow.** The reference recomputes from scratch after every batch, so a full run takes most of a day (points-to alone is about 16 hours). Use `medium` day to day; FM-1110 is about making the reference itself faster without changing what it computes.
- **Peak memory is only measured on Linux.** It reads `/proc`, so other systems report B09 as a miss.

## About this project

Factmere is an independent side project, built on personal time with personal
equipment. It was not made for, paid for by, or on behalf of any employer,
client or team, and it uses no employer's code, data or confidential
information. Every dataset in the repository is generated by the code here.
Third-party names and package licences are listed in
[docs/THIRD_PARTY.md](docs/THIRD_PARTY.md).

## License

MIT, see [LICENSE](LICENSE).
