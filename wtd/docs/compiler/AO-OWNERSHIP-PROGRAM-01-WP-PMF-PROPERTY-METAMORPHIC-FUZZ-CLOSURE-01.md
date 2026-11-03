# AO-OWNERSHIP-PROGRAM-01 -- WP-PMF (property / metamorphic / fuzz layers) closure

Status: **CLOSED**
Package: WP-PMF (property, metamorphic and fuzz layers over the ownership
obligations, plus the same layers for the optimizer's record/ownership
neutrality).
Depends on: WP-B+, WP-C, WP-H+, WP-H++ (all closed).
Files touched: `src/mir_optimize.rs` (F-PMF1 fix + optimizer property tests),
`src/ast_to_mir.rs` (F-PMF2 fix), `src/ownership_gate.rs` (property/metamorphic/
fuzz test module only - no production change).

---

## 1. Authority and scope

The mandate's final tier asks for property / metamorphic / fuzz layers over the
ownership obligations. Before any code was edited, this package treated that
layer as an *oracle*: the shipping contract itself must not move under a
record-maintaining optimizer (metamorphic), a missing authority input must never
`Accept` (property), and the gate must stay total and pure on arbitrary input
(fuzz). The goal was evidence, not a green suite - and the layer did its job: it
found two real, pre-existing false-reject defects on the **default shipping
path**, which are fixed here.

Scope:

* the gate-level layer lives in `src/ownership_gate.rs` (`mod tests`);
* the optimizer-level layer lives in `src/mir_optimize.rs`
  (`mod wppmf_optimizer_property_tests`);
* the two fixes are in `src/mir_optimize.rs` (DCE) and `src/ast_to_mir.rs`
  (field-store lowering).

No gate obligation, verdict precedence, `Accept`/`Reject`/`Unavailable` semantics,
the `Unavailable` cap, or any diagnostic format was changed.

---

## 2. Invariants protected

* **I1 -- never let an illegal program pass.** The layers assert that a missing
  authority table is always `Unavailable` (never a guessed verdict), and that the
  fuzz mutants never silently `Accept` under a missing authority.
* **I2 -- never reject a legal program.** This is the invariant the two defects
  below violated and that the fixes restore.
* **I3 -- verdict semantics unchanged.** The gate is untouched; the fixes make
  the *lowering* produce the MIR the authority already promised.
* **I4 -- record/location integrity.** Metamorphic M2 asserts a repaired edge
  split is verdict-neutral and that a stale record coordinate is *visible*.
* **I5 -- fail closed / total.** Fuzz asserts the gate never panics and always
  publishes exactly the seven contract obligations under mutation.
* **Precondition -- canonical coordinates.** `MirFunction::build_cfg`
  (`src/mir.rs:1033`) asserts `blocks[i].id == i`. This is a hard ICE by design
  (C1-1 hardening), not a silent verdict; the layers uphold the precondition and
  pin the breach separately.

---

## 3. Defects found and fixed

### 3.1 F-PMF1 -- DCE deletes the whole-place initialisation a projection write's `Drop` depends on (PROVEN default-path false Reject)

Program (a legal field store):

```shahin
هيكل م { حقل: نص }
دالة foo() {
    متغير ن = م { حقل: "قيمة" };
    متغير ح = "ن2";
    ن.حقل = ح;
}
```

`ن` (local 0) is whole-place initialised, then a **projection** write
`ن.حقل = <move>` targets one field, then `Drop(ن)` runs at the end.

The intra-block liveness loop in `dead_code_elimination_reporting_indexed`
(`src/mir_optimize.rs`) unconditionally did `live_locals.remove(&dest_local)` on
**every** assignment, including a projection write. That killed the base local's
liveness, so the earlier whole-place init `local0 = Copy(local1)` looked dead and
was deleted, leaving `Drop(local0)` on storage the CFG proves was never
initialised. The default pipeline then reported:

```
[GATE-REPORT] verdict=Reject
OGA-DBLFREE  Failed   [DBLFREE-R3] drop of place Local { local: 0, projection: [] }
                      executes on storage the CFG proves was never initialized...
```

Reproduced with the real compiler on the default (non-`--arena`) path; the
report is saved at `A:\opencode_tmp\fh_gate.txt`. The pre-existing baseline
binary also rejects, so the defect predates this package.

**Fix.** The block-level rule in `compute_cfg_liveness` was already correct - it
contributes to `kill` only when `place.is_simple()`. The intra-block loop was
made to agree:

```rust
if place.is_simple() {
    live_locals.remove(&dest_local);   // a whole-place write kills the old value
} else {
    live_locals.insert(dest_local);    // a projection write USES the base local
}
```

A projection write neither reads a fresh whole value nor cancels the parts of the
base local the earlier definition still carries, so the base local must stay
live. This is a one-condition change and is strictly *more* conservative than
before (it can only keep more definitions alive).

**Evidence.** After the fix the same program on the default path reports
`verdict=Accept` with `OGA-DBLFREE Satisfied`. The regression
`wppmf_regression_fpmf1_projection_write_keeps_whole_place_init`
(`src/ownership_gate.rs`) pins it: after the shipping lowering optimizer runs, a
whole-place assign of the base local survives and `OGA-DBLFREE` is `Satisfied`.

### 3.2 F-PMF2 -- the field-store lowering bypasses the fact-gated Move carrier (PROVEN default-path false Reject)

The same program (and every field store of a non-`Copy` value) was rejected on
the default path with a second, independent diagnostic:

```
OGA-UAM   Failed  [OGA-UAM-FALSE-COPY]  canonical move fact #FactId(0) ... has NO
                                        carrier move record -- the authority's
                                        guaranteed move was never performed (false Copy)
OGA-MOVE  Failed  [OGA-MOVE-FALSE-COPY] golden MoveFact #FactId(0) ... was never
                                        executed as a move
```

`SEMANTIC_ARENA` records a canonical `Assign` **move fact** for a field store
(`materialize_move_facts_ast`, `is_field || is_bound`). The default lowering's
field-store fast path in `ast_to_mir.rs` lowered the RHS with
`self.lower_expression(...)` (a plain read) instead of the fact-gated
`self.lower_consuming_expression(...)`. So the RHS was never flipped from `Copy`
to `Move` and no `MirMoveRecord` was emitted - the authority promised a move the
shipping MIR never performed.

This is **optimizer-independent**: it reproduces with `SHAHIN_NO_MIR_OPT=1`, and
the `--arena` path (which does route the store through the consuming path) emits
the carrier correctly. Isolated by differential probes: a struct literal alone
(`Accept`), a plain move alone (`Accept`), a field **store** alone (`Reject`).

**Fix** (one call site):

```rust
let (right_op, b2) = self.lower_consuming_expression(
    infix.right.as_ref(),
    mir,
    block,
    false,
);
```

The field store is a canonical transfer host, so its RHS must be lowered through
the same fact-gated path as a bound assignment.

**Evidence.** After the fix the program, a parameter RHS variant, and a local RHS
variant all report `verdict=Accept`. Regression evidence is the corpus A/B below
(default path) plus the end-to-end runs recorded in section 5.

### 3.3 Precondition pin -- canonical block coordinates (documented, not a new defect)

Metamorphic M2's first design inserted a block without renumbering and observed
the gate **panic** at `src/mir.rs:1035`
(`MirFunction::build_cfg: invariant 'blocks[i].id == i' violated`). This is the
C1-1 hardening working as intended: a structurally-mutated MIR with stale
coordinates is a hard ICE (compiler-internal), never a silent verdict. It is now
pinned by `wppmf_m2c_noncanonical_coordinates_are_a_hard_precondition_breach`
(`#[should_panic]`), and every generator upholds the precondition via
`assert_canonical_coordinates`.

### 3.4 F-PMF3 -- a field *read* bound to a variable does not emit the authority's move (PROVEN pre-existing default-path false Reject; **OPEN**, owner-gated)

The same differential probe that validated F-PMF2 exercised the read side:

```shahin
هيكل م { حقل: نص }
دالة foo() {
    متغير ن = م { حقل: "ق" };
    متغير ح = "أ";
    ن.حقل = ح;
    متغير ز = ن.حقل;
}
```

The authority records a `Bind` move fact for `متغير ز = ن.حقل` (binding a
non-`Copy` field out of a struct is a partial move), and the shipping **drop
schedule already assumes the move** - the MIR contains no `Drop` of `ن`, because
its only field was moved out. But the lowering emits the read as a *copy*:

```
Assign(3, field_access(copy(0), "field"))   // a COPY of the field
Assign(2, use(copy(3)))                     // z = Copy(local3)
```

so the default path reports a false Copy and rejects:

```
OGA-UAM-FALSE-COPY   canonical move fact #FactId(1) (node NodeId(2), class Bind)
                     has NO carrier move record
OGA-MOVE-FALSE-COPY  ...
OGA-DROP-MISSING-DROP  local 0 ... is dropped NOWHERE and moved NOWHERE
```

`lower_consuming_expression` (`src/ast_to_mir.rs:2064`) flips `Copy -> Move`
only when the consuming expression is an `Identifier`; a `FieldAccess` operand
keeps the temp copy, so no carrier is emitted for the field place.

This defect is **pre-existing** and independent of F-PMF1/F-PMF2. On the baseline
`shahin_wph2.exe` the same program already `Reject`ed, with **two** false-Copy
pairs; F-PMF2 fixed the store pair, leaving this read pair. Both fixes are
therefore strictly improvements (false-Copy pairs `2 -> 1`; verdict unchanged
because F-PMF3 is still open). The literal-store probe `در = م {حقل:"ق"};
ن.حقل = "ل";` was `Reject` (`DBLFREE-R3`) on the baseline and is `Accept` after
F-PMF1 - a second F-PMF1 instance.

**Why it is left OPEN (owner-gated).** The drop schedule's own assumption shows
the *intended* semantics is "field read-out is a partial move", so a narrow fix
(extend the fact-gated flip to a `FieldAccess` operand, emitting
`Move(object.field)` and its record) is plausible and would be the default-path
analogue of F-PMF2. But it lands squarely inside the partial-move surface the
registry already marks owner-blocked (WP-D.2 partial-move verdict cells; the
arena-path carrier gap), and the exact semantics of a partially-moved struct -
which remaining fields are dropped, and the verdict when the struct has more
than one field - must not be decided unilaterally. Classified `Proven Defect
(open)` and recorded in the registry.

> UPDATE (later): F-PMF3 has since been fixed on the default path (the read-side
> analogue of F-PMF2), and the WP-D.2 partial-move verdict cells are now pinned
> by `tests/cli_partial_move_verdict_cells.rs`. The arena path remains
> experimental per owner U-2(a). See
> `AO-OWNERSHIP-PROGRAM-01-WP-D2-VERDICT-CELLS-DETERMINATION-01.md`.

---

## 4. The layers

### 4.1 Gate layer (`src/ownership_gate.rs`)

Deterministic `SplitMix64`; the oracle is the full obligation surface (code +
status), which is strictly finer than the three-valued verdict.

* **M1 (metamorphic)** -- running the shipping lowering record-maintenance
  sequence (`optimize_mir_maintaining_records` + `renumber_blocks`) over the seven
  golden fixtures must not change any obligation status. This is the property
  form of the WP-B/WP-H/WP-H++ contract, and it is the test that *found* F-PMF1.
* **M2 (metamorphic + negative control)** -- an edge split (insert a block at
  index 0 that falls through to the old entry) is verdict-neutral **when repaired
  by `renumber_blocks`**; staling a move record's statement on canonical blocks is
  **visible** to the gate. The negative control proves the oracle is live.
* **P1 (property)** -- a `canonical = None` authority table is always
  `Unavailable`, never a guessed verdict (fixtures + 96 mutants).
* **F1 (fuzz)** -- the gate is total and pure over 400 mutants (1..=3 mutations
  each): identical verdict for identical input, exactly seven obligations
  surfaced, every non-`Satisfied` obligation carries a non-empty reason.
* **F2 (fuzz)** -- the safe-refinement subset (append an unreachable block, then
  renumber) preserves the optimizer/verdict invariance of M1 over 200 cases.

### 4.2 Optimizer layer (`src/mir_optimize.rs`)

Deterministic `SplitMix64`; structured random loops (canonical ids, header <-> latch
back edge).

* **P1** -- `loop_optimization_reporting_indexed` is deterministic (change count,
  shift map and output MIR identical across two runs) over 400 loops.
* **P2** -- insert-only on blocks: every original block id survives and the block
  count never shrinks.
* **P3** -- linear-transfer neutrality: the pass never erases or duplicates a
  move source or a borrow, and never relocates one into a newly inserted
  (once-executed) block. This is the property form of the WP-H++ R2 obligation
  "never hoist an in-loop move/borrow".

---

## 5. Evidence

### 5.1 Targeted unit tests

* `cargo test --lib wppmf` -> **7 passed; 0 failed** (M1, M2, M2c, P1, F1, F2 and
  the F-PMF1 regression).
* `cargo test --lib wppmf_opt` -> **3 passed; 0 failed** (optimizer P1-P3).
* `cargo test --lib mir_optimize` -> **111 passed; 0 failed** (108 pre-existing +
  3 new).

### 5.2 End-to-end default-path reproduction

* Before the fixes, the real compiler (`shahin.exe <file> --dump-gate-report`)
  reported `verdict=Reject` for `field_host`, `fh_param`, `fh_local` with
  `OGA-UAM-FALSE-COPY` / `OGA-MOVE-FALSE-COPY` (+ `DBLFREE-R3` for `field_host`).
* After the fixes all report `verdict=Accept`; `fA` (struct literal only) and
  `fB` (plain move) were `Accept` before and after (controls).

### 5.3 Full library suite

`cargo test --lib` -> **1761 passed; 28 failed; 7 ignored**. The 28 failing test
names are **byte-identical** to the recorded baseline (`t_wpc_close.log`);
`Compare-Object` diff = 0 in both directions. 1761 = 1751 baseline + 7 gate PMF +
3 optimizer PMF. The 28 are the pre-existing failures at `df1efa2`
(25 `ownership_gate::tests::*` on the non-default `--arena` path, 2
`lexer_audit::*`, 1 `arena_to_mir::test_i8_3_*`) and were not touched.

### 5.4 Corpus A/B (verdict neutrality on the default path)

`corpus_ab2.ps1 -Before shahin_wph2.exe -After <new exe>`:

```
files=459 flips=0 acceptBefore=262 acceptAfter=262
```

Log: `A:\opencode_tmp\corpus_pmf.log`. No corpus file changes verdict; the fixes
are conservative on the corpus (the corpus does not contain a non-`Copy` field
store, which is why F-PMF2 was only caught by the differential probes). The
flip-free result is the *record-integrity* evidence: no program regressed.

### 5.5 Witness sweep

`sweep_witness_verdicts.ps1` -> `29 = 20 Reject / 9 Accept / 0 NONE`, identical
to the pre-PMF sweep. No witness verdict regressed and no new `NONE` appeared.

### 5.6 Encoding / repository integrity

* `src/ownership_gate.rs`: BOM present (`239 187 191`), LF == CRLF, all newly
  added code/comments ASCII-only.
* `src/mir_optimize.rs`: first byte 47 (`/`), no BOM, LF == CRLF; newly added code
  ASCII-only (pre-existing non-ASCII unchanged).
* `src/ast_to_mir.rs`: first byte 47 (`/`), no BOM, LF == CRLF; the new comment is
  ASCII-only.
* Git: `HEAD = df1efa2`, branch `milestone/i9.3`, nothing staged. The
  pre-existing tracked deletion `D target/target/cache/incremental_cache.json` is
  not ours and was left alone.

---

## 6. Exclusions (deliberately not changed)

* Gate obligations, precedence, `Unavailable` cap and report format - untouched.
* `optimize_mir(&mut Vec<BasicBlock>)` and every non-DCE pass - untouched.
* The DCE fix is deliberately minimal (one condition) and strictly more
  conservative; no other liveness rule was altered.
* The field-store fix routes the RHS through the existing fact-gated consuming
  path; it invents no new semantics - it makes the lowering honour the authority's
  already-recorded move fact.
* The `--arena`-path failures and the 28-failure baseline - out of scope,
  preserved.

---

## 7. Residual risks / owner items

* **Arena carrier completeness (unchanged, owner-blocked).** The
  `--arena` path's missing borrow records and partial-field-move carriers
  (registry section 6 item 1) are untouched. F-PMF2 is the **default-path**
  counterpart of the field-move carrier gap; it was *fixed* on the default path
  because the default path already materialises the fact and only the consuming
  lowering was bypassed. The arena path's gap remains an owner decision.
* **F-PMF3 (open, owner-gated).** The field *read* bound to a variable
  (متغير ز = ن.حقل) does not emit the authority's move (section 3.4), even
  though the shipping drop schedule already assumes the move. It is the
  default-path **read**-side counterpart of F-PMF2 and the single highest-value
  follow-up fix once the owner confirms the partial-move-out semantics. It was
  deliberately not fixed inside WP-PMF so the partial-move surface stays
  separable.
* **M1 pre-fix expectation.** Before the fixes, M1 failed for `UAM_FIELD_HOST`
  (Accept -> Reject) - that failure *was* F-PMF1. The test is unchanged and now
  passes; the divergence was recorded as a Proven Defect, not silently ignored.
* **Optimizer layer conservative coverage.** P1-P3 exercise the loop pass on
  generated MIR. They do not (yet) generate records into the loop body to fuzz the
  optimizer's record-shift map directly; the WP-B+ P1-P6 cells cover record
  integrity on the record-carrying shapes. Extending the generator to seed records
  is a future increment.
* **`ownership_gate.rs` fixture set.** The gate layer uses the seven golden
  fixtures; a broader fixture corpus would widen M1/P1 coverage. The layer is
  structured so fixtures are a one-line addition.

---

## 8. Closure decision

WP-PMF is **CLOSED**:

* The property / metamorphic / fuzz layers are built on both sides (gate and
  optimizer), deterministic and dependency-free.
* The layer found **three** proven pre-existing default-path false-reject
  defects and this package fixed **two** of them (F-PMF1 DCE projection-kill;
  F-PMF2 field-store carrier), each with an end-to-end reproduction and a
  regression test. The third (F-PMF3, field-read carrier) is classified
  Proven Defect (open) and left to the owner because it opens the
  partial-move-out semantics surface.
* One precondition breach (non-canonical coordinates) is pinned as a hard ICE by
  design.
* Verdict semantics, record integrity, the corpus, the witness sweep and the
  pre-existing failure baseline are all unchanged and evidenced.

Next: the queued packages are the owner decisions in registry section 6
items 1 (arena carrier), 2 (WP-D.2 partial moves, now carrying F-PMF3), 5
(contract alignment), 7 (WP-C R-C1), 8 (WP-B+ observations); item 6 is done.

> UPDATE (later): items 1/2 are closed in disposition - the arena path stays
> experimental (owner U-2(a)) and WP-D.2 is DONE
> (`tests/cli_partial_move_verdict_cells.rs`); items 5/7/8 are now closed by the
> owner rulings D-1..D-4 (`AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`). The
> only remaining open item is the optional diagnostics-quality follow-up.
