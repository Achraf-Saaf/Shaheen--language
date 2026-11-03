# AO-MIR-RECORD-LOCATION-SYNC-1B — WP-B Closure (Lowering Optimizer Record Maintenance)

Status: **IMPLEMENTED / VERIFIED** (awaiting owner architectural review)
Work package: **WP-B (B1 + B2 + B3)** — record maintenance across every
index-removing sub-pass of the *lowering* optimizer.
Contract: `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-02.md`.
Authority: SHAHIN Ownership & Language Security Completion Mandate
(continuous execution; §2, §5-B, §5-H, §8).

---

## 1. Objective

Eliminate the **lift/optimizer false-Reject class** in which a committed
location-keyed record (`move_records`, `drop_records`, `borrows`) is left at a
**stale statement index** because a lowering-time optimizer removed an
instruction that preceded its carrier. A stale carrier is read by the gate as a
`false_move` / gap and turns a legal program into a Reject (or an illegal one
into a silent pass) — exactly the "no record may be stranded" invariant of the
1B contract.

## 2. Root cause (evidence)

Two code paths run the same nominal optimizer, but only one maintained records:

* **PassManager pipeline** (`src/pass_manager/mod.rs:88-116`): DCE via
  `dead_code_elimination_reporting_indexed` → `func.apply_dce_index_shifts(&shifts)`
  → `retire_drops` → `renumber_blocks(func)`. **Correct.**
* **Lowering** (`src/ast_to_mir.rs`, `generate_mir_from_program`): called
  `mir_optimize::optimize_mir(&mut func.blocks)` which internally ran the
  **plain** `dead_code_elimination` (`src/mir_optimize.rs`) — discarding the
  index-shift map — plus `simplification` (removes self-assignments) and
  `loop_optimization` (removes + relocates invariants). None of the three
  reported or re-anchored the location-keyed records. **Defect.**

Structural asymmetry: drop records are anchored at `S*` *after* elaboration,
while move records are committed *before* it, so moves are the exposed class.

## 3. Invariants preserved (do-not-change)

* `Accept` / `Reject` / `Unavailable` semantics, the `Unavailable` cap, verdict
  precedence, and all gate obligation/diagnostic formats — untouched.
* Record identity and provenance are **never** re-derived from the final MIR;
  only *coordinates* are shifted using an explicit per-block removal map.
* No `Move` is ever erased or relocated (C1-6 / I2).
* Retirement of unreachable-block / removed-`Drop` records stays with the
  existing caller-side `emitted_drop_ids()` diff.

## 4. Implementation

### WP-B1 — DCE
`optimize_mir_maintaining_records(func)` now runs
`dead_code_elimination_reporting_indexed` and applies the returned
`(BlockId, removed old indices)` map via `func.apply_dce_index_shifts`.

### WP-B2 — simplification
`simplification` is refactored: the body is moved to
`simplification_reporting_indexed(blocks) -> (usize, Vec<(BlockId, Vec<usize>)>)`,
which records the **old index** of every removed self-assignment.
`simplification` remains a thin wrapper (`...reporting_indexed(blocks).0`) so all
existing test call sites are unchanged.

### WP-B3 — loop optimization
`loop_optimization` is refactored into
`loop_optimization_reporting_indexed(blocks) -> (usize, Vec<(BlockId, Vec<usize>)>)`
(`loop_optimization` is a wrapper) and additionally:

* **never hoists a `Move` carrier** — the invariant test is guarded with
  `get_moved_from_locals_instr(instr).is_empty()` (C1-6 / I2); and
* reports the per-block shift map for the invariants it does remove.
* Latent-bug fix: back edges are now tracked **by block id** and re-resolved to
  indices on each iteration, so inserting a preheader for one loop no longer
  invalidates the remaining back-edge entries (the previous index-based
  bookkeeping could remove the wrong instruction or panic with ≥2 loops).

### Orchestrator + wiring
`optimize_mir_maintaining_records` runs DCE(with shifts) → in-place passes
(`constant_folding`, `constant_propagation`, `copy_propagation`) → simplification
(with shifts) → CSE → loop optimization (with shifts). The lowering call site
`src/ast_to_mir.rs` was switched from `optimize_mir(&mut func.blocks)` to
`optimize_mir_maintaining_records(func)`. `optimize_mir` is unchanged and still
serves `optimize_mir_iterative` and the certification tests.

### Files changed
* `src/mir_optimize.rs` — new orchestrator; `simplification_reporting_indexed`;
  `loop_optimization_reporting_indexed` (+ Move guard, + id-based back edges);
  3 regression tests.
* `src/ast_to_mir.rs` — call site now uses the record-maintaining optimizer.

### 4.1 Production-path audit (WP-B+ / WP-I)

Both producers of the shipping MIR were audited:

* **Lowering** (`generate_mir_from_program`) — now runs
  `optimize_mir_maintaining_records` (this WP).
* **Production driver pipeline** (`src/main.rs`: `canonicalize → mir-validate →
  constant-fold → dce → copy-propagation → gvn → licm → mir-validate`) — every
  record-mutating pass is safe:
  * `constant-fold`, `copy-propagation` — in place (no index change);
  * `dce` — reporting-indexed shifts + `retire_drops` + `renumber_blocks`;
  * `gvn` — operates on `ctx.mir_functions.clone()`, so its effect is discarded
    (effectively a no-op; cannot corrupt records);
  * `licm` — `loop_invariant_code_motion` is a no-op stub;
  * `canonicalize` — `remove_empty_blocks` renumbers/migrates; `merge_linear_blocks`
    re-anchors borrow/move/drop records with `base_offset` (N3).

Conclusion: no record hole remains on either path.

## 5. Tests

Added `mod wpb_record_sync_tests` in `src/mir_optimize.rs`:

1. `wp_b1_lowering_optimizer_shifts_move_records` — a dead assignment ahead of a
   surviving `Move` carrier is removed; the committed record must **follow** the
   carrier (1 → 0), never stay stale or be orphaned.
2. `wp_b2_simplification_reports_index_shifts` — a removed self-assignment is
   reported as `[(b0, [0])]` and the anchored record follows.
3. `wp_b3_loop_optimization_never_hoists_move_carriers` — a loop-invariant
   `Move` from an outer local is **not** hoisted, while a pure invariant is.

**Negative control (proves the tests are discriminating):** temporarily
disabling the WP-B1 shift application makes test (1) FAIL with
`left: Location { block: 0, statement: 1 }` vs
`right: Location { block: 0, statement: 0 }`. Restored afterwards.

## 6. Verification evidence

| Check | Command | Result |
| --- | --- | --- |
| Build | `cargo build` | clean, `Finished` |
| Optimizer unit tests | `cargo test --lib mir_optimize` | 84 passed / 0 failed |
| New WP-B tests | `cargo test --lib wpb_record_sync` | 3 passed / 0 failed |
| Full lib suite | `cargo test --lib` | **1716 passed / 28 failed / 7 ignored** |
| Baseline identity | compare vs recorded 28 | **identical 28 names** (25 `ownership_gate`, 2 `lexer_audit`, 1 `arena_to_mir`); 1713→1716 = +3 new |
| Move-record in-range | `c2_move_inrange.ps1 -IncludeWitness` | `files=30 checks=45 STALE=0 OOR=0` |
| Witness verdicts | `sweep_witness_verdicts.ps1` | matches every recorded `cur` verdict |
| Records A/B (witness) | `--dump-gate-records` before vs after | **byte-identical** (only exe-name differs) |
| Corpus verdict A/B | `corpus_ab.ps1` (before vs after) | `files=459 flips=0 acceptBefore=262 acceptAfter=262` |

Interpretation: the lowering optimizer is now record-consistent with the
shipping MIR, and the change is **behaviour-neutral on the current corpus**
(no record/verdict moved) — i.e. the fix closes a **structural** hole rather than
one currently exercised by any checked `.sha`. This is expected: the C1-4
pre-measurement already reported that the corpus contains almost no
non-orphaned move records.

## 7. Residual risks

* The lowering optimizer still runs `loop_optimization` on CFG with back edges;
  the Move guard makes it correctness-preserving for ownership, but the pass
  remains an unvalidated CFG restructuring. Tracked for WP-H.
* Identity retirement (`MoveId` + `retired`) remains **not built** and its
  necessity is **not** proven: no path today removes a carrier together with its
  whole block inside the lowering optimizer. The shift/orphan discipline is the
  minimal mechanism the contract requires; identity retirement stays out until a
  demonstrated need (owner rule: "do not change without proving necessity").
* `false_move = 0` on the corpus is **not** conclusive against staleness (thin
  move coverage), so this closure rests on the unit-level proof + in-range check
  + A/B neutrality, not on corpus emptiness.

## 8. Closure verdict

**WP-B: CLOSED (implemented + verified).** The lowering optimizer no longer
strands location-keyed records: every index-removing sub-pass reports an
explicit shift map that is applied to the records, `Move` carriers are never
relocated, and no verdict/record changed on the corpus or witness sets.
