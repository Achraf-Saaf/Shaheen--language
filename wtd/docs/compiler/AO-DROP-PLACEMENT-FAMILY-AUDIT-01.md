# AO-DROP-PLACEMENT-FAMILY-AUDIT-01

**Package:** read-only audit of the drop-placement family (owner decision
2026-10-18: "audit the drop-placement family, read-only").

**Base revision:** `df1efa2` (worktree `A:\wtd\wtd`, uncommitted; no git mutation
performed).

**Status:** AUDIT COMPLETE. One defect PROVEN (false Reject of valid programs).
One observation recorded. **The audit itself changed no production code.** The
proven defect was subsequently authorized and FIXED in the follow-up package
`AO-DROP-PROJECTED-REEXPANSION-FIX-01` (see
`AO-DROP-PROJECTED-REEXPANSION-FIX-01-CLOSURE-01.md` for the implementation,
tests, and the pre-fix/post-fix corpus A/B).

**Deliverable of this package:** an evidenced diagnosis, plus a bounded scope for
the proven defect (`AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md`). The scope
was authorized by the owner on 2026-10-18 and executed as
`AO-DROP-PROJECTED-REEXPANSION-FIX-01`.

---

## 1. Mandate

Confirm or refute, by evidence, whether the F-MOVE2 defect ("a `Drop` inserted at
a stale, pre-mutation statement coordinate inside a block being mutated") was the
*only* instance of the drop-placement family, and assess the adjacent risks:

1. other producers that INSERT a `Drop` at a computed coordinate;
2. the `nll::insert_automatic_drops` "no last use" fallback branch;
3. duplicate `Drop` of the same place in one block (the observation recorded in
   `AO-F-MOVE2-NLL-DROP-INSERTION-SCOPE-01.md` section 7).

Read-only: no `src/` change, no test change, no git mutation.

---

## 2. Method

1. Enumerate every `Instruction::Drop(` construction site under `src/` and
   classify its insertion discipline (insert-at-coordinate vs append vs
   rebuild-in-place).
2. Build a parser for the VERDICT-INPUT MIR
   (`SHAHIN_DUMP_MIR_BEFORE=<path>`, written by `ast_to_mir.rs:7215` after
   lowering and after both `elaborate_drops` calls) that computes block
   reachability from the function entry and reports, per block:
   duplicate `Drop` of one local, or `Drop(l)` followed by a read of `l`.
3. Sweep the drop-relevant corpus (100 fixtures containing a string literal --
   the only way a `Drop` can be scheduled) plus targeted control-flow probes.
4. For anything flagged, verify at the MIR level (full place, projection) and
   against the gate report; then reproduce minimally and bisect against older
   build artifacts to establish pre-existence.

Artifacts (throwaway diagnostics, not repo files):

| path | purpose |
|---|---|
| `A:\opencode_tmp\drop_family_audit.py` | reachability + duplicate/drop-before-use analyser for the verdict-input MIR |
| `A:\opencode_tmp\corpus_drop_audit.py` | corpus driver (accepts `@listfile`) |
| `A:\opencode_tmp\field_dup_scan.py` | quantifies duplicate Drop groups per (function, block, local) |
| `A:\opencode_tmp\probe_gen.py`, `probe_gen2.py` | ASCII-only probe generators (Arabic via `\u` escapes, self-checked against known-good fixtures) |
| `A:\opencode_tmp\drop_relevant.txt` | the 100 drop-relevant fixtures |
| `A:\opencode_tmp\drop_audit_sweep.txt` | the full sweep log |

---

## 3. Producer inventory (question 1)

Every `Instruction::Drop(` production site and its insertion discipline:

| site | discipline | can it place a drop before a later use? |
|---|---|---|
| `nll.rs` `insert_automatic_drops` insert path | INSERT at a computed statement index | **YES (this was F-MOVE2; fixed)** |
| `nll.rs` "no last use" fallback (`:1487-1498`) | append at the first returning block | no: an append cannot precede a use in its block |
| `ast_to_mir.rs:1881` `emit_jump_scope_drops` | append (`push_instruction`) | no |
| `ast_to_mir.rs:2031` scope-exit sweep | append | no |
| `ast_to_mir.rs:3517` try/catch cleanup block | append into a fresh block | no |
| `ast_to_mir.rs:5631` / `:5654` drop-then-overwrite | append, after the RHS is lowered | no (only the degenerate `x = x`, which Rust itself rejects) |
| `ast_to_mir.rs:7116` `drop_all_active_locals` | append into a target block | no |
| `arena_to_mir.rs:976` `drop_all_active_locals` | append (arena path, experimental) | no |
| `drop_elaboration.rs:867` / `:874` `Open` expansion | rebuild each block IN PLACE with an old->new index map (`:772-898`) | no reordering; the index map is maintained |

**Conclusion (question 1).** The F-MOVE2 defect class -- "a `Drop` inserted at a
stale, pre-mutation coordinate" -- had exactly ONE instance:
`nll::insert_automatic_drops`. Every other producer appends at a block tail or
rebuilds a block in place with an explicit remap, so none of them can move a
drop earlier relative to a use. The class is CLOSED by the F-MOVE2 fix.

---

## 4. The `nll` fallback branch (question 2)

`nll.rs:1487-1498`: when a local has no recorded last use, the drop is appended at
the tail of the first returning block. An append cannot precede a use within its
own block, so this branch is structurally outside the F-MOVE2 class.

Two independent facts make it non-defective in practice:

* the appended site is the tail of a *returning* block, so there is no later use
  in that block by construction;
* `drop_style_at` at that location prunes the drop when the local is not live
  there.

The branch remains a *placement-quality* observation (it targets the first
returning block, not necessarily the local's scope end, and it does not consult
`moved_locals`); that observation is already recorded as item 2 of
`AO-DROP-B1-REMEDIATION-CONTRACT-01.md` section 1.1 and is NOT a new finding.

No probe or corpus fixture produced a false verdict attributable to this branch.

---

## 5. Duplicate `Drop` of one place in one block (question 3)

### 5.1 Procedure

For every drop-relevant fixture, and for the 8 control-flow probes, the analyser
reports any REACHABLE block containing a duplicate `Drop` of one local or a
`Drop` followed by a read of the same local.

### 5.2 Result: whole-local duplicates are confined to dead blocks

* 42 fixtures (`tests/ownership`, `tests/golden`): 33 reached MIR, 0 flagged.
* 100 drop-relevant fixtures: 39 reached MIR (the rest are rejected by the
  semantic analyzer before MIR), 1 flagged (see section 6).
* 8 control-flow probes (if/else both arms return; two moves inside an `if`;
  implicit return with two moves; `while` + return then move; move in the `else`
  arm; early return then dead move; a move in each arm; two moves in a loop
  body): 8/8 reached MIR, 0 flagged, 7 Accept.

**Selection limitation (recorded).** The 100-fixture list was selected by "the
file contains a string literal". That heuristic is INCOMPLETE: any
`is_drop`-classified type creates drops, and arrays (`\u0645\u0635\u0641\u0648\
\u0641\u0629`) are a common drop-owning field type that has nothing to do with
string literals. Under the heuristic `compiler/token_stream.sha` was not a
candidate, yet it carries 138 reachable `[OGA-DROP-DOUBLE-DROP]` diagnostics
(section 6.2). The post-fix A/B in
`AO-DROP-PROJECTED-REEXPANSION-FIX-01-CLOSURE-01.md` re-swept a broader set
(`compiler/*.sha` plus all fixture trees, 104 files) and is authoritative; the
focus-sweep counts above should be read with this limitation.

In `v_d` (the F-MOVE2 witness) the duplicate `Drop`s of a whole local live only in
blocks 1-2, which are unreachable (block 0 returns and nothing jumps to block 1).
The same shape appears in `compiler/diagnostic.sha` (whole-local pairs, dead
blocks) and `compiler/combined.sha` (dead blocks).

**Why whole-local duplicates are benign.** For a non-partially-moved local,
`transfer_instr` marks the place `Uninit` on the first `Drop` of a *simple* place
(`drop_elaboration.rs:268-273`), so at a redundant site the per-point state is
`Uninit` and `drop_style_at` returns `Dead` (`:216-224`): the redundant
whole-local sites COLLAPSE. Where they do not collapse, the block is unreachable
and `point_states` has no entry for the point, so `drop_style_at` falls through to
the conservative global `drop_style` (`:225`) which does not prune. Either way the
verdict is unaffected, because `Drop` of a *simple* place can never be scheduled
before a later use of that place.

---

## 6. DEFECT D-1 (PROVEN): projected-drop re-expansion is quadratic (false Reject)

The single flagged fixture of the focus sweep was `compiler/diagnostic.sha`.
Verification showed the duplication is REAL at the MIR level and is in REACHABLE
blocks. `diagnostic.sha` is not, however, *otherwise valid*: it ALSO carries an
independent, pre-existing `OGA-DROP-MISSING-DROP` defect (11 locals dropped
nowhere and moved nowhere), so it does not by itself isolate a clean false
Reject. The clean false-Reject witnesses are the minimal probes `s1`/`s3` below
(no missing drops, no other failing obligation).

### 6.1 Minimal reproduction

```text
\u0647\u064a\u0643\u0644 \u062b\u0644\u0627\u062b\u064a { \u0623: \u0646\u0635, \u0628: \u0646\u0635, \u062c: \u0646\u0635 }
\u062f\u0627\u0644\u0629 foo() -> \u0639\u062f\u062f {
    \u0645\u062a\u063a\u064a\u0631 \u0643 = \u062b\u0644\u0627\u062b\u064a { \u0623: "\u0633", \u0628: "\u0635", \u062c: "\u0639" }
    \u0645\u062a\u063a\u064a\u0631 \u0639 = \u0643.\u0623
    \u0631\u062c\u0639 0
}
```

(ASCII rendering: `struct triple { a: text, b: text, c: text }`; `k = triple{ a:
"s", b: "s2", c: "s3" }`; `o = k.a` -- a partial move of field 0; `return 0`.)

Semantics are sound: `o` destroys field 0, and the residual fields `b`, `c` must
be destroyed once each. The compiler REJECTS it:

```text
[GATE-REPORT] verdict=Reject
[GATE-OBL] code=OGA-DROP name=drop correctness status=Failed
    reason=2 drop-scheduling violation(s): ... (5 drop site(s) checked, 0 evidence gap(s))
[GATE-OBL] code=OGA-DBLFREE name=double-free status=Failed
[GATE-DIAG] [OGA-DROP-DOUBLE-DROP] double-drop: place Local { local: 0, projection: [Field(1)] }
    dropped again at block 0 stmt 8 with no intervening reinit (AC-DROP-I-5 / OAD-D-5a)
[GATE-DIAG] [OGA-DROP-DOUBLE-DROP] double-drop: place Local { local: 0, projection: [Field(2)] }
    dropped again at block 0 stmt 9 with no intervening reinit (AC-DROP-I-5 / OAD-D-5a)
```

### 6.2 The law: reachable duplicates = R*R

R = the number of RESIDUAL (non-moved) drop-owning fields of the partially-moved
local.

| probe | struct shape | moved fields | R | drops of the residual fields in the reachable block | law | verdict |
|---|---|---|---|---|---|---|
| s2 | 2 drop fields | 1 | 1 | 1 | 1*1 | Accept |
| s1 | 3 drop fields | 1 | 2 | 4 | 2*2 | **Reject** |
| s3 | 4 drop fields | 1 | 3 | 9 | 3*3 | **Reject** |
| s4 | 3 drop fields | 0 (not partially moved) | - | 1 (whole local) | - | Accept |

The quadratic law is what makes the mechanism identifiable: a single expansion
would give R (linear) and a triple application would give R*R*R (8 and 27); the
measurements are exactly 4 and 9, i.e. TWO applications. The code has exactly two
`elaborate_drops` calls (section 6.3).

Confirmed on real corpus code, in the VERDICT-INPUT MIR:

* `compiler/diagnostic.sha`, function `\u0647\u0646\u0627\u0643_\u062e\u0637\
  \u0623` ("there is an error"), reachable block 0: 25 drops of one local with
  exactly 5 distinct field projections (5*5). The struct it drops,
  `\u062c\u0645\u0639_\u062a\u0634\u062e\u064a\u0635\u0627\u062a`, has exactly 5
  drop-owning fields (all `\u0645\u0635\u0641\u0648\u0641\u0629`) plus one
  non-drop `\u0639\u062f\u062f`. At the gate this is 100
  `[OGA-DROP-DOUBLE-DROP]` diagnostics in reachable code.
* `compiler/token_stream.sha`: 138 `[OGA-DROP-DOUBLE-DROP]` in reachable code
  (a token-stream struct whose four array-typed fields need drop).
* `compiler/combined.sha`: 2 `[OGA-DROP-DOUBLE-DROP]` in reachable code, plus
  dead-block groups (ratio 2 and 4).

That is 240 gate-visible double-drops on the compiler's own sources. All of them
are removed by the authorized fix (see
`AO-DROP-PROJECTED-REEXPANSION-FIX-01-CLOSURE-01.md` section 3.4). The audit's
focus sweep had listed only `diagnostic.sha` because it selected candidates by
"contains a string literal"; `token_stream.sha` is missed by that criterion
because its drop-owning fields are arrays, not strings. That is a limitation of
the sweep's selection heuristic (section 5), not of the round-trip enumeration.

### 6.3 Root cause (code level)

1. `elaborate_drops` runs **twice** on the shipping path: `ast_to_mir.rs:666`
   (pass 1) and again from `borrow_check.rs:906` (pass 2) --
   `drop_elaboration.rs:979`. The project documents this (see
   `AO-F-PMF3-REMEDIATION-01.md` section 2 and the D2-10 unit test).
2. In `elaborate_drops_in_mir` (`drop_elaboration.rs:767`), a `Drop` is expanded
   per field whenever `drop_style_at` returns `DropStyle::Open`
   (`:817-885`). The expansion loop (`:846-876`) always emits
   `Place::Local { local, projection: [Field(i)] }` for each droppable,
   non-moved field. **There is no guard on `place.projection.is_empty()`**, so an
   ALREADY-projected drop (a residual field drop emitted by pass 1) is expanded
   again.
3. `drop_style_at` (`:197`) returns `Open` for any partially-moved local whose
   per-point whole-local state is not `Uninit` (`:198-214`).
4. `transfer_instr`'s `Drop` arm (`:268-273`) marks the local `Uninit` only when
   `place.is_simple()`. A projected drop is NOT simple, so it never consumes the
   whole-local state. Therefore in pass 2 every residual field drop is still
   `Open`, and each of the R pass-1 field drops is re-expanded into the same R
   field drops => R*R.

### 6.4 Why the F-PMF3 remediation did not catch it

`AO-F-PMF3-REMEDIATION-01.md` section 4.2 validates the idempotency claim on
`partial_then_scope_exit`, a TWO-field struct with ONE field moved out => R = 1.
For R = 1 the re-expansion is a no-op (1 field expanded to the same 1 field), so
the drop set is unchanged and the claim "the drop set is {...} after both passes"
holds. It does not hold for R >= 2: the pass-1 residual set of R drops becomes
R*R.

Two distinct mechanisms explain the split, and the remediation covers only the
first:

* **Duplicated whole-local sites** (`partial_then_scope_exit`, the D2-10 shape).
  `point_states` is computed by a dataflow over the PRE-pass-1 MIR
  (`drop_elaboration.rs:320-420`, `transfer_instr`), where those sites are
  whole-local `Drop(L0, [])`. The first such site is `is_simple()`, so
  `transfer_instr` (`:268-273`) marks `L0` `Uninit`; the later sites then read
  `Dead` and are pruned. This is why Fix A/B repairs the D2-10 shape, and R = 1
  keeps it repaired after the split.
* **A single whole-local site on a partially-moved struct with R >= 2.** Pass 1
  splits that ONE site into R projected drops. In pass 2 the dataflow sees only
  projected drops, none of which is `is_simple()`, so nothing marks `L0` `Uninit`
  and no site is `Dead`; every projected site is still `Open` and is expanded
  again => R*R. Fix A/B has no mechanism for this shape, because the sites it
  relied on being pruned no longer exist as whole-local drops.

The author explicitly weighed the two failure modes and rejected the wrong one
(`drop_elaboration.rs:204-208`):

> "Without this, every duplicated scope-exit/cleanup whole-local drop site
> re-expands and re-emits the same residual destruction (double drop), and the
> alternative of suppressing projection drops on the second pass is rejected as
> it can leak a required destruction."

The chosen rule does not in fact prevent the double drop, because a projected
drop never makes the local `Uninit`; and "suppressing" was read as *deleting*.
The sound resolution is a third option: an already-projected drop IS the required
destruction, so the second pass must KEEP it unchanged -- neither delete it (leak)
nor re-expand it (double drop). See the scope doc.

### 6.5 Pre-existence (not caused by the F-MOVE2 fix)

Bisected against older rebuild artifacts:

| binary | built | s1 (R=2) | s3 (R=3) | p6 (section 7) |
|---|---|---|---|---|
| `A:\opencode_tmp\p2_nolicm_target\debug\shahin.exe` | 2026-10-16 | Reject `OGA-DROP`,`OGA-DBLFREE` + identical `OGA-DROP-DOUBLE-DROP` diagnostic | Reject (same) | Reject `OGA-MOVE` |
| `A:\opencode_tmp\shahin_pred2\debug\shahin.exe` | 2026-10-16 | Reject (same, byte-identical diagnostic) | Reject (same) | Reject `OGA-MOVE` |
| current (`shahin_t2`, `A:\wtd\wtd\target`) | 2026-10-18 | Reject (same) | Reject (same) | Reject `OGA-MOVE` |

The 2026-10-16 builds predate the F-MOVE2 fix (`src/nll.rs` modified 2026-10-18
08:23) and emit the same diagnostic. **D-1 is pre-existing and independent of
F-MOVE2.** It is a surviving failure of the F-PMF3 remediation domain, not a
regression from it: per `AO-F-PMF3-REMEDIATION-01.md` the pre-Fix-A mode was a
silent leak (missing drop); with Fix A/B the R = 1 case is fixed and the R >= 2
case still Rejects, now as a double drop.

### 6.6 Impact

Any program with a partially-moved struct having two or more residual drop-owning
fields is falsely rejected. The trigger is ordinary: a struct of several
`\u0646\u0635`/array fields, one field moved out in a consuming position, and then
the struct goes out of scope or the function returns. This is reachable in the
real corpus (`compiler/diagnostic.sha`, a self-hosting source, is rejected with
111 drop-scheduling violations and 120 exactly-once violations).

Note on scope of the claim: `tests/self_host_full_check.rs` asserts only that
PARSER errors are 0 for `compiler/combined_self_host.sha`, and states that
ownership errors are expected for self-host sources. So the self-host rejection
alone is not proof of a false Reject. The proof is the minimal reproduction in
section 6.1 (s1/s3), which is a small, self-evidently valid program in current
Shahin.

---

## 7. OBSERVATION O-1: a move record orphaned by dead code after `\u0631\u062c\u0639`

Probe `p6`:

```text
\u062f\u0627\u0644\u0629 foo() -> \u0639\u062f\u062f {
    \u0645\u062a\u063a\u064a\u0631 \u0633 = "\u0623"
    \u0631\u062c\u0639 1
    \u0645\u062a\u063a\u064a\u0631 \u0635 = \u0633
    \u0631\u062c\u0639 0
}
```

(ASCII: `s = "a"; return 1; t = s; return 0`.) Verdict Reject:

```text
[GATE-OBL] code=OGA-MOVE ... status=Failed ... 1 false-Move(s)
[GATE-DIAG] [OGA-MOVE-FALSE-MOVE] move record (block 1 stmt 18446744073709551615
    place Local { local: 0, projection: [] }) has NO serving Operand::Move in the
    shipping MIR (orphan; never silently accepted)
```

The statements after the first `return` are unreachable (block 1 is the
continuation block created by `lower_return`, `ast_to_mir.rs:4645`, with no
predecessor). The move record for `t = s` survives anchored at the terminal
sentinel `stmt = usize::MAX` (`18446744073709551615`), but the serving
`Operand::Move` is not in the shipping MIR, so the gate's orphan check reports a
false Move and rejects.

`v_d` also has dead continuation blocks, but no move inside them, and Accepts -- so
the trigger is a move in unreachable code. This is a candidate false Reject in the
"1B" record<->location family (the same family as `AO-F-PMF3-REMEDIATION-01.md`
section 6.1 Defect 2, but a different instance: that one is an off-by-one after
`insert_automatic_drops` removes a lowering-emitted drop; this one is a
terminal-anchored record whose serving instruction is gone from dead code).

Recorded as an observation only. It needs its own adjudication (is unreachable
code after `return` meant to reject?) and its own scope. Not investigated further
here.

---

## 8. Conclusions

1. **The F-MOVE2 class is closed.** Exactly one producer
   (`nll::insert_automatic_drops`) inserted a `Drop` at a stale coordinate; the
   fix is correct and no other producer can do this (append or in-place rebuild
   only).
2. **The `nll` fallback is outside the class.** Its placement-quality issue is
   already recorded in `AO-DROP-B1-REMEDIATION-CONTRACT-01.md` section 1.1.
3. **Whole-local duplicate drops are benign.** They occur only in dead blocks, or
   collapse via the `Drop`-marks-simple-place-`Uninit` rule; no verdict impact
   across any MIR-reaching file in either sweep (33 of 42, 39 of 100) or in the 8
   control-flow probes. The focus sweep's only flag was the D-1 instance in
   `diagnostic.sha` (see section 5.2 for that sweep's selection limitation).
4. **D-1 (new, PROVEN, FIXED): projected-drop re-expansion is quadratic.** For a
   partially-moved struct with R >= 2 residual drop-owning fields, the second
   `elaborate_drops` pass re-expanded each of the R residual field drops into R
   drops, giving R*R drops of the residual fields in a reachable block, which the
   gate correctly reported as a double drop and Rejected. Minimal repro in section
   6.1; pre-existing (section 6.5); root cause in section 6.3. **Fixed** under
   `AO-DROP-PROJECTED-REEXPANSION-FIX-01` (owner-authorized 2026-10-18; see
   `AO-DROP-PROJECTED-REEXPANSION-FIX-01-CLOSURE-01.md`), which also removed 240
   gate-visible double-drops from `compiler/diagnostic.sha`,
   `compiler/token_stream.sha` and `compiler/combined.sha`.
5. **O-1 (observation):** a move record orphaned by dead code after `return`
   yields a false Move and a Reject (section 7).

---

## 9. Recommendation

1. ~~Authorize the bounded fix scope for D-1~~ **DONE** -- the owner authorized
   `AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md` on 2026-10-18 and it was
   implemented and verified (`AO-DROP-PROJECTED-REEXPANSION-FIX-01-CLOSURE-01.md`):
   in `elaborate_drops_in_mir`, the per-field `Open` expansion is not entered when
   `place.projection` is non-empty; such a drop is kept unchanged and remains
   subject to the `Dead` prune.
2. Decide O-1 separately (reject unreachable code after `return`, or suppress the
   orphan for unreachable anchors).
3. Optional, low cost, and to be authorized explicitly because it changes a
   CLOSED package's corpus counts (`AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-01`
   records `files_with_move_records=5`, `checks=6`): add the two-move-in-one-block
   shape to the repository ownership corpus. `tests/ownership/move/mc_two_moves.sha`
   deliberately avoids that shape (its header comment says so), and the F-MOVE2
   fix now makes it Accept.
4. Optional: broaden the drop-relevant fixture selection beyond "contains a string
   literal" (section 5.2 selection limitation) so array-driven drop shapes such as
   `compiler/token_stream.sha` are swept by default.

---

## 10. What was NOT done

* No `src/` change. No test change. No git mutation
  (`reset`/`clean`/`stash`/`commit`/`add`/`checkout`/`switch`/`rebase`/`worktree`).
* No closed package was re-run; no corpus count was altered.
* No fix for D-1 and no fix for O-1 was implemented.
* The 28 pre-existing lib-test failures were not touched.
