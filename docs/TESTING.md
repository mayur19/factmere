# Testing and the bars

Factmere is judged by three runners and one budget file. Each runner prints `score: passed/total` and can write a JSON report. Only one kind of run counts: the **full** profile with the **incremental** evaluator, on the target machine (4 cores, 16 GB, Linux, no GPU). Every other run prints `NOT ELIGIBLE` and is for development only.

| Bar | Command | Counts when |
|---|---|---|
| Fixtures | `fm fixtures` | 39/39 hand-checked checkpoints |
| Consistency | `fm consistency --profile full` | 153/153 checkpoints (3 workloads × 51 steps) |
| Budgets | `fm bench --profile full` | 12/12 budgets met |

## 1. Unit tests

`cargo test --release` runs the module tests: lexer, parser, checker (including programs that must be rejected), reference evaluator, generators (determinism, sizes, streams that only change real facts), JSON, runners and server host checks.

## 2. The reference evaluator

`src/reference.rs` is the answer key. After every batch it discards all derived facts and recomputes the whole program from the current inputs: stratum by stratum, every rule is re-run against the full relations until an iteration adds nothing. It keeps no deltas, no derivation counts and no state between batches apart from the input facts.

Rules for changing it:

- It must stay obviously correct. Speed-ups are only allowed if they cannot change results and come with a differential test against the current version (FM-1110).
- It must never share code paths with the engine beyond `check` and `db`.
- If the reference and the engine disagree, the reference is assumed right until a fixture proves otherwise.

Its cost at full scale on the development machine (one recompute, single thread):

| Workload | Input facts | Recompute |
|---|---|---|
| reach | 12.0M (10M edges, 2M nodes, 16 sources) | 36 s |
| bom | 12.0M (10M containment edges, 2M parts) | 77 s |
| pointsto | 10M | 18.5 min (3.7 GB peak) |

A full consistency run therefore takes most of a day, because the reference recomputes after each of the 50 batches; points-to alone is about 16 hours. That is expected for an answer key that keeps no state, and FM-1110 exists to bring it down without changing its semantics. Run `medium` day to day (points-to recompute there is about 43 s) and `full` before claiming a bar.

## 3. Generated workloads

All data is generated from a seed (`--seed`, default 1); the same seed and profile always give identical data. There is no external data.

| Profile | reach edges | pointsto facts | bom edges | batches × size |
|---|---|---|---|---|
| smoke | 25,000 | 24,000 | 24,000 | 5 × 1,000 |
| medium | 1,000,000 | 1,000,000 | 1,000,000 | 20 × 1,000 |
| full | 10,000,000 | 10,000,000 | 10,000,000 | 50 × 1,000 |

### 3.1 reach

Reachability from 16 source nodes, and the nodes that are not reached (negation over a recursive relation). Edges are skewed: sources of edges are biased toward low ids, 70% of targets are within 100 ids of the source and 30% are random, so the graph has hubs, a giant reachable region and short paths. Streams change `edge` (95%) and `source` (5%). Deleting an edge inside the giant region is the expensive case for deletes.

### 3.2 pointsto

Inclusion-based points-to analysis with the four classic statements (address-of, copy, load, store). Facts are generated per module; each module has 24 local variables, 8 import variables and 6 heap objects. Local variables only flow among themselves and their module's objects. Import variables copy from the parent module (`module / 8`), so flow across modules follows a tree: answers stay bounded (about two derived facts per input fact) while recursion still crosses modules through chains of imports. Streams change all four input relations.

### 3.3 bom

Bill of materials over product families of 10,000 parts on six levels, with 5% of containment edges pointing into a shared pool of 5,000 standard parts. Each family has five top-level assemblies. Outputs: every part each top uses (recursive), leaf parts, and orphan parts (negation of a recursive relation). Containment edges always go one level down, so there are no cycles. Streams change `contains` (95%) and `top` (5%).

### 3.4 Streams

Every delete removes a fact that is currently present; every insert adds one that is absent. The default insert ratio is 0.6; budgets B07 and B08 use 0.1 (delete-heavy).

## 4. Fixtures

`tests/fixtures/NAME.fm` is a program; facts written for `.input` relations are the initial input. `NAME.expect` lists, after `@initial` and after each `@step`, the complete contents of every output relation:

```
@initial
reach(1)
@step -edge(2, 3) +source(4)
reach(1)
reach(4)
```

The twelve fixtures cover chains, cycles broken by deletes, negation over recursion, three strata of negation, mutual recursion, same-generation joins, constants and repeated variables, comparisons, string columns, set semantics inside a batch, points-to through stores and loads, and a small bill of materials. Every expected block was worked out by hand and then confirmed against the reference (`fm fixtures --evaluator reference` → 39/39).

## 5. Budgets

`budgets/budgets.json` holds twelve budgets. Each names a metric, a workload and a limit:

| Metric | Meaning |
|---|---|
| `initial_seconds` | wall time of `load` (first fixpoint) |
| `batch_p99_ms` | nearest-rank p99 of `apply` over the profile's batches |
| `peak_rss_gb` | peak resident memory after loading all three workloads (Linux `/proc`) |
| `speedup` | `load` time with 1 thread divided by `load` time with 4 threads |
| `generate_seconds` | time to generate the workload |
| `check_ms` | time to parse and check a generated 50,000-rule program |

`fm bench` prints `MET` only for eligible runs. A measurement inside the limit on any other run prints `within limit (NOT ELIGIBLE)` and counts as zero. A budget whose measurement fails (for example `NotImplemented`) is a `MISS`.

## 6. Running everything

```
make test
make bars                 # smoke profile
make bars PROFILE=medium
make bars PROFILE=full    # eligible; hours, mostly in the reference
```

Reports go to `results/`.
