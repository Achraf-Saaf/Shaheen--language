# SH-AUDIT-DROP-IDEMPOTENCY-P2-LICM-FIX-01

Status: FIX IMPLEMENTED AND VERIFIED. This document resolves the P2 miscompile
determined in `SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01.md` by making the
lowering-optimizer loop-invariant code motion (LICM) require domination before
accepting a back edge, and by adding a regression test for the `CASE_BRANCH`
shape.

The change is a bounded soundness fix in a single file, `src/mir_optimize.rs`
(+82 lines, 0 deletions; see section 2). It does not change `Accept`/`Reject`/
`Unavailable` semantics, the `Unavailable` cap, verdict precedence, or any gate
obligation/diagnostic format.

---

## 1. Authorization

The P2 determination (`SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01.md`,
section 9) recommended a small, local soundness fix and explicitly left it "for
authorisation". The owner authorized the fix. This document records its
implementation and verification.

---

## 2. The change

Single file: `src/mir_optimize.rs`. Exactly two hunks, both additive
(`git diff --no-index` against the pre-fix backup reports `82 insertions(+)`,
`0 deletions`).

### 2.1 Fix: filter candidate back edges by domination

In `loop_optimization_reporting_indexed`, Phase 1 previously accepted any
`target <= block.id` as a back edge. After collecting candidates it now retains
only those whose target dominates the source in the original CFG:

```rust
let original_dom = dominator_sets(blocks);
back_edges.retain(|&(latch_id, header_id)| {
    original_dom
        .get(&latch_id)
        .is_some_and(|s| s.contains(&header_id))
});
```

(Inserted at `src/mir_optimize.rs:931`-`950`.) The existing
`if back_edges.is_empty() { return (0, all_shifts); }` early-out is kept, both
before the filter and again after it.

### 2.2 Regression test

New unit test `p2_forward_edge_to_lower_id_is_not_a_back_edge`
(`src/mir_optimize.rs:5228`-`5275`) in `mod wph_optimizer_soundness_tests`. Its
CFG reproduces the bug shape directly:

- block 0: `SwitchInt` to `{1, otherwise 2}`,
- block 1 (then): holds a loop-invariant `Assign(local 1, const)`, `Goto(4)`,
- block 2 (else): `Goto(3)`,
- block 3 (shared merge/return): `Return`,
- block 4 (cleanup): `Goto(3)` -- a forward edge `4 -> 3` with `3 <= 4` but with
  block 3 not dominating block 4.

Assertions: `changes == 0`, `blocks.len() == 5` (no preheader inserted), and
block 1 keeps its single `Assign` (the initialisation must stay on the then
path).

---

## 3. Why the fix is sound

- A genuine back edge in a reducible CFG has the loop header dominating its
  latch; conversely a `(latch -> header)` edge where `header` does not dominate
  `latch` cannot be part of any loop. Requiring `header` in `dom(latch)` is the
  standard, minimal back-edge test.
- The filter runs once against the **original** CFG (before any preheader is
  inserted). A header that does not dominate its latch in the original CFG never
  will after a preheader insertion, so filtering here is stable across the
  iteration that follows, and it cannot remove a real loop.
- `dominator_sets` is the same helper already used by the per-iteration hoist
  test (it treats each predecessor-free block as a root), so no new analysis is
  introduced.
- LICM is the only sub-pass of `optimize_mir_maintaining_records` that moves an
  instruction between basic blocks (DCE/simplification only remove; the
  fold/propagation/CSE sub-passes rewrite in place). The fix therefore strictly
  narrows what can be relocated, and defaults to the pre-existing (correct)
  shape when in doubt.

---

## 4. Verification

All runs use the LICM-fixed binary
`A:\opencode_tmp\shahin_t2\debug\shahin.exe`
(`SHA256 = 0658FEC2BA9E3E9B237B64C02DD9CAD2D04E2D6A1C12B34DE1238F4484C82679`).

### 4.1 The motivating case

`CASE_BRANCH` (`tests/cli_drop_loss_injection.rs`, BOM-free fixture
`A:\opencode_tmp\pmf3\p2\cli_whole.sha`), OPT:

| Build | OPT verdict |
|---|---|
| pre-fix | `Reject` -- `OGA-DBLFREE Failed`, `DBLFREE-R3` |
| post-fix | **`Accept`** -- `OGA-DBLFREE Satisfied`; drop record `block=3 stmt=0` |

### 4.2 Targeted tests

| Test | Result |
|---|---|
| `cargo test --test cli_drop_loss_injection` | **2 passed / 0 failed** (was 1 passed / 1 failed) |
| `cargo test --lib wph_` | 16 passed / 0 failed |
| `cargo test --lib p2_forward` | `p2_forward_edge_to_lower_id_is_not_a_back_edge` ... ok |
| `cargo test --lib` | 1766 passed / 28 failed / 7 ignored |

The 28 lib failures are exactly the pre-existing set (25 `ownership_gate*`, 2
`lexer_audit*`, 1 `arena_to_mir*`); the count is unchanged by this fix.

### 4.3 Defect-2 acceptance set re-checked (D2-1, D2-2, D2-12, D2-13)

Because the shipping binary changed, the Defect-2 acceptance set was re-run
against the post-LICM binary and compared to the post-Defect-2 (pre-LICM)
baseline:

- D2-1 `read_fld_reinit_whole` OPT: `Accept`; `uam_checked=2`, `false_move=0`,
  `move_false_move=0`.
- D2-2 corpus (18 fixtures x {OPT, NOOPT}): **0 verdict changes**. The three
  `NONE` rows (`read_after_whole`, `read_fld_then_whole`, `read_fld_twice`) are
  the front-end rejects that never reach the gate, unchanged.
- D2-12 reproducers (13 fixtures x {OPT, NOOPT}): **0 verdict changes**.
- D2-13: full `[GATE-STATS]` lines compared for all 18 fixtures x {OPT, NOOPT}
  = **0 differences** (all borrow/drop/move counters byte-identical).

New captures: `A:\opencode_tmp\pmf3\licmfix_{OPT,NOOPT}_<name>.{out,err}` and
`licmfix2_{OPT,NOOPT}_<name>.{out,err}`.

### 4.4 Integration suites

24 loop/array/pipeline/golden/ownership suites were run individually and all
pass (e.g. `c55_for_loops` 5, `c52_arrays` 11, `c53_structs` 5, `c54_enums` 5,
`c56_closures` 4, `c31_constant_folding_pipeline` 27, `c32_dce_pipeline` 23,
`c33_canonicalization_pipeline` 19, `c34_inlining_pipeline` 18,
`e033_mir_validator_pipeline` 9, `cross_pipeline_comparison` 1,
`stress_recursion` 8, `long_running_stress` 2, `m1_dod6_pipeline_gate` 2,
`e032_differential_parity` 8/9, `c26_differential_validation` 11,
`differential_tests` 5, `c44_llvm_executable` 25, `partial_move` 15,
`ownership_move` 3, `ownership_borrow` 5, ...).

Two suites report a failure; both are proven pre-existing (section 5).

---

## 5. Pre-existing failures (proven, not caused by this fix)

Two test targets fail at their baseline:

- `e032_differential_parity::authority_architecture_guard`
  (`tests/e032_differential_parity.rs:308`): a static source scan asserting
  `src/lib.rs`'s `check()` must not contain
  `let mut all_errors = analyzer.errors()`. That line exists at
  `src/lib.rs:474`, and `src/lib.rs` is unmodified (absent from `git status`),
  so the failure is a property of unmodified HEAD.
- `golden_test::golden_regression_llvm_tests`
  (`tests/golden_test.rs:129`): LLVM-IR golden comparison
  (`expected.ll`); 15/15 mismatch under the dummy-LLVM build environment. The
  MIR golden test (same file) passes.

Proof by controlled A/B: `src/mir_optimize.rs` was temporarily swapped to the
hash-captured pre-fix backup
(`A:\opencode_tmp\pmf3\p2\mir_optimize_current_backup.rs`,
`SHA256 = 7CF92D5437F76130AA8CCC23591230EAE59AD834FBA1FD8820CB33A69F3141C4`),
rebuilt, and both targets re-run. They fail identically at the pre-fix baseline:

```
PRE-FIX  e032_differential_parity: 8 passed; 1 failed
PRE-FIX  golden_test:              2 passed; 1 failed
POST-FIX e032_differential_parity: 8 passed; 1 failed
POST-FIX golden_test:              2 passed; 1 failed
```

The fix was then restored (section 6) and the binary rebuilt to the post-fix
hash.

---

## 6. Hashes and restore verification

- Fix delta vs pre-fix file: `git diff --no-index --stat` = `1 file changed,
  82 insertions(+)`, `0 deletions` (hunks at `@@ -929,4 +929,29 @@` and
  `@@ -5193,4 +5218,61 @@`).
- `src/mir_optimize.rs` pre-fix `SHA256 =
  7CF92D5437F76130AA8CCC23591230EAE59AD834FBA1FD8820CB33A69F3141C4`.
- `src/mir_optimize.rs` post-fix (current) `SHA256 =
  C919B5105294D7C20DCFD7A05E76CE1419CD073501947289EA6BC8B78733AC0D`.
- Shipping binary pre-fix `SHA256 =
  FEB9C95C2AFA4ADD9F59BA96130A174AD4D0DA3D4658FE7AB885F6CB6A2F92C1`.
- Shipping binary post-fix (current) `SHA256 =
  0658FEC2BA9E3E9B237B64C02DD9CAD2D04E2D6A1C12B34DE1238F4484C82679`.

After the section-5 A/B swap, `src/mir_optimize.rs` was restored from
`A:\opencode_tmp\pmf3\p2\mir_optimize_licmfixed.rs`; the restored file hash
matches the post-fix hash `C919B510...` and the rebuilt binary hash matches the
post-fix binary hash `0658FEC2...`.

---

## 7. Relation to prior claims

| Claim | Source | Status |
|---|---|---|
| P2 is a new miscompile in `loop_optimization_reporting_indexed` | P2 determination | **CONFIRMED** |
| Recommended fix: require domination before accepting a back edge | P2 determination sec.9 | **IMPLEMENTED** |
| Defect-2 fix is unaffected by the P2 fix | D2-5 | **STANDS** (D2-2/D2-12/D2-13 unchanged) |

---

## 8. Reproducibility artifacts

Under `A:\opencode_tmp\pmf3\`:

- `p2\mir_optimize_current_backup.rs` -- pre-fix file (hash in section 6).
- `p2\mir_optimize_licmfixed.rs` -- post-fix file (hash in section 6).
- `p2\licmfix_vs_backup.diff` -- unified diff of the fix.
- `p2\d21.{out,err}` -- D2-1 re-check (Accept).
- `licmfix_{OPT,NOOPT}_<name>.{out,err}` -- D2-2 corpus re-run (post-fix).
- `licmfix2_{OPT,NOOPT}_<name>.{out,err}` -- D2-12 reproducer re-run (post-fix).
- `d2f_{OPT,NOOPT}_<name>.{out,err}` -- post-Defect-2 (pre-fix) baseline.

---

## 9. Non-claims

- This does not change drop semantics (`drop_style_at`, `collect_init_states`,
  `DropStyle`, `mark_field_moved`, Fix A/B), nor `Accept`/`Reject`/`Unavailable`
  semantics, the `Unavailable` cap, verdict precedence, or gate
  obligation/diagnostic formats.
- This does not claim the domination test is the only soundness gap in the
  lowering optimizer; it closes the specific back-edge gap on the `CASE_BRANCH`
  path.
- This does not assert any other fixture's verdict beyond the re-runs recorded
  in section 4.
- No git mutation was performed; the A/B swap used file copies only, and the
  file was restored hash-exact.
