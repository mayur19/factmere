# Tasks

178 tasks in 16 milestones. 13 are done; everything else is open.

Sizes: S 2, M 68, L 83, XL 25. S is a small, contained change; M touches one module; L spans modules or needs a new test bed; XL is a research-grade piece where getting it right *and* fast is the work.

A task is done when its tests pass and, where it names a runner or budget, that runner or budget agrees. IDs are stable: code refers to them in `NotImplemented` errors.

## M1 · Language and front end

The rule language as users write it.

| ID | Size | Status | Task |
|---|---|---|---|
| FM-101 | M | done | Lexer with line/column positions, comments, strings with escapes, 64-bit integer overflow errors. |
| FM-102 | M | done | Recursive-descent parser for `.decl`, `.input`, `.output`, rules, facts, negation, comparisons and aggregate syntax. |
| FM-103 | M | open | Error recovery: report every syntax error in a file (resynchronise at `.`), not only the first. |
| FM-104 | M | done | Declaration, arity and column-type checks (`u64` vs `sym`), including variables used in both kinds of column. |
| FM-105 | M | done | Range restriction: head, negated and comparison variables must be bound by a positive atom; no `_` in heads or comparisons. |
| FM-106 | M | done | Stratification from strongly connected components of the dependency graph; reject negation inside a component. |
| FM-107 | L | open | Modules: `.include`, namespaced relations, private helper relations, cycle detection between files. |
| FM-108 | L | open | Arithmetic terms (`Y = X + 1`, `*`, `-`, `/`, `%`) with checked overflow, safety analysis for computed variables, and reference support. |
| FM-109 | L | open | Composite values: tuples/records encoded into u64 columns with an interning table, usable as join keys. |
| FM-110 | M | open | Source maps from compiled slots back to source text for error messages, plans and explanations. |
| FM-111 | L | open | Program diffing: compute which rules and relations changed between two versions of a program (input to FM-1007). |
| FM-112 | M | open | Formatter `fm fmt` with stable, idempotent output; round-trip test over every fixture. |
| FM-113 | M | open | Lint pass: unused relations, rules that can never fire, accidental cross products, outputs that depend on nothing. |
| FM-114 | M | open | Input loaders: TSV/CSV files for `.input` relations (`fm eval --input DIR`), with typed parsing and line-numbered errors. |

## M2 · Engine storage

Sorted, indexed relation storage with signed counts (SPEC §5.1).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-201 | L | open | Fixed-width columnar row storage per relation with u64 columns and interned `sym` values. |
| FM-202 | L | open | Immutable sorted runs with signed multiplicities and a mutable head buffer. |
| FM-203 | M | open | Merge two runs: add counts of equal rows, drop zeros, keep sort order. |
| FM-204 | M | open | Prefix seek in a run (galloping search) returning the row range for a bound prefix. |
| FM-205 | L | open | Secondary arrangements: the same rows sorted by a column permutation, built on demand and shared between rules. |
| FM-206 | M | open | Read a relation from engine storage as a sorted snapshot (the `Evaluator::relation` path). |
| FM-207 | L | open | Run compaction policy (size-tiered) with bounded write amplification and a test that counts merges. |
| FM-208 | L | open | Memory accounting per arrangement, exposed to the planner (FM-306) and the bench (B09). |
| FM-209 | XL | open | Compressed runs: delta plus bit-packing of sorted columns with seek support; must not slow B04 by more than 10%. |
| FM-210 | M | open | Symbol table with concurrent interning and ids that stay stable across checkpoint and restore. |
| FM-211 | L | open | Trie view over sorted runs for multi-way intersection (used by FM-311). |
| FM-212 | M | open | Property tests: storage against `db::Relation` on random insert/delete/merge sequences. |

## M3 · Planner

From checked rules to join plans (SPEC §5.2).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-301 | L | open | Rule IR: atoms, filters and projections; normalisation (constant folding, duplicate atoms, trivially false comparisons). |
| FM-302 | XL | open | Delta-rule variants: one variant per body atom that can change, reading old or new versions of the other atoms so each new derivation is counted exactly once. |
| FM-303 | L | open | Filter pushdown and early projection of columns no later step needs. |
| FM-304 | M | open | Relation statistics (row count, distinct values per column, top keys) maintained under changes. |
| FM-305 | XL | open | Cost-based join ordering per delta variant from FM-304 statistics. |
| FM-306 | L | open | Arrangement selection across all rules under a memory budget. |
| FM-307 | M | open | `fm plan FILE` prints every variant with chosen order, arrangements and estimated cost. |
| FM-308 | L | open | Re-plan when statistics drift past a threshold, without losing maintained state. |
| FM-309 | L | open | Share common sub-plans between rules (same prefix of atoms and filters). |
| FM-310 | M | open | Demand transformation for queries with bound arguments, so a point query does not compute the whole relation. |
| FM-311 | XL | open | Multi-way intersection join for cyclic rule bodies (triangle-shaped joins) over FM-211 tries. |
| FM-312 | M | open | Planner regression corpus: programs with expected plan shapes, checked in tests. |

## M4 · Batch evaluation

The first fixpoint, computed over deltas only (SPEC §5.3).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-401 | XL | open | Initial fixpoint by delta evaluation over arrangements: each iteration joins only the facts new in the previous iteration. |
| FM-402 | L | open | Non-recursive strata as single-pass pipelines. |
| FM-403 | L | open | Negation against completed lower strata, including wildcard columns (existence checks). |
| FM-404 | M | open | Comparisons and constants inside plans. |
| FM-405 | L | open | Vectorised join kernels: probe a block of keys at a time. |
| FM-406 | M | open | Deduplicate derived tuples within an iteration before they enter storage. |
| FM-407 | L | open | Iteration scheduling within a recursive stratum (rule order, early exit when deltas are empty). |
| FM-408 | M | open | Progress reporting and cancellation for long fixpoints. |
| FM-409 | L | open | Spill large intermediate results during an iteration (uses FM-1003). |
| FM-410 | M | open | Engine passes the `@initial` block of all fixtures. |
| FM-411 | M | open | Engine matches the reference on every initial checkpoint at the medium profile. |
| FM-412 | L | open | Evaluate FM-108 arithmetic in engine plans. |

## M5 · Incremental inserts

Keeping answers current when facts arrive (SPEC §5.4).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-501 | XL | open | Insert propagation through non-recursive strata as signed deltas. |
| FM-502 | XL | open | Insert propagation through recursive strata: resume the fixpoint from the new deltas only. |
| FM-503 | L | open | Batch consolidation: an insert and a delete of the same fact inside a batch cancel; order inside the batch is respected. |
| FM-504 | M | open | Per-batch output diffs (inserted and deleted tuples per output relation). |
| FM-505 | L | open | Inserting into a negated relation retracts downstream facts. |
| FM-506 | M | open | All insert-only fixture steps pass. |
| FM-507 | L | open | Single-fact fast path with its own latency measurement. |
| FM-508 | L | open | Change subscription: callbacks per output relation, delivered once per batch. |
| FM-509 | M | open | Atomic batches: a batch that fails validation leaves state untouched. |
| FM-510 | L | open | Insert-heavy stream (insert ratio 0.9) at medium matches the reference on every checkpoint. |
| FM-511 | M | open | Per-stratum timings in batch statistics. |
| FM-512 | L | open | Queueing and backpressure when batches arrive faster than they propagate. |

## M6 · Deletes through recursion

The hard part: retract exactly the facts that lost their last derivation (SPEC §5.5).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-601 | L | open | Delete propagation through non-recursive strata. |
| FM-602 | L | open | Derivation counting for non-recursive rules (multiset internally, set semantics externally). |
| FM-603 | XL | open | Propagate deletions through recursive strata. |
| FM-604 | XL | open | Per-iteration derivation history for recursive strata so a deletion is replayed iteration by iteration. |
| FM-605 | L | open | Compact iteration history as it ages without breaking FM-604 replays. |
| FM-606 | L | open | Facts supported only through a broken cycle are removed (`tc_cycle` fixture, every step). |
| FM-607 | XL | open | Over-delete-then-re-derive fallback for strata whose history is too large to keep. |
| FM-608 | L | open | Choose FM-604 or FM-607 per stratum from statistics; record the choice in batch stats. |
| FM-609 | L | open | Deleting from a negated relation inserts downstream facts. |
| FM-610 | M | open | Mixed insert/delete batches with cancellations and re-inserts. |
| FM-611 | L | open | Delete-heavy stream (insert ratio 0.1) at medium matches the reference on every checkpoint. |
| FM-612 | XL | open | Deletion inside a giant reachable region (millions of nodes) without re-deriving the region. |
| FM-613 | M | open | All fixture steps pass for the engine. |
| FM-614 | L | open | Randomised differential testing: small random programs and streams against the reference, with failure shrinking. |

## M7 · Negation and strata

Change propagation across strata.

| ID | Size | Status | Task |
|---|---|---|---|
| FM-701 | L | open | Cross-stratum propagation order within one batch. |
| FM-702 | L | open | Negation with partially bound wildcard columns in the engine. |
| FM-703 | M | open | Skip strata whose inputs did not change in a batch. |
| FM-704 | L | open | Run independent strata in parallel. |
| FM-705 | L | open | Incremental anti-join arrangements. |
| FM-706 | M | open | `three_strata` and `complement` fixtures pass at every step. |
| FM-707 | L | open | Decision record (and implementation if adopted) for programs that are only stratified per tuple. |
| FM-708 | L | open | Negation-heavy stream: bom with heavy `top` churn as a separate bench row. |
| FM-709 | M | open | Unstratifiable-program errors print the cycle path through the negation. |
| FM-710 | L | open | Integrity constraints (`:- body.`) checked after every batch and reported with the violating tuples. |

## M8 · Aggregates

count, sum, min, max (SPEC §2.4).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-801 | L | open | Aggregate literals in the checker and the reference (stratified, non-recursive). |
| FM-802 | L | open | Group-key inference and safety rules for aggregates. |
| FM-803 | XL | open | Incremental count and sum with signed deltas. |
| FM-804 | XL | open | Incremental min and max with retraction (ordered multiset per group). |
| FM-805 | L | open | Aggregates over recursive relations in a later stratum. |
| FM-806 | XL | open | Recursive monotone min (shortest distances) behind a flag, with its own reference. |
| FM-807 | M | open | Eight or more hand-checked aggregate fixtures. |
| FM-808 | L | open | BOM quantity roll-up workload (quantities multiplied along paths, summed per top) in the generator. |
| FM-809 | L | open | Aggregate budgets in budgets.json with full-scale limits. |
| FM-810 | M | open | Top-k per group. |

## M9 · Parallelism

Four cores, identical answers.

| ID | Size | Status | Task |
|---|---|---|---|
| FM-901 | L | open | Worker pool; results and digests identical for any thread count. |
| FM-902 | XL | open | Hash-partitioned joins across workers. |
| FM-903 | L | open | Parallel run merging and compaction. |
| FM-904 | L | open | Parallel delta propagation inside an iteration. |
| FM-905 | M | open | Thread-count invariance test: 1, 2 and 4 threads give the same outputs. |
| FM-906 | L | open | Skew handling for hub nodes in reach (split hot keys). |
| FM-907 | M | open | Per-worker arenas for intermediate results. |
| FM-908 | L | open | Parallel generator, deterministic per chunk (needed for B11). |
| FM-909 | M | open | Speed-up harness for B10 with run-to-run variance. |
| FM-910 | L | open | Contention profiling; lock-free symbol interning on hot paths. |

## M10 · Memory and persistence

| ID | Size | Status | Task |
|---|---|---|---|
| FM-1001 | L | open | Checkpoint engine state to disk in a versioned format. |
| FM-1002 | L | open | Restore and continue streaming; results equal a run without restart. |
| FM-1003 | XL | open | Spill cold runs to disk under a memory ceiling. |
| FM-1004 | M | open | Write-ahead log of input batches with replay after a crash. |
| FM-1005 | L | open | Crash runner: stop the process at every write step of checkpoint and log, restore, compare with the reference (pass/total). |
| FM-1006 | M | open | Memory ceiling enforcement: fail with a clear error before the OS kills the process. |
| FM-1007 | XL | open | Change the program on a live engine (add/remove rules) and recompute only affected strata. |
| FM-1008 | M | open | Checkpoint format document and a malformed-input test for the reader. |
| FM-1009 | L | open | Incremental checkpoints that write only changed runs. |
| FM-1010 | M | open | Peak memory per arrangement in bench output (B09 breakdown). |

## M11 · Generators, reference and runners

The bars themselves (docs/TESTING.md).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-1101 | L | done | Seeded generators for reach, pointsto and bom at smoke, medium and full profiles. |
| FM-1102 | M | done | Update streams of real inserts and deletes with a configurable insert ratio. |
| FM-1103 | L | done | Reference evaluator: naive full recompute per batch, stratified negation. |
| FM-1104 | M | done | Fixture runner and 12 hand-checked fixtures (39 checkpoints). |
| FM-1105 | M | done | Consistency runner: pass/total per (workload, step), JSON report. |
| FM-1106 | M | done | Bench harness and budgets.json with NOT ELIGIBLE marking. |
| FM-1107 | L | open | Fourth workload: ancestry over a 10M-edge forest with re-parenting streams. |
| FM-1108 | L | open | Fifth workload: reaching definitions over generated control-flow graphs. |
| FM-1109 | M | open | More stream shapes: bursty, hot-key, and adversarial (delete the input fact with the most dependents). |
| FM-1110 | L | open | Faster reference with identical semantics (parallel naive recompute) so a full consistency run fits in an hour; differential test against the single-threaded reference. |
| FM-1111 | M | open | Runner resume from a previous JSON report. |
| FM-1112 | M | open | Script that runs smoke fixtures, consistency and bench and compares with committed baselines. |

## M12 · Server and API

Local only (SPEC §7).

| ID | Size | Status | Task |
|---|---|---|---|
| FM-1201 | M | done | Local server: static explorer, loopback Host and Origin checks, `GET /api/workloads`. |
| FM-1202 | M | open | Request bodies with size limits and JSON error responses. |
| FM-1203 | L | open | Live sessions: load a workload or program and keep an engine running. |
| FM-1204 | L | open | Batch endpoint: POST changes, receive per-output diffs. |
| FM-1205 | L | open | Lookup endpoint with bound arguments and pagination. |
| FM-1206 | L | open | Server-sent event stream of output changes. |
| FM-1207 | M | open | Session limits (memory, count) and idle cleanup. |
| FM-1208 | M | open | HTTP-level API tests. |
| FM-1209 | L | open | Explain endpoint (FM-1401). |
| FM-1210 | M | open | Machine-readable API description at `/api/schema`. |

## M13 · Explorer

TypeScript, compiled with tsc, no framework.

| ID | Size | Status | Task |
|---|---|---|---|
| FM-1301 | M | done | Explorer shell: workload list and program view. |
| FM-1302 | L | open | Program editor with highlighting and inline check errors. |
| FM-1303 | L | open | Strata and dependency graph view. |
| FM-1304 | L | open | Relation browser over millions of rows with server-side paging and a virtualised table. |
| FM-1305 | L | open | Stream player: step through batches and show per-output diffs. |
| FM-1306 | L | open | Per-batch latency timeline with per-stratum breakdown. |
| FM-1307 | XL | open | Explain view: derivation tree for a selected fact. |
| FM-1308 | M | open | Plan view (FM-307). |
| FM-1309 | L | open | Canvas view of a reach neighbourhood. |
| FM-1310 | M | open | Keyboard navigation and accessible tables. |
| FM-1311 | M | open | Headless browser tests for the explorer. |
| FM-1312 | M | open | Scroll frame budget: 60 fps in the relation browser over 10M rows. |

## M14 · Provenance

Why is this fact here, and why not that one.

| ID | Size | Status | Task |
|---|---|---|---|
| FM-1401 | XL | open | Why: a minimal-depth derivation tree for any derived fact. |
| FM-1402 | L | open | Why-not: which body atoms fail for an absent fact. |
| FM-1403 | L | open | Derivation trees stay valid across batches. |
| FM-1404 | L | open | Change explanation: why a fact disappeared in batch N. |
| FM-1405 | M | open | Brute-force derivation checker used as the provenance reference. |
| FM-1406 | L | open | Provenance runner: every explanation verified by FM-1405 (pass/total). |
| FM-1407 | M | open | `fm why` command. |
| FM-1408 | L | open | Bounded memory for provenance data. |
| FM-1409 | M | open | Export derivations as JSON and DOT. |
| FM-1410 | L | open | Estimated derivation counts per fact. |

## M15 · Budgets

One task per row of budgets/budgets.json; each is met only by an ELIGIBLE run.

| ID | Size | Status | Task |
|---|---|---|---|
| FM-1501 | XL | open | B01: reach first fixpoint at full scale within 6 s. |
| FM-1502 | XL | open | B02: points-to first fixpoint at full scale within 25 s. |
| FM-1503 | L | open | B03: bom first fixpoint at full scale within 15 s. |
| FM-1504 | XL | open | B04: reach batch p99 within 40 ms. |
| FM-1505 | XL | open | B05: points-to batch p99 within 150 ms. |
| FM-1506 | L | open | B06: bom batch p99 within 80 ms. |
| FM-1507 | XL | open | B07: delete-heavy reach batch p99 within 60 ms. |
| FM-1508 | XL | open | B08: delete-heavy points-to batch p99 within 250 ms. |
| FM-1509 | L | open | B09: peak memory across the full workloads within 12 GB. |
| FM-1510 | L | open | B10: 4-thread speed-up of at least 2.5x on points-to. |
| FM-1511 | M | open | B11: generate the full reach workload within 2.5 s (needs FM-908). |
| FM-1512 | M | open | B12: parse and check a generated 50,000-rule program within 60 ms. |

## M16 · Docs and tooling

| ID | Size | Status | Task |
|---|---|---|---|
| FM-1601 | M | open | Language reference with an example for every construct. |
| FM-1602 | M | open | Keep SPEC §5 in sync with the engine as it lands. |
| FM-1603 | S | open | Per-subcommand `fm help`. |
| FM-1604 | M | open | Example gallery: ten programs with data. |
| FM-1605 | M | open | Release packaging: static binary and explorer bundle. |
| FM-1606 | S | open | Changelog and checkpoint-format notes. |
