# AO — Ownership & Language Security Program 01

# WP-B+ — Record-Maintenance Audit of the Remaining Pipeline Passes (+ property tests)

**Status:** CLOSED — IMPLEMENTED + VERIFIED (audit + tests; **zero production changes**)
**Preceding:** WP-B (record⇄location sync), WP-H+ (optimizer soundness), WP-D inc 1 (partial-move lattice), WP-I (gate enforcement), WP-C (path-sensitivity)
**Authority:** SHAHIN — OWNERSHIP & LANGUAGE SECURITY COMPLETION MANDATE; contract §12 addendum; INV-OWN-A1–A6.
**Scope question WP-B+ answers:** *is every MIR transform that can run on committed records either maintaining those records or provably unable to mutate them — and can a future regression in either property be caught?*

WP-B/B1–B3 covered DCE, simplification and the lowering loop pass. WP-B+ audits
**the rest**: the block-merge, renumber, fold/propagate, CSE, GVN and LICM
passes, plus the *driver-level* pass manager that runs them ahead of the gate.

---

## 1. Phase-0 recovery — what the audit found (by reading shipping code)

| # | Finding | Evidence |
|---|---|---|
| F-B+1 | **A block-merging pass exists** and it is record-aware. `merge_linear_blocks` fuses a single-predecessor block into its predecessor. The fused instructions survive at `pred.len()` as the base offset, and every location-keyed record pointing into the merged-away block is **re-anchored** (`block := pred`, `statement += base_offset`) — never orphaned, because orphaning a *served* carrier would fabricate an unserved one and produce a fail-closed false Reject. | `mir_canonicalize.rs:99`, re-anchor at `141–160`, renumber at `171` |
| F-B+2 | `remove_empty_blocks` removes Goto-fork blocks and then calls `renumber_blocks`, so a record whose block vanished is **orphaned** (`statement = ORPHAN_SENTINEL`), never silently re-pointed. | `mir_canonicalize.rs:29`, call at `89` |
| F-B+3 | `renumber_blocks` migrates **all three** record kinds (`borrows`, `move_records`, `drop_records`) and orphans removed blocks. Re-verified for this package. | `mir_canonicalize.rs:511`, migrate closure `533–545` |
| F-B+4 | The fold/propagate passes are **content-only**: no `remove`/`retain`/`drain`/`append` on any instruction vector in `constant_folding`, `constant_propagation` or `copy_propagation`. `eval_constant` accepts **only** `Operand::Constant` (`_ => None`), and the map-based pair carries the C1-6 `Operand::Move → None` guards. | `mir_optimize.rs:413`, `464`, `730`, `722`, `514`, `540` |
| F-B+5 | **`common_subexpression_elimination` is a counting stub.** It iterates with an *immutable* borrow and increments `changes` for a duplicate `Assign`; it never mutates anything. That is exactly why `optimize_mir_maintaining_records` owes it no shift map — and the reason is *vacuous*, not structural. | `mir_optimize.rs:855–878`; wrapper call `1634` |
| F-B+6 | **`loop_invariant_code_motion` is a true stub** — `let _ = (func, cfg); 0`. The real LICM on the lowering path is `loop_optimization_reporting_indexed`, which carries the WP-H+ H1–H4 guards and shift reporting. | `mir_optimize.rs:1241–1245` |
| F-B+7 | **GVN runs on a discarded clone.** The pass manager clones `ctx.mir_functions`, runs `global_value_numbering` on the copy and **never writes it back** — the shipping MIR is untouched, so records cannot go stale, but the reported `changed` comes from a throwaway. | `pass_manager/mod.rs:195–201` |
| F-B+8 | **The driver runs transform passes on the real MIR, before the gate.** `canonicalize`, `mir-validate`, `constant-fold`, `dce`, `copy-propagation`, `gvn` and `licm` are executed twice in `main.rs` (two driver sites), and the gate verdict is read after them. So the record-maintenance of that pipeline is **load-bearing for the verdict**, which makes F-B+1/F-B+2/F-B+3 correctness-critical rather than incidental. | `main.rs:1663–1755` and `2214–2318`; gate at `1848` / `2412` |
| F-B+9 | The pass manager's own **DCE** wrapper maintains records to the same Stage 1A/1B discipline: shifts → explicit `retire_drops(Unreachable)` → `renumber_blocks`. | `pass_manager/mod.rs:96–116` |

**The audit conclusion is that every pass which can mutate the instruction
vector or the block list on committed records maintains them.** Four of the
eight audited passes are inert (CSE, LICM, GVN, and the clone-discarding of GVN),
and their record safety is therefore *vacuous* — which is precisely the
regression risk this package turns into a caught failure.

---

## 2. Why an inert pass is a hazard, not a comfort

An inert pass is record-safe **by accident**. Nothing in the type system or the
call site stops the next maintainer from making `common_subexpression_elimination`
actually eliminate: it is called with no shift map, so the moment it removes a
statement, every record anchored behind that statement silently goes stale —
the exact AO-MIR-RECORD-LOCATION-SYNC-1B defect class (a stale coordinate reads
as `false_copy`/`false_move` → false `Reject`).

The same reasoning applies to GVN: today it is safe only because its result is
thrown away. If it were ever written back, the whole GVN surface would mutate
committed records with no maintenance at all.

WP-B+ therefore does not merely *document* that these passes are inert — it
**pins the inertness** and, more importantly, **pins the property that would
fail if they stopped being inert without reporting shifts** (§4, P3).

---

## 3. Audit matrix (complete for the non-DCE/simplification/loop passes)

| pass | runs on the gate path | mutates insn/block vector | maintains records | basis |
|---|---|---|---|---|
| `dead_code_elimination` | yes | yes | **yes** | shifts + retire + renumber (WP-B1) |
| `simplification` | yes | yes | **yes** | shifts (WP-B2) |
| `loop_optimization_reporting_indexed` | yes | yes (remove + preheader) | **yes** | shifts + WP-H+ guards (WP-B3/H+) |
| `merge_linear_blocks` | **yes** (via `canonicalize`) | yes (fuses blocks) | **yes** | re-anchor F-B+1 → P6 |
| `remove_empty_blocks` | **yes** (via `canonicalize`) | yes (removes blocks) | **yes** | orphan via renumber F-B+2 |
| `renumber_blocks` | yes | yes (renumbers ids) | **yes** | migrate F-B+3 |
| `constant_folding` | yes | no (contents only) | n/a | F-B+4 → P4 |
| `constant_propagation` | yes | no (contents only) | n/a | F-B+4 → P4 |
| `copy_propagation` | yes | no (contents only) | n/a | F-B+4 + WP-H+ H3/H4 |
| `common_subexpression_elimination` | yes | **nothing at all** | vacuous | F-B+5 → P3 + control C |
| `global_value_numbering` | yes | clone only (discarded) | vacuous | F-B+7 |
| `loop_invariant_code_motion` | yes | **nothing** (stub) | vacuous | F-B+6 |
| `inline_small_functions`, `optimize_mir_iterative`, `certify_optimizer` | no | — | n/a | test-only callers |

`optimize_mir` (the non-maintaining variant) has **no production caller** — its
three call sites are all inside `mod tests`.

---

## 4. Property tests added (`mir_optimize.rs::wpbplus_record_integrity_property_tests`)

Every test runs the **shipping sequence** (`optimize_mir_maintaining_records`
followed by `renumber_blocks`, or `canonicalize`), not an isolated helper,
because a coordinate invariant that holds for a pass in isolation does not hold
for the lowering path.

| cell | property |
|---|---|
| **P1** | A surviving carrier record sits at the *exact* `(block, statement)` of its serving instruction after **both** a statement shift (dead assignment removed ahead of it) **and** a block-index shift (LICM inserted a preheader), and is never orphaned while its carrier exists. Witness assertions prove both shifts actually fired, so the cell cannot decay into a vacuous test. |
| **P2** | Record **count conservation**: a carrier record is never dropped by the optimizer — only re-anchored or explicitly orphaned. |
| **P3** | **The CSE hazard.** CSE reports duplicates *and removes nothing*, so no shift map is owed today. This is the forward guard: implementing the elimination without shift reporting strands every record anchored behind a removed duplicate and fails this cell (or P1). |
| **P4** | **The fold audit.** Over one pipeline: a `Copy` of a known constant *is* folded (the optimization is real), the `Move` of the same local is left byte-identical, and a `Copy` *after* the move is *not* folded (the move kills the constant map, so no later read can become a stale constant that hides a use-after-move). |
| **P5** | **Orphan discipline.** A record whose block is removed is orphaned (`ORPHAN_SENTINEL`), never silently re-pointed at a neighbour — a re-pointed record would "serve" an instruction it never described and could fabricate an `Accept`. |
| **P6** | **The `merge` audit.** After `canonicalize` fuses a linear block, the record is re-anchored onto the surviving block (`statement += base_offset`) and still names its carrier exactly. |

---

## 5. Negative controls — every cell is discriminating

Each control is a one-site mutation of production code, applied, observed, and
reverted; the tree is byte-identical afterwards (`CONTROL-` marker count = 0 in
both touched files).

| control | mutation | result |
|---|---|---|
| **A** | suppress the DCE shift application in `optimize_mir_maintaining_records` | **P1 FAILED** (record stranded at the pre-shift index). P2/P3/P4/P5 correctly unaffected. |
| **B** | suppress the record migration in `renumber_blocks` | **P1 FAILED** (record's `block` left stale after the preheader insert). |
| **B2** | replace `None => ORPHAN_SENTINEL` with a silent re-point to block 0 | **P5 FAILED** (fabricated re-point accepted). P1 correctly unaffected. |
| **C** | make `common_subexpression_elimination` actually remove duplicates, **without** reporting shifts | **P3 FAILED** — the latent hazard is caught, which is the point of the cell. |
| **D** | extend `fold_constant_with_map`'s `Copy` arm to also match `Operand::Move` | **P4 FAILED** (the `Move` was folded away). |
| **E** | suppress the `merge_linear_blocks` re-anchor | **P6 FAILED** (record left pointing into the fused-away block). |

Six controls, six distinct intended failures, no cross-talk.

---

## 6. Verification evidence

| check | result |
|---|---|
| `cargo test --lib wpbplus` | **6 passed / 0 failed** |
| `cargo test --lib` (full) | **1742 passed / 28 failed / 7 ignored** |
| pre-existing failing set | **byte-identical to baseline** (diff = 0 against both baseline logs; the 28 are the 25 arena-path gate fixtures + 2 `lexer_audit` + 1 `arena_to_mir`, all pre-existing at `df1efa2` and explicitly out of scope) |
| corpus A/B vs the WP-C-closure build | `files=459 flips=0 acceptBefore=262 acceptAfter=262` — log `A:\opencode_tmp\corpus_wpbplus2.log` |
| encoding | `mir_optimize.rs` BOM=False, CRLF 5055, 0 LF-only, U+2192/U+2500/U+2014/U+00A7 intact; `mir_canonicalize.rs` BOM=False, CRLF 762, 0 LF-only |

**Zero production changes were made in WP-B+** — every edit is inside
`#[cfg(test)]` modules. The audit found the existing maintenance correct.

---

## 7. Observations recorded for the owner (not decided here)

- **O-B+1 (false-confidence test).** `test_common_subexpression_elimination`
  asserts only `changes > 0`; it passes while the pass removes nothing. The
  pre-existing test was **left untouched** (preserve-uncommitted-work rule);
  P3 documents the true contract instead. Owner **acknowledged** (ruling D-3;
  see `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`).
- **O-B+2 (GVN's discarded clone).** `create_gvn_pass_boxed` reports `changed`
  computed on a clone that is thrown away, so the pass's telemetry claims
  optimization work the shipping MIR never received. Record-safe today; if it
  is ever written back it becomes an unmaintained mutator of committed records.
  Owner **decided** (ruling D-4): stop reporting `changed` for discarded work -
  report "no change" unless a change is actually written back. The one-line fix
  in `create_gvn_pass_boxed` is a **separate** change requiring its own bounded
  scope (no code changed here).
- **O-B+3 (fold-vs-DCE ordering).** `constant_folding` folds a constant
  `SwitchInt` into a `Goto` *after* DCE has already run, so a block made
  unreachable by that fold is never subsequently removed. This is an
  optimization miss, **not** a safety issue: unreachable code cannot execute and
  the records inside it stay coordinate-valid (P5's orphan path still applies if
  it is ever removed). Recorded, deliberately not changed.
- **O-B+4 (back-edge redirect — known, already queued).** `loop_optimization_reporting_indexed`
  redirects *all* jumps to the header, including the back edge, so the inserted
  preheader joins the loop and the hoisted code re-executes per iteration. The
  hoisted instruction is `Pure` and record-free (WP-H+ H2/H3), so re-execution
  is value-equivalent — a lost optimization, not a defect. This is WP-H++ R1,
  confirmed here and **not** re-worked in this package.
- **O-B+5 (operational).** `A:\opencode_tmp\baseline_target\debug\shahin.exe`
  predates `--dump-gate-report` and treats the flag as a *filename*, which makes
  it report `NONE` for every corpus file and silently produces a nonsense A/B
  (`acceptBefore=0`, hundreds of phantom flips). It must not be used as the
  "before" image. The A/B for this package uses `A:\opencode_tmp\shahin_wph2.exe`
  (the WP-C-closure build).

---

## 8. Residuals and queue position

| id | residual | disposition |
|---|---|---|
| R-B+1 | If CSE is ever implemented, it must report shifts like DCE/simplification/loop. | **Guarded** — P3/P1 fail on the regression. |
| R-B+2 | GVN clone-discarding (O-B+2). | **DECIDED (owner, D-4).** Stop reporting discarded work; the code fix is a separate authorization. |
| R-B+3 | False-confidence CSE test (O-B+1). | **ACKNOWLEDGED (owner, D-3).** Test left untouched; contract documented by `wpbplus_p3_*`. |
| R-B+4 | Fold-vs-DCE ordering (O-B+3). | Recorded; no action required for soundness. |

Next non-owner-blocked work per the program queue: **WP-H++** (R1 preheader /
back-edge split, R2 definition domination), then the property / metamorphic /
fuzz layers over the ownership obligations.
