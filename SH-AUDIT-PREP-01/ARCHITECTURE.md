# ARCHITECTURE.md — Shahin compiler ownership & security as built

Read this before `EVIDENCE_MANIFEST.md`. Its single purpose is to stop the most
expensive mistake available in this repository: **treating the uncommitted
`ownership_gate.rs` as the production ownership authority.** It is not wired into
the compiler. This document describes what actually runs, what is only tested,
and what is unproven.

All line numbers were re-verified against the working tree at the baseline HEAD
listed in `README.md`. Where a historical design doc cites a different line, the
stale citation is called out in `EVIDENCE_MANIFEST.md`.

---

## 1. Process shape

Address space / driver:

```
shahin CLI  (crate `shahin`, binary target `shahin`, driver `wtd/src/main.rs`)
  │
  ├─ lexer → parser → normalizer → convert → SemanticArena
  │      (arena = canonical AST + interned pool + spans)
  │
  ├─ SemanticArena analysis  (semantic::OwnershipSystem, type checking)
  │
  ├─ TWO MUTUALLY EXCLUSIVE LOWERING PATHS
  │   ├─ DEFAULT (non-arena):  ast_to_mir.rs → MirFunction[]  + legacy checks
  │   └─ --arena (experimental): arena_to_mir::generate → MirFunction[]
  │
  ├─ MIR pass pipeline (pass_manager): canonicalize → mir-validate → opts → mir-validate
  │
  └─ mir_to_ir.rs (textual LLVM IR) → qamar (external LLVM + w64devkit gcc) → .exe
       runtime linked from wtd/src/qamar/runtime.c
```

Selection of the path is a CLI flag, not a default:

- `use_arena = raw_args.iter().any(|a| a == "--arena")` — **default is `false`**
  (`wtd/src/main.rs:783`). The arena path is entered at `main.rs:1281`
  (`// Arena AST path (experimental)`).

Consequence: any statement about "the compiler" must say which path. They enforce
different things and fail in different places.

---

## 2. Authority chain vs. what is wired

### 2.1 The contract's intended authority chain

`docs/compiler/decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` §1 freezes this
authority chain:

```
SemanticArena ──canonical facts──▶ ArenaToMir ──materialized provenance──▶
Shipping MIR ──▶ OWNERSHIP GATE (SOLE VERDICT AUTHORITY) ──▶ Accept/Reject/Unavailable
```

The gate module `wtd/src/ownership_gate.rs` (untracked, ~319 KB) implements a
pass `OwnershipForward` (`ownership_gate.rs:546`) with `evaluate`
(`:2971`), tri-state `overall_verdict` (`:966`, precedence
`Failed > Unavailable > Accept`), `pipeline_decision` (`:1001`), and
`impl Pass` (`:3279`). It writes its report to a pass-context field
`ownership_gate_report` (`pass_manager/context.rs:36`, written at
`ownership_gate.rs:3292`).

### 2.2 The decisive as-built fact: the gate is not on the pipeline

- `wtd/src/main.rs` contains **zero** references to `ownership_gate`,
  `OwnershipForward`, `GateVerdict`, `GateReport`, or `pipeline_decision`
  (verified: grep count = 0).
- `OwnershipForward` is constructed **only inside `ownership_gate.rs`** (its
  tests). No production module constructs it.
- The default pass pipeline is registered by
  `pass_manager::PassManager::register_default_pipelines`
  (`pass_manager/manager.rs:223-231`): canonicalize, mir-validate, constant-fold,
  dce, copy-propagation, mir-to-ir, gvn, licm. **The gate is not among them.**
- `pass_manager/context.rs:36` owns the `ownership_gate_report` channel, but the
  driver never reads it. The channel exists and is dead.

`semantic_arena.rs` *does* import one gate symbol — `ownership_gate::MoveTransferClass`
(`semantic_arena.rs:382,3483,3773,3815,3832,3843,3854`) — i.e. fact producers are
tagged with a gate type, but no gate verdict is ever produced or consumed.

**Therefore the "SOLE VERDICT AUTHORITY" banner in the gate header
(`ownership_gate.rs:1`) and the "CURRENTLY IMPLEMENTED: registered and run first
(`src/main.rs:830,845`)" claim in the contract freeze doc are not true of the
current tree.** The freeze doc's own cited lines (`main.rs:830,845,853-855`) do
not exist as gate call sites in the current `main.rs`. Treat all of §4.1's
`src/main.rs:8xx` citations as stale.

### 2.3 What actually enforces ownership today

**Default (non-arena) path** — the one that runs unless `--arena` is passed:

| Stage | Component | Enforcement |
|---|---|---|
| Semantic | `semantic::OwnershipSystem` (`semantic/mod.rs:5276,5742`) | errors collected into session diagnostics |
| Lowering | `ast_to_mir.rs` calls `nll::insert_automatic_drops` (584), `drop_elaboration::elaborate_drops` (587,619), `nll::validate_nll` (596,624), `region_inference::validate_region_constraints` (602,629), `borrow_check::borrow_check` → `polonius` (608,635) | produces diagnostics |
| Fatal? | `main.rs:2001-2013` (semantic errors) and `main.rs:2117-2133` (MIR/NLL errors) | `std::process::exit(1)` **unless `--force`** |
| MIR validation | `pass_manager` `mir-validate` at `main.rs:2193` and `:2255` | **warning-only** — errors are printed, not fatal (comment at `main.rs:2187-2191`) |
| MIR verification | `shahin::verifier::validate_all_at_levels` (`main.rs:2309`) | **only if `--verify <levels>`**; else absent |

The **only hard compile-time halts on the default path are the semantic/MIR
diagnostic gates at `main.rs:2001` and `main.rs:2117`.** The `borrow_check` /
`nll` / `region_inference` / `drop_elaboration` checks feed diagnostics into
those gates; the `mir_validator` pass does not.

**Arena path** (`--arena`):

| Stage | Component | Enforcement |
|---|---|---|
| Ownership | `ownership_pass::OwnershipPass` (`main.rs:1373`, fed at `:1377/1387/1403`, result printed at `:1405-1419`) | **print-only, non-fatal** |
| MIR validation | `mir_validator::validate_all_mir` (`main.rs:1501`) | **fatal** at `main.rs:1539-1545` unless `--force` |
| MIR verification | `verifier` (`main.rs:1551`) | only if `--verify`; fatal at `:1573` unless `--force` |
| MIR/NLL diagnostics | pre-existing session errors at `main.rs:1489` | fatal unless `--force` |

So on the arena path, `OwnershipPass` is advisory and ownership is not the fatal
authority; MIR structural validation is.

`--force` (`main.rs:785`) suppresses most `exit(1)` sites; codegen then continues.
`--verify <n>` (`main.rs:797-805`) is the only way to enable the multi-level MIR
verifier.

---

## 3. Provenance chain (the one dedicated surface that is wired)

`BorrowData.fact` (`mir.rs:297`), `MirMoveRecord.fact` (`mir.rs:326`),
`MirDropRecord.fact` (`mir.rs:357`) carry a `FactId` into the MIR.

Producers in `semantic_arena.rs`:
- `record_borrow_fact` — `semantic_arena.rs:3451`
- `borrow_fact_for_node` — `semantic_arena.rs:3473` (public accessor)
- `maybe_record_move_fact` — `semantic_arena.rs:3770`

This chain is uncommitted working-tree content. `git log -S "OGA-07"` yields zero
commits (stated in the freeze doc §9 and consistent with the untracked status of
`ownership_gate.rs`). It is reachable in the current tree but attested in no
commit.

---

## 4. Trust boundaries (for the security audit)

These are the places where the compilation of untrusted Shahin source crosses
into behaviour the language's type/ownership system does not semantically
guarantee. Treat all of them as audit surface.

1. **`unsafe` raw-pointer aliasing in MIR materialization.** `ArenaToMir::pool_str_intern`
   does `unsafe { &mut *(self.pool as *mut InternPool) }.intern(s)`
   (`arena_to_mir.rs:862`). The pool is borrowed immutably elsewhere in the same
   `self`; this casts away shared borrows. 190 `unsafe` occurrences exist in
   `src/` outside the vendored Rust snapshot; the largest concentrations are
   `semantic/mod.rs` (45), `unsafe_audit.rs` (28), `quality_report.rs` (20),
   `parser.rs` (13). The audit should determine whether `pool_str_intern` can
   invalidate a shared reference held across the call.

2. **Stack exhaustion / no parser recursion-depth guard.** `parser.rs` has a
   `ProgressGuard` with a progress check and a hard `MAX_PARSER_ITERATIONS =
   10_000` (`parser.rs:76,126`), but it does **not** bound recursion depth.
   Deeply nested expressions/statements can exhaust the native stack before the
   iteration cap applies. The semantic analyzer has a separate recursion guard
   at depth 200 (`semantic/mod.rs:1185`, `RecursionGuard::new(200)`) — asymmetric
   protection is itself a finding.

3. **Backend panics on missing/invalid MIR metadata.**
   `mir_to_ir.rs:2209-2220` and `:2225-2232` `panic!` when a function's canonical
   return type is absent or does not resolve in the arena. Struct fields missing
   from a layout default to offset 0 (`mir_to_ir.rs:1609` region). No guard for
   `sdiv`/`srem` by zero is emitted around `mir_to_ir.rs:7392-7394`. A panic (ICE)
   or a defaulted offset is a soundness-relevant event, not a diagnostic.

4. **Runtime ABI verification is non-enforcing.** The runtime-ABI verify block at
   `mir_to_ir.rs:455-475` prints but does not change the emitted IR.

5. **`mir_validator` does not validate casts.** `mir_type_check.rs:83-85`
   discards type mismatches it encounters rather than reporting them, so the
   type checker can be a no-op for the cases it was meant to catch.

6. **Runtime is external C.** `wtd/src/qamar/runtime.c` (~45 KB) is compiled by
   the external toolchain; it is outside every Rust-side invariant. The audit
   should decide whether runtime.c is in scope.

7. **Full compilation needs external tools.** `mir_to_ir.rs` emits textual LLVM
   IR; `qamar` drives LLVM + `w64devkit` gcc. When those tools are absent, the
   compiler prints the backend marker and then fails later. This is why the E2E
   gate fixtures assert on the backend *marker*, not exit code.

---

## 5. Explicit unknowns (do not assume)

- Whether the 58 failing gate unit tests and 4 failing E2E tests are regressions
  from a formerly-green state or were never green. The decision docs claim green;
  the current tree does not reproduce it. The freeze doc §2 itself says
  "M6 behavioral contract: NOT ESTABLISHED".
- Whether the gate being unwired is intentional (mid-refactor) or a defect.
- Whether `semantic::OwnershipSystem` (default path, fatal) and
  `ownership_pass::OwnershipPass` (arena path, advisory) agree on any invariant.
  They are separate engines.
- Whether `borrow_check`/`polonius` is reachable on the arena path at all. The
  freeze doc §7 asserts `arena_to_mir.rs` contains zero calls to
  `validate_nll`/`borrow_check`/`elaborate_drops`/`polonius`/`region_inference`.
  This package did not independently re-run that grep claim; the auditor should.
- Whether the `--force` override is acceptable in any security argument. It is
  not modeled as a trust boundary anywhere in the source.

---

## 6. Legacy / shadow / non-authority components (do not confuse with production)

| Component | Status |
|---|---|
| `wtd/src/ownership_gate.rs` | untracked; not wired; own battery 30 pass / 58 fail |
| `wtd/tests/ownership_gate_e2e_halt.rs` | untracked; 0 pass / 4 fail |
| `wtd/src/dataflow.rs`, `wtd/src/detector_nll.rs` | untracked; reference the gate only in comments |
| `wtd/tests/sh_soundness_audit.rs` | a test harness, not enforcement; one of its three tests has the assertion `finding_count == 0 \|\| true` (`:243`), i.e. cannot fail |
| `wtd/src/ownership_guard.rs`, `advanced_ownership.rs` | additional ownership-named modules; wiring not established in this package |
| `e5_*`, `e8_*`, `OGA-07` artifacts | historical; explicitly "zero authority" per freeze doc §2/§10 |

The audit must not upgrade any of these to "the ownership system" in its final
report.

---

## 7. Recommended reading order for the auditor

1. This file.
2. `BASELINE.md` — reproduce the environment and the pre-existing failures.
3. `EVIDENCE_MANIFEST.md` — per-finding paths, symbols, run commands, limitations.
4. `AUDITOR_PROMPT.md` — scope and rules of engagement.
5. Then, and only then, open the bundled sources.
