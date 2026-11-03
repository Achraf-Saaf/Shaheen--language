# SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01

Status: DETERMINATION COMPLETE. P2 (`cli_drop_loss_injection` baseline
false-Reject, `CASE_BRANCH`) is root-caused to a **new** miscompile in the
lowering optimizer's loop-invariant code motion (LICM), specifically the
uncommitted WP-H+ rewrite `loop_optimization_reporting_indexed`. It is **not** a
gate false-Reject, **not** record-location staleness, and **not** pre-existing.

No source change is part of this determination. The one experiment it required
(disabling the LICM call to prove causality) was reverted hash-exact; see
section 6.

UPDATE: the recommended fix (section 9) was authorized and implemented in
`src/mir_optimize.rs` (a domination filter on candidate back edges) together
with a regression test. See `SH-AUDIT-DROP-IDEMPOTENCY-P2-LICM-FIX-01.md`. This
determination document itself is unchanged.

---

## 1. The open question this resolves

- `SH-AUDIT-DROP-IDEMPOTENCY-CLOSURE-01.md`, claim 13:
  "`cli_drop_loss_injection` baseline Reject is pre-existing" = **UNVERIFIED**
  (mechanism corroborated).
- `SH-AUDIT-DROP-IDEMPOTENCY-EVIDENCE-REISSUE-01.md`, section 6:
  "This is a candidate false-rejection in `CASE_BRANCH` (P2) and remains
  unresolved. Whether it is a known pre-existing condition or a new one is still
  to be decided."
- `AO-F-PMF3-REMEDIATION-01.md`, section 6.2 hypothesised a "field-scope drop
  placement relative to the if CFG".

This document decides it. Claim 13 is **refuted**; the section 6.2 hypothesis is
**refuted**.

---

## 2. Reproduction (durable)

`CASE_BRANCH` (from `tests/cli_drop_loss_injection.rs`), shown here as an
ASCII gloss (the fixture itself is Arabic, written without BOM):

```
func main() -> int { if (1 == 1) { var s = "text"; print_number(1) } return 0 }
```

Fixture written without BOM (as the test's `std::fs::write` does):
`A:\opencode_tmp\pmf3\p2\cli_whole.sha`.

| Build | Mode | Verdict |
|---|---|---|
| current (`shahin_t2`, post-Defect-2) | OPT | **Reject** -- `OGA-DBLFREE Failed`, `DBLFREE-R3` |
| current | `SHAHIN_NO_MIR_OPT=1` (skip lowering optimizer) | **Accept** |
| current, LICM call disabled (experiment, section 6) | OPT | **Accept** |
| HEAD `df1efa2` (`git archive`, pre-work) | OPT | **Unavailable** (exit 2) |

The current-code OPT capture (stdout+stderr combined) shows:

```
[GATE-REPORT] verdict=Reject
[GATE-OBL] code=OGA-DBLFREE ... status=Failed reason=1 exactly-once-destruction
           violation(s) on the shipping MIR: R1/R2/R3 concrete counter-evidence
           (1 destruction site(s) checked, 0 evidence gap(s))
[GATE-DIAG] [DBLFREE-R3] drop of place Local { local: 1, projection: [] } executes
           on storage the CFG proves was never initialized on this path
           (never-initialized destruction, R3)
[GATE-REC] fn=Some("shahin_main") locals=3 blocks=5 drop_records=3 move_records=0
[GATE-REC-DROP] place=Local { local: 1, projection: [] } ty=7 block=4 stmt=0 terminal=false
[GATE-REC-DROP] place=Local { local: 1, projection: [] } ty=7 block=6 stmt=MAX terminal=false
[GATE-REC-DROP] place=Local { local: 1, projection: [] } ty=7 block=6 stmt=MAX terminal=false
```

(`MAX` = `18446744073709551615` = `ORPHAN_SENTINEL`; those two records are the
legitimately-retired cleanup sites.)

---

## 3. Root cause: LICM false back-edge -> init relocated across branches

### 3.1 The raw (correct) shape

MIR entering the PassManager with the lowering optimizer skipped
(`SHAHIN_NO_MIR_OPT=1`, `--dump-before canonicalize`):

```
b0: [Assign(0, binop(Eq, Int(1), Int(1)))]
    SwitchInt(discr=copy(0), targets=[(1,1)], otherwise=2)
b1: [StorageLive(1), Assign(1, use(String("text")))]      <- THEN: init s
    Call(print_number, args=[Int(1)], target=4)
b2: [Assign(2, Int(0))]  Goto(3)
b3: [StorageDead..]  Return(Some(Int(0)))
b4: [Drop(1), StorageDead(1), Assign(2, Int(0))]  Goto(3)  <- THEN: drop s
b5: []  Goto(6)
b6: [StorageDead.., Drop(1), Drop(1), ..]  Return(None)
```

Then-path (b0 -> b1 -> b4) has init **and** drop. Correct, and NOOPT Accepts.

### 3.2 The shipping shape (broken)

Same dump with the lowering optimizer enabled (default OPT):

```
b0: []  SwitchInt(discr=copy(0), targets=[(1,1)], otherwise=2)
b1: [StorageLive(1)]                                      <- THEN: NO init
    Call(print_number, args=[Int(1)], target=5)
b2: []  Goto(3)
b3: [Assign(0, use(Bool(true))), Assign(1, use(String("text")))]  Goto(4)   <- ELSE: init moved here
b4: [StorageDead..]  Return(Some(Int(0)))
b5: [Drop(1), StorageDead(1)]  Goto(4)                    <- THEN: drop s
```

The initialization of `s` (`Assign(1, "text")`) has been **moved from the
then-block (b1) to the else/return block (b3)**, while its `Drop(1)` stays on
the then-path (b5). On the then-path local 1 is now `StorageLive` but never
assigned; the `Drop` therefore destroys never-initialized storage.

### 3.3 The mechanism

`loop_optimization_reporting_indexed` (`src/mir_optimize.rs:910`) is the WP-H+
natural-loop LICM rewrite. Its Phase 1 detects back edges as (verbatim intent):

```
for each block:
    for each successor target:
        if target <= block.id && target != block.id:
            record back edge (block -> target)
```

This test is **unsound**: `target <= block.id` is necessary but not sufficient
for a back edge; a real back edge also requires the target (header) to
*dominate* the source (latch). In the raw MIR, the then-path's drop block `b4`
does `Goto(3)` with `3 <= 4`, so `(4 -> 3)` is accepted as a back edge -- but
`b3` does not dominate `b4`, and there is no cycle.

The natural-loop predecessor walk then treats `b3` as the header of the bogus
loop `{0, 1, 3, 4}`:
- worklist from latch `b4`: preds(`b4`) = {1} -> insert 1; preds(1) = {0} ->
  insert 0; preds(0) = {} -> stop. `loop_ids = {3,4,1,0}`.
- header `b3`'s out-of-loop predecessor is `b2`, so a preheader is placed on
  the `b2` path.
- `Assign(1, use(String("text")))` in `b1` and the folded `Assign(0, true)` are
  loop-invariant (constant operands), so LICM hoists them into that preheader.

Net effect: the then-block's initialization is hoisted into a block that is only
on the **else/return** path (`b0 -> b2 -> preheader -> b3 -> b4`), not on the
then-path (`b0 -> b1 -> b5 -> b4`). That is the relocation observed in 3.2.

`loop_optimization_reporting_indexed` is the *only* sub-pass of
`optimize_mir_maintaining_records` that moves an instruction between basic
blocks (DCE and simplification only remove; constant-fold / constant-prop /
copy-prop / CSE rewrite in place). So the relocation must come from LICM; this
is confirmed by the controlled experiment in section 6.

---

## 4. The gate is correct, not false

`DBLFREE-R3` says "a drop executes on a place the CFG state proves was never
initialized on a structurally-reachable path." Given the MIR in 3.2, that is
**exactly true**: the shipping MIR really does drop never-initialized storage
on the then-path. The gate is doing precisely its job.

The defect is upstream: the lowering optimizer produced unsound MIR. P2 is a
false-Reject of a *valid program*, but the fault is the **miscompile**, not the
gate's verdict logic. Any fix must be in LICM, not in the gate.

(For completeness: the else-path initializes `s` and then returns without
dropping it, i.e. it leaks the allocated string; the then-path frees
uninitialized storage. Both halves are wrong.)

---

## 5. new-vs-pre-existing: NEW

`git archive HEAD` (read-only) was extracted to `A:\opencode_tmp\p2_head` and
built to `A:\opencode_tmp\p2_head_target`. Findings:

1. At HEAD the lowering path called `mir_optimize::optimize_mir`, whose
   `loop_optimization` (`mir_optimize.rs:736` at HEAD) used the **contiguous
   index range** `(header_idx+1 ..= back_edge_idx)`. For the false back-edge
   `(4 -> 3)` that range is only block index 4 -- `b1` is outside it, so HEAD's
   LICM could not relocate `s`'s init. The new
   `loop_optimization_reporting_indexed` widens the "loop" to the natural-loop
   predecessor closure, which is what sweeps in `b1`.
2. Running HEAD's compiler on the unmodified fixture gives
   `[OWNERSHIP GATE] UNAVAILABLE` (exit 2), not `Reject` with `DBLFREE-R3`.
   (HEAD predates `--dump-gate-report`; the verdict is read from the gate
   line.)

Conclusion: the specific `DBLFREE-R3` false-Reject did **not** exist at HEAD and
is introduced by the uncommitted WP-H+ `loop_optimization_reporting_indexed`.
P2 is therefore a **regression of the current (uncommitted) work**, not a
pre-existing condition.

Nuance recorded for honesty: HEAD did not *Accept* either -- it returned
`Unavailable` (HEAD's gate was more conservative). So "the baseline does not
Accept" is old; the *reason* it does not Accept now (`DBLFREE-R3` from a relocated
initialization) is new.

---

## 6. Proof: controlled LICM-disable experiment

Temporarily disabled only the LICM call inside `optimize_mir_maintaining_records`
(`src/mir_optimize.rs:1953`), built to a scratch target dir
(`A:\opencode_tmp\p2_nolicm_target`) so the shipping binary was never touched,
and ran `CASE_BRANCH` under OPT:

```
[GATE-REPORT] verdict=Accept
[GATE-OBL] code=OGA-DBLFREE ... status=Satisfied ...
[GATE-REC-DROP] place=Local { local: 1, projection: [] } block=3 stmt=0 terminal=false
```

With LICM off, the init stays on the then-path and the drop record follows it to
block 3; the case Accepts. This isolates the cause to LICM.

Restoration was verified:
- `src/mir_optimize.rs` restored from a hash-captured backup;
  `SHA256 = 7CF92D5437F76130AA8CCC23591230EAE59AD834FBA1FD8820CB33A69F3141C4`
  (matches the pre-experiment hash; the temporary marker string is absent).
- The shipping binary (`A:\opencode_tmp\shahin_t2\debug\shahin.exe`) was not
  rebuilt during the experiment and still has
  `SHA256 = FEB9C95C2AFA4ADD9F59BA96130A174AD4D0DA3D4658FE7AB885F6CB6A2F92C1`.
- D2-1 re-checked on the shipping binary: `read_fld_reinit_whole` still
  `Accept`s (`OGA-UAM`/`OGA-MOVE` Satisfied, 0 false-Move).

---

## 7. Relation to prior claims

| Claim | Source | Status after this determination |
|---|---|---|
| Baseline Reject is pre-existing | closure claim 13 | **REFUTED** -- the `DBLFREE-R3` is new (WP-H+ LICM) |
| "field-scope drop placement relative to the if CFG" | F-PMF3 sec.6.2 | **REFUTED** -- it is cross-block init relocation by LICM |
| Defect-2 fix does not change P2 | D2-5 | **STANDS** (P2 unchanged by the record re-anchor) |
| P2 independent of Fix A/B | F-PMF3 sec.6.2 revert | **CONSISTENT** (Fix A/B are drop-elaboration, not LICM) |

---

## 8. Impact

Any program whose configuration yields a block that `Goto`s to a strictly
lower-numbered block that does **not** dominate it (a very common shape: a
drop/cleanup block that jumps to a shared merge/return block with a lower id) is
liable to have loop-invariant instructions hoisted to an unrelated path. The
gate catches the drop-related instances (`DBLFREE-R3`); non-drop instances would
silently miscompile.

The PassManager's `licm` pass is a no-op stub (contract sec.6), so this defect
reaches production only through the **lowering** optimizer's LICM call.

---

## 9. Recommendation (owner decision required)

1. **Fix (recommended, small and local):** in
   `loop_optimization_reporting_indexed`, only accept `(latch -> header)` as a
   back edge when `header` dominates `latch` (a real cycle). Equivalently,
   require `header` to be in the predecessor-closure of `latch` before forming
   the natural loop. This is a bounded change in `src/mir_optimize.rs` and is a
   soundness fix, not a semantics change.
2. Retire the `loop_optimization_reporting_indexed` tests that only assert
   index shifts, and add a regression test for the `CASE_BRANCH` shape (a
   `Goto` to a lower-numbered non-dominating block must not form a loop).
3. Until then, P2 remains an **open, new, P1-adjacent miscompile** and the
   `cli_drop_loss_injection` suite remains red at its baseline assertion.

This determination does not itself change code; the fix above is proposed for
authorisation.

---

## 10. Reproducibility artifacts

Under `A:\opencode_tmp\pmf3\p2\`:

- `cli_whole.sha` -- BOM-free `CASE_BRANCH` fixture.
- `base2.{out,err}` -- current OPT Reject (`DBLFREE-R3`).
- `noopt.{out,err}` -- current NOOPT Accept.
- `nolicm.{out,err}` -- LICM-disabled OPT Accept (experiment).
- `prepm_opt.txt`, `prepm_noopt.txt` -- `--dump-before canonicalize` MIR dumps
  (sections 3.1/3.2).
- `dump_{canonicalize,constant-fold,dce,copy-propagation}.out` -- per-pass dumps
  (shows the `Assign(1,..)` present after canonicalize/constant-fold and absent
  after `dce`).
- `head_opt.{out,err}` -- HEAD compiler on the fixture: `UNAVAILABLE`.
- `mir_optimize_current_backup.rs` -- hash-verified backup used for the
  experiment restore.
- HEAD tree: `A:\opencode_tmp\p2_head\wtd` (from `git archive HEAD wtd`);
  binary `A:\opencode_tmp\p2_head_target\debug\shahin.exe`.
- No-LICM binary: `A:\opencode_tmp\p2_nolicm_target\debug\shahin.exe`.

---

## 11. Non-claims

- This is not a statement about any other fixture's verdict.
- This does not modify `Accept`/`Reject`/`Unavailable` semantics, the
  `Unavailable` cap, verdict precedence, or gate diagnostic formats.
- This does not claim the LICM domination gap is the only unsound back-edge
  consumer; it names the specific one on the `CASE_BRANCH` path.
- No git mutation was performed; `git archive` and `git show` are read-only.
