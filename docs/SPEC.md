# Factmere specification

This document describes what Factmere computes and how the pieces fit together. Sections marked *pending* describe the design that the open tasks in [TASKS.md](TASKS.md) build toward; everything else exists today.

## 1. Scope

Factmere evaluates programs made of rules over relations of `u64` tuples. Some relations are inputs; the rest are derived by rules that may refer to themselves. After loading a program with its input facts, callers send **batches** of input inserts and deletes. After every batch, every derived relation must be exactly what a from-scratch evaluation of the program over the current inputs would produce. The engine does as little work as it can to keep that true.

Non-goals for now: distributed execution, floating-point columns, user-defined functions, and any query language other than the rules below.

## 2. Language

### 2.1 Grammar

```
program   := item*
item      := decl | input | output | rule
decl      := ".decl" IDENT "(" [ col ("," col)* ] ")"
col       := IDENT ":" ("u64" | "sym")
input     := ".input" IDENT ("," IDENT)*
output    := ".output" IDENT ("," IDENT)*
rule      := atom [ ":-" literal ("," literal)* ] "."
literal   := atom | "!" atom | term CMP term | VAR "=" AGG [VAR] ":" "{" atom ("," atom)* "}"
atom      := IDENT "(" [ term ("," term)* ] ")"
term      := VAR | "_" | INT | STRING
CMP       := "=" | "!=" | "<" | "<=" | ">" | ">="
AGG       := "count" | "sum" | "min" | "max"
```

Identifiers that start with a lower-case letter name relations and types; identifiers that start with an upper-case letter (or `_x`) are variables; `_` alone is a wildcard. Comments run from `//` or `#` to the end of the line. Integers are unsigned 64-bit; a literal that does not fit is a syntax error. Strings support `\"`, `\\`, `\n` and `\t`.

A rule with an empty body and only constants in the head is a **fact**. Facts for `.input` relations are part of the initial input (and can be deleted by batches); facts for derived relations are fixed.

### 2.2 Types

Every column is `u64` or `sym`. `sym` values are strings interned to `u64` ids. Integers may only appear in `u64` columns and strings only in `sym` columns. A variable may not be used in both kinds of column in one rule. Comparisons on `sym` values compare ids, so only `=` and `!=` are meaningful on them.

### 2.3 Semantics

Relations are **sets**. A program's meaning is its stratified least fixpoint:

1. Relations are grouped into strongly connected components of the dependency graph (an edge from each rule head to every relation in its body).
2. A component may not depend on itself through negation; such programs are rejected.
3. Components are evaluated in dependency order. Within a component, rules are applied until no new facts appear. Negated atoms only ever refer to relations in earlier, completed components.

Every variable in the head, in a negated atom or in a comparison must also appear in a positive body atom (range restriction). Wildcards in a negated atom mean "there is no tuple with these bound columns".

### 2.4 Aggregates (*pending*, FM-801)

`N = count : { uses(T, _) }` binds `N` to the number of tuples matching the braces, grouped by the variables shared with the rest of the rule. `sum X`, `min X` and `max X` aggregate the named variable. Aggregates must be stratified: the relations inside the braces must be complete before the rule runs. Today the parser accepts this syntax and the checker returns `NotImplemented(FM-801)`.

### 2.5 Batches

A batch is an ordered list of `+rel(t...)` and `-rel(t...)` changes to `.input` relations. Changes apply in order with set semantics: inserting a present fact or deleting an absent one is a no-op, and `-e(1,2) +e(1,2)` leaves `e(1,2)` present. A batch is atomic: readers see the state before or after it, never in between. A batch that names an unknown or non-input relation, or has the wrong arity, is rejected without changing anything.

## 3. Checking

`check::check` turns a parsed program into a `CheckedProgram`:

- one `RelInfo` per declaration (name, column types, input/output flags);
- facts as `(relation, tuple)` with strings interned;
- rules compiled to `CRule`: variables become numbered slots, constants become `u64`;
- strata in evaluation order, each with its relations, its rules and whether it is recursive.

Errors carry the source line. Rules that derive into an `.input` relation are rejected so that inputs and derived facts never mix.

## 4. Data model and interfaces

- `db::Tuple` is a boxed slice of `u64`. `db::Relation` is a hash set of tuples; `db::Database` maps names to relations; `db::Batch` is a list of `Change { rel, tuple, insert }`.
- `db::digest` is a 64-bit FNV-1a over sorted tuples, used in reports.
- `engine::Evaluator` is the interface both evaluators implement:

```rust
trait Evaluator {
    fn name(&self) -> &'static str;
    fn load(&mut self, program: &CheckedProgram, edb: &Database) -> Result<()>;
    fn apply(&mut self, batch: &Batch) -> Result<()>;
    fn relation(&self, name: &str) -> Result<Vec<Tuple>>; // sorted
}
```

- `reference::Reference` recomputes everything after each batch (docs/TESTING.md §2).
- `engine::Incremental` is the engine. Today `load` returns `NotImplemented(FM-302)` from the planner.

## 5. Engine design (*pending*)

### 5.1 Storage (FM-201 .. FM-212)

Each relation is a set of immutable sorted runs of fixed-width rows with a signed count per row, plus a small mutable head. Runs merge in the background with a size-tiered policy. A secondary arrangement is the same rows sorted by a column permutation, so a lookup with any bound prefix is a range seek. The same structure holds facts (count > 0) and pending changes (any sign).

### 5.2 Planning (FM-301 .. FM-312)

Each rule becomes one variant per body atom that can change. In the variant for atom *i*, atom *i* reads the batch's delta, atoms before *i* read the new state and atoms after *i* read the old state, so each new derivation is produced exactly once. Filters run at the earliest step where their variables are bound. Join order is chosen per variant from statistics and revisited when statistics drift.

### 5.3 First fixpoint (FM-401 .. FM-412)

Delta evaluation: each iteration of a recursive stratum joins only the facts that were new in the previous iteration. Non-recursive strata run once.

### 5.4 Inserts (FM-501 .. FM-512)

A batch becomes signed deltas on input relations. Deltas flow through the plans stratum by stratum. In recursive strata the fixpoint resumes from the new deltas.

### 5.5 Deletes (FM-601 .. FM-614)

A derived fact must disappear exactly when its last derivation does, including when every remaining derivation went through a cycle the deletion broke. Two strategies, chosen per stratum:

- **Iteration history** (FM-604): keep, per recursive stratum, the derivation counts at each iteration of the fixpoint. A deletion is replayed iteration by iteration, so a fact supported only through a broken cycle loses its count at the iteration where it was first derived.
- **Over-delete and re-derive** (FM-607): remove everything that might depend on the deleted facts, then re-derive what still has support. Cheaper in memory, costlier in time.

Negation flips signs: an insert into a negated relation is a delete downstream and vice versa.

### 5.6 Parallelism (FM-901 .. FM-910)

Joins are partitioned by key hash across workers. Results must not depend on the number of threads.

## 6. Generators

See docs/TESTING.md §3. `fm gen` writes a workload to disk: `program.fm`, `input/<rel>.tsv` (one tuple per line, tab-separated) and `batches/NNNN.txt` (one `+rel v1 v2` or `-rel v1 v2` per line).

## 7. Local server and explorer

`fm serve` listens on `127.0.0.1:7340` and serves the compiled explorer from `web/`.

| Method | Path | Status |
|---|---|---|
| GET | `/api/workloads` | names and program text of the generated workloads |
| any | `/api/sessions...` | 501, pending (FM-1203) |

Requests whose `Host` is not a loopback address are refused with 403, as are requests with an `Origin` other than the server itself. Static paths with `..` or hidden segments are refused.

## 8. Files

```
src/syntax/      lexer, parser, AST
src/check.rs     checker and stratification
src/db.rs        tuples, relations, batches
src/reference.rs reference evaluator
src/engine/      incremental engine (stubs: plan, arrange, retract)
src/gen/         generators and streams
src/runner/      fixtures and consistency runners
src/bench/       bench harness
src/server.rs    local HTTP server
tests/fixtures/  hand-checked fixtures
budgets/         budgets.json
web/             explorer (TypeScript)
```
