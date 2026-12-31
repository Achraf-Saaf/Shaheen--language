# AO-MIR-RECORD-LOCATION-SYNC-1B — C1-4 Preliminary Measurement 01

**Type:** read-only measurement (no source changes; no git operations).
**Date basis:** tree after C1-1 (mir.rs hardening + main.rs injection fix), baseline `df1efa2`.
**Question:** is the C1-4 **statement-index half** (records left at a stale in-block
instruction index after an instruction-removing transform) actually reachable, or is
it theoretical on the current corpus?

**Bottom line:** **real structural gap, not currently triggered.** The lowering
`optimize_mir` bundle removes instructions (empirically on 28/459 files) while the
lowering caller applies **no** statement-index shift reporting — unlike the pipeline
DCE which does. Yet across the corpus **0 of 24 non-orphaned drop records** are left
at a stale/invalid statement index. Recommend a small, low-risk defensive fix (or an
explicit documented deferral).

---

## 1. Method (read-only)

Tools used (all read-only; scripts kept outside the repo in `A:\opencode_tmp\`):

- `SHAHIN_NO_MIR_OPT=1` disables **only** the lowering `optimize_mir` loop
  (`ast_to_mir.rs:6844`). Running each file with the env var set vs unset isolates
  the lowering optimizer's effect on the final MIR.
- `[GATE-BLK] fn=… id=… self_stmts=N` (main.rs:2458) gives the final per-block
  instruction count without any JSON parsing. (`MirFunction::to_json` is **not** valid
  JSON — `locals_to_json` emits `"0": {…}` inside `[…]` — so JSON parsers cannot be
  used; the gate text dump is the reliable surface.)
- `[GATE-REC-DROP]/[GATE-REC-MOVE] … block=… stmt=…` gives each record's location.
- An independent in-range checker parses the MIR text (bracket scanner) and asserts
  that the instruction at `(block, stmt)` is a `Drop(`. It was **validated for
  sensitivity**: rerunning with a `+1` index offset yields 24/24 mismatches.

### 1.1 Pass inventory — who removes instructions, and who reports shifts

| Stage | Instruction effect | Index-shift reporting |
|---|---|---|
| pipeline `constant-fold` (`mod.rs:65`) | replaces `*rvalue = folded` **in place** | n/a (no shift) |
| pipeline `copy-propagation` (`mod.rs:142`) | rewrites operands **in place** | n/a (no shift) |
| pipeline `dce` (`mod.rs:80-116`) | removes instrs+blocks | **YES** — `dead_code_elimination_reporting_indexed` → `apply_dce_index_shifts` + `retire_drops` + `renumber_blocks` |
| pipeline `gvn` (`mod.rs:196`) | clone, no block writeback | n/a |
| pipeline `licm` (`mod.rs:231` → `loop_invariant_code_motion`) | **no-op stub** (`let _=(func,cfg); 0`, `mir_optimize.rs:1068-1071`) | n/a |
| **lowering `optimize_mir`** (`mir_optimize.rs:1383`) | `dead_code_elimination` (**plain**, no reporting) + `simplification` (removes, 1159/1193) + `loop_optimization` (removes 868 + inserts block 908) | **NONE** — caller (`ast_to_mir.rs:6848-6870`) only does `emitted_drop_ids` retirement + `renumber_blocks` |

So the only instruction-removing stage that runs **without** statement-index
reporting is the **lowering `optimize_mir` bundle**, and it runs **after** records are
committed (`converter.generate_mir` at `ast_to_mir.rs:6838` precedes the optimize loop
at `6843`; `emitted_drop_ids` before/after at 6847/6857 and `retire_drops` at 6863
prove records pre-exist).

---

## 2. Findings

### F1 — `optimize_mir` is not a no-op (the gap is live, not hypothetical)

All 459 `.sha` files, final MIR compared opt-ON vs opt-OFF:

```
GLOBAL files=459 | block_count_differs=24 | instr_count_differs=28 | record_set_differs=4
```

Examples (OFF → ON): `stress_nested_expressions.sha` 89→61 instrs;
`tests\audit\003_arithmetic.sha` 55→47; `tests\fixtures\arabic_editor\arabic_operators.sha`
14→8 and 4→2 blocks. Block removal is handled by the existing retire/orphan machinery
(the 4 `record_set_differs` files — `token_stream.sha`, `b23_probe_ambig.sha`,
`b23_probe_move.sha`, `arabic_english_mixed.sha` — differ only by retire/orphan).

### F2 — records committed before the unreported transform

Records are pushed during MIR construction via the `MirFunction` builder
(`mir.rs:878 borrow`, `:885 move_record`, `:931 drop_records`) — i.e. inside
`generate_mir`, before `optimize_mir`. The lowering caller then does **only**:
emitted-Drop retirement + `renumber_blocks` (which remaps **block** ids and orphans
records whose **block** vanished) — never an **in-block statement** shift.

**Consequence (structural):** if `optimize_mir` removes a non-`Drop` instruction that
precedes a record's site inside a **surviving** block, that record is neither retired
(the Drop instruction still exists) nor orphaned (the block still exists) → its
`location.statement` would silently point at the wrong instruction. This is the C1-4
gap.

### F3 — empirically not triggered on the corpus

- Files with records: 18; non-orphaned records: 25 (24 drop + 1 move); orphaned: 4.
- **Out-of-range statements:** 0.
- **In-range correctness (drop records):** 16 files, **24 checks, 0 stale** — the
  instruction at `(block, stmt)` is a `Drop(` in every case.
- **Checker sensitivity validation:** rerun with `+1` offset → **24/24 stale**, so the
  0/24 result is a true negative, not an artifact.
- **`opt-ON` vs `opt-OFF` block counts for record-bearing surviving blocks:** 0
  shrinking (with the caveat that cross-run block-id alignment can hide cases; the
  single-run in-range check above is the robust signal).

---

## 3. Verdict & recommendation

- **C1-4 statement-index half = REAL structural gap, NOT currently observable.**
  The transform that could cause it exists and fires (28/459 files), but it does not
  (yet) strike a surviving block that carries a non-orphaned record. The existing
  orphan/retire machinery already fail-closes the *block-removal* sub-case.
- **Recommendation (low risk):** route the lowering path through the same explicit
  index-shift discipline the pipeline already uses — e.g. have the lowering
  `optimize_mir` (or its `dead_code_elimination` + `simplification` + `loop_optimization`
  steps) produce/apply a per-block instruction-shift map, or re-anchor records after
  lowering. This converts a latent silent-staleness class into the same fail-closed
  behavior as the pipeline DCE. It is defensive, not currently corpus-observable.
- **Alternative:** document an explicit deferral with the reachability argument, since
  the corpus is clean and the block-level cases are already handled.
- **Move records:** only 1 non-orphaned move record exists on the corpus; it was not
  checked at instruction granularity (drop records dominate). Recommend the fix cover
  both record kinds symmetrically.

### Limits of this measurement

- Corpus is finite (459 `.sha`); absence of a witness is not a proof of unreachability.
- The in-range checker validates "the instruction at `stmt` is a `Drop`", not "it is
  the *same* `Drop` (id+place)"; an equal-length in-place rewrite that produced a
  different `Drop` at the same index would not be caught (unlikely, and the pipeline
  DCE is the only rewriter that removes, with reporting).
- The move-record path was not instruction-checked (1 record).

### Reproduce

Scripts (outside repo): `A:\opencode_tmp\c14_global.ps1`,
`A:\opencode_tmp\c14_scan.ps1`, `A:\opencode_tmp\c14_inrange.ps1`
(`-Offset 1` for the sensitivity control).
