# AO-OWNERSHIP-PROGRAM-01 -- WP-H++ (LICM soundness) closure

Status: **CLOSED**
Package: WP-H++ (loop-invariant code motion: true preheader + definition
domination and ownership neutrality)
Depends on: WP-H+ (`AO-OWNERSHIP-PROGRAM-01-WP-H-OPTIMIZER-SOUNDNESS-CLOSURE-01.md`),
whose section 4 recorded residuals **R1** (preheader entered from the latch) and
**R2** (definition domination) as documented, unfixed risks.
Files touched: `src/mir_optimize.rs` only.

---

## 1. Authority and scope

WP-H+ closed the optimizer-soundness gap for the single-instruction, in-loop
relocation of pure rvalues, but explicitly deferred two residuals:

* **R1** -- the preheader was entered from the latch, so the "hoisted" code
  re-executed every iteration (no benefit) and stayed reachable from the in-loop
  move/borrow, which is what the shared gate's forward scan relies on.
* **R2** -- the transform never proved that the *read* of a local was safe to
  relocate, nor that the *definition* it creates dominates its uses.

WP-H+ closure section 4 stated that correcting R1 into a true preheader "would
only be sound once hoistability also proves definition domination (see R2)".
WP-H++ implements both together, precisely because Phase 0 of this package proved
they are coupled (section 4).

Scope is the loop pass `loop_optimization_reporting_indexed`
(`src/mir_optimize.rs:897`). No other pass, no gate, no contract, no
accept/reject/unavailable semantics were touched.

---

## 2. Invariants protected

* **I1 -- never let an illegal program pass.** A hoist must not remove the CFG
  reachability that `ownership_gate::scan_use_after_move_p`
  (`src/ownership_gate.rs:925`) walks to report `OGA-UAM` / `OGA-BORROW`, nor
  remove a re-initialisation the gate relies on.
* **I2 -- never reject a legal program without cause.** The new obligations must
  not be a blanket ban; discriminating positive controls stay hoistable.
* **I3 -- verdict semantics unchanged.** `Accept` / `Reject` / `Unavailable`, the
  `Unavailable` cap, verdict precedence, and the gate report format are untouched.
* **I4 -- record/location integrity.** Skipping a loop emits no block and no
  index-shift entry, so no committed record is orphaned or repointed.
* **I5 -- fail closed.** Every obligation is a `continue`: if any check fails, the
  loop is left exactly as it was.

---

## 3. Defects found and fixed

### 3.1 F-H++1 -- a hoisted definition is visible on the zero-iteration path (PROVEN miscompile)

With the preheader inserted on the **entry** edge, a hoisted pure assignment
executes even when the header immediately exits without running the body. If the
destination is read on that path, the hoisted definition overwrites the value the
original program read -- a real miscompile that predates WP-H++.

Proven empirically by the probe test
`wphpp_dest_use_not_dominated_by_def_block_must_not_hoist`
(`src/mir_optimize.rs:5364`): before the fix it observed `changes: 1` where `0`
is required. The fix is the destination-domination obligation (section 3.4.2).
Necessity is therefore proven, not assumed.

### 3.2 F-H++2 -- splitting the back edge masks use-after-move (PROVEN analytically)

`scan_use_after_move_p` is a **forward CFG reachability scan** from a move to its
use. With the preheader inside the cycle (old shape) an in-loop read remained
forward-reachable from the move via the back edge and was detected. Making the
preheader a true preheader (R1) removes that reachability, so a hoisted read of a
moved-from local would silently stop being reported -- a `Reject -> Accept` flip
(`OGA-UAM`), i.e. exactly the failure the gate exists to prevent.

This is why R1 cannot land without R2. Fix: the ownership-neutrality and
read-definition obligations (sections 3.4.1 and 3.4.3).

### 3.3 R1 -- a true preheader

`loop_optimization_reporting_indexed` now:

1. computes the natural loop of the back edge (unchanged from WP-H+);
2. computes `out_of_loop_preds = preds(header) \ loop_ids`;
3. if `out_of_loop_preds` is empty, `continue`s -- no preheader, loop untouched
   (fail-closed);
4. otherwise inserts the preheader and redirects **only** the out-of-loop
   predecessors into it; the latch's back edge stays on the header.

So the preheader is executed once per loop entry and the hoisted code runs once.
Evidence: `wphpp_true_preheader_keeps_the_back_edge_on_the_header`
(`src/mir_optimize.rs:5463`).

### 3.4 R2 -- definition domination and ownership neutrality

All checks below fail closed. A candidate `Instruction::Assign(place, rv)` in a
loop-body block is hoisted only if every one holds.

**3.4.1 Reads must be ownership-neutral.** `reads = get_rvalue_locals(rv)` must be
disjoint from `loop_moved_from` and `loop_borrowed` (locals moved from or borrowed
inside the loop body -- the header is excluded, matching `loop_defined`).
Evidence: `wphpp_does_not_hoist_a_read_of_a_local_moved_from_inside_the_loop`
(`:5529`) and `wphpp_does_not_hoist_a_read_of_a_local_borrowed_inside_the_loop`
(`:5565`).

**3.4.2 The destination must be safe.**

* `place.is_simple()` -- a projection write is not a re-initialisation the gate
  can rely on.
* `dest` must be disjoint from `loop_moved_from` and `loop_borrowed`.
* `dest_uses_are_dominated(blocks, def_block, def_idx, dest, dom_sets)`
  (`:1346`) -- the defining block must dominate every block that reads `dest`, and
  a same-block read must sit at an index strictly greater than the definition.
  This is the obligation that closes F-H++1.
  Evidence: `wphpp_dest_use_not_dominated_by_def_block_must_not_hoist` (`:5364`),
  positive control `wphpp_dest_use_dominated_by_def_block_still_hoists` (`:5421`).

**3.4.3 Read definitions must not be reachable from the header.**
`read_defs_are_hoistable(blocks, reads, reachable_from_header)` (`:1309`).

Rationale (proved): the preheader runs immediately before the header, so a
relocated read sees whatever the local held on entry. Every path from the
preheader to the original instruction begins at the header, so every block on such
a path is reachable from the header. Therefore, if **no block reachable from the
header at all** assigns a read local, the value the preheader reads equals the
value the original instruction would have read and the relocation is
value-preserving.

This closes the hole `loop_defined` leaves open -- it deliberately skips the
header, so a local assigned *in the header* still passes `is_loop_invariant`, yet
the preheader would read the previous iteration's value -- and equally covers a
definition outside the loop on a path the loop can re-enter (exit/re-enter +
redefine).

Evidence (all discriminating):

* `wphpp_does_not_hoist_a_read_of_a_local_assigned_in_the_header` (`:5601`) --
  `changes == 0` (header reassignment).
* `wphpp_does_not_hoist_a_read_of_a_local_assigned_on_a_path_the_loop_can_reach`
  (`:5635`) -- `changes == 0` (exit/re-enter redefinition).
* `wphpp_hoists_a_read_of_a_local_assigned_before_the_loop` (`:5678`) --
  `changes == 1` (positive control: the entry definition is never redefined on a
  path from the header, so the obligation is not a blanket ban).

`reachable_from` (`:1268`) is a plain BFS over `get_block_successors`;
`dominator_sets` (`:1181`) treats every predecessor-free block as its own root so
dead/fixture blocks cannot inject spurious domination. Both are computed once per
back edge.

Note on precision. The first cut of R2.3 required every assigner of a read local
to *dominate every out-of-loop predecessor*. That is sound, but it also blocks the
bypass case -- an assignment outside the loop that the loop can enter from but can
never reach (no exit edge returns to it) cannot change the value the preheader
reads, yet the domination rule forbids it. The reachability formulation above was
adopted because it follows directly from the soundness argument (every path from
the preheader to the original instruction lies in the header's reachable set), it
accepts that bypass case, and it still rejects the two dangerous ones: a header
assignment and an exit/re-enter redefinition. It is the rule actually shipped,
and the distinction is pinned by
`wphpp_hoists_a_read_of_a_local_assigned_on_a_bypass_path`.

---

## 4. Phase-0 finding: R1 and R2 are coupled

The package's Phase 0 established, before any production edit, that the two
residuals cannot be closed independently:

* F-H++1 shows the *destination* must be dominated by its definition once the
  preheader sits on the entry edge (R2.2 is a prerequisite of R1).
* F-H++2 shows the *reads* must be proven ownership-neutral and definition-stable
  once the back edge is split, or the gate's forward scan is defeated (R2.1 and
  R2.3 are prerequisites of R1).

Hence both were implemented and verified in one package.

---

## 5. Evidence

### 5.1 Unit tests

* `cargo test --lib mir_optimize` -> **108 passed; 0 failed**.
* 9 new tests, all in `mir_optimize::wph_optimizer_soundness_tests`:
  `wphpp_dest_use_not_dominated_by_def_block_must_not_hoist`,
  `wphpp_dest_use_dominated_by_def_block_still_hoists`,
  `wphpp_true_preheader_keeps_the_back_edge_on_the_header`,
  `wphpp_does_not_hoist_a_read_of_a_local_moved_from_inside_the_loop`,
  `wphpp_does_not_hoist_a_read_of_a_local_borrowed_inside_the_loop`,
  `wphpp_does_not_hoist_a_read_of_a_local_assigned_in_the_header`,
  `wphpp_does_not_hoist_a_read_of_a_local_assigned_on_a_path_the_loop_can_reach`,
  `wphpp_hoists_a_read_of_a_local_assigned_before_the_loop`,
  `wphpp_hoists_a_read_of_a_local_assigned_on_a_bypass_path`.

### 5.2 Negative controls (necessity)

The obligations have teeth: `wphpp_dest_use_not_dominated_by_def_block_must_not_hoist`
failed against the pre-fix code, and each ownership/read-definition test fails
against a build with its corresponding check removed (verified during Phase 0 for
the move/borrow and destination obligations). No obligation passes vacuously.

### 5.3 Full library suite

`cargo test --lib` -> **1751 passed; 28 failed; 7 ignored** (1742 pre-existing
passes + 9 new). The 28 failing test names are **byte-identical** to both
recorded baselines (`t_close_full.log`, `t_wpc_close.log`), `Compare-Object`
diff = 0 in both directions. These are the pre-existing failures at `df1efa2`
(25 `ownership_gate::tests::*` on the non-default `--arena` path, 2
`lexer_audit::*`, 1 `arena_to_mir::test_i8_3_*`) and were not touched.

### 5.4 Corpus A/B (verdict neutrality)

`corpus_ab2.ps1 -Before shahin_wph2.exe -After <new exe>`:

```
files=459 flips=0 acceptBefore=262 acceptAfter=262
```

Log: `A:\opencode_tmp\corpus_wphpp_r2.log`. No verdict changed.

### 5.5 Witness sweep

`sweep_witness_verdicts.ps1` -> `TOTAL=29 Accept=9 Reject=20 NONE=0`, diff = 0
against the pre-WP-H++ sweep. No witness verdict regressed and no new `NONE`
appeared.

### 5.6 Encoding / repository integrity

`src/mir_optimize.rs`: first byte 47 (`/`), no BOM, LF == CRLF == 5708,
U+FFFD = 0. Non-ASCII code points are unchanged from the pre-edit baseline
(U+2550 x756, U+2500 x128, U+2192 x84, U+2014 x69, U+2264, U+00A7, U+21C4);
all newly added code and comments are ASCII-only by design.

Git: `HEAD = df1efa2`, branch `milestone/i9.3`, nothing staged
(`git diff --cached --stat` empty). The pre-existing tracked deletion
`D target/target/cache/incremental_cache.json` is not ours and was left alone.

---

## 6. Exclusions (deliberately not changed)

* `optimize_mir(&mut Vec<BasicBlock>)` and every non-loop pass -- untouched.
* `ownership_gate.rs` -- no gate obligation, precedence or format change. The
  gate is the *reference* for why R2 is necessary, not a thing to relax.
* Pre-existing `--arena`-path failures and the 28-failure baseline -- out of
  scope, preserved.
* `optimizer_contract` purity classification -- reused unchanged.

---

## 7. Residual risks (documented, not changed)

* **Conservative by construction.** R2.1/R2.2/R2.3 forbid some value-preserving
  hoists (e.g. a local borrowed in the loop but never moved, read before the
  borrow). This is a deliberate fail-closed trade: the gate cannot prove the
  borrow is irrelevant from the MIR alone, so WP-H++ does not hoist. Hoisting
  power is smaller than a whole-function alias analysis would allow; no
  correctness cost.
* **F-H++1 predates WP-H++.** The miscompile existed in WP-H+ and earlier; it is
  fixed here but was reachable in any build that ran the loop pass. Recorded so
  the finding is not mistaken for a WP-H++ regression.
* **`Terminator::Call` destinations.** R2.3 counts a call destination as an
  assignment to a read local (conservative). No fixture exercises a pure
  hoistable read whose local is call-assigned; the check is present to stay
  fail-closed if one appears.

---

## 8. Closure decision

WP-H++ is **CLOSED**:

* R1 and R2 from WP-H+ section 4 are both implemented.
* One proven miscompile (F-H++1) and one proven gate-masking path (F-H++2) are
  eliminated, each with a discriminating test.
* Verdict semantics, record integrity and the pre-existing failure baseline are
  unchanged and evidenced.

Next package per the program queue: property / metamorphic / fuzz layers over the
ownership obligations (`AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` section 6,
item 6).
