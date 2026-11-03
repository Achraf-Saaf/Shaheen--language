# AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01

**Package:** bounded fix scope for defect D-1 (projected-drop re-expansion is
quadratic) found by `AO-DROP-PLACEMENT-FAMILY-AUDIT-01.md`.

**Base revision:** `df1efa2` (worktree `A:\wtd\wtd`, uncommitted; no git mutation
performed).

**Status:** AUTHORIZED (owner, 2026-10-18) and IMPLEMENTED as
`AO-DROP-PROJECTED-REEXPANSION-FIX-01`. See
`AO-DROP-PROJECTED-REEXPANSION-FIX-01-CLOSURE-01.md` for the implementation,
tests, and the pre-fix/post-fix corpus A/B. This document is kept as the scope
of record; the change below is what was executed.

**Authority required before implementation:** yes (granted). This touches
`src/drop_elaboration.rs`, which is drop **semantics** territory; the standing
rule is "do not change without proving necessity". Necessity is proven in the
audit (a minimal valid program is falsely rejected).

---

## 1. Defect (recap, one paragraph)

`elaborate_drops` runs twice (`ast_to_mir.rs:666`, then `borrow_check.rs:906`).
Pass 1 expands the whole-local `Drop` of a partially-moved struct into one `Drop`
per residual (non-moved, drop-owning) field. In pass 2, `drop_style_at` still
returns `Open` for that local at those points (a projected `Drop` never marks the
whole local `Uninit`, because `transfer_instr` requires `place.is_simple()`), so
`elaborate_drops_in_mir`'s `Open` arm re-expands EACH residual field drop into the
full residual set again => R*R drops of the residual fields in a reachable block.
The gate correctly reports a double drop and Rejects. Minimal repro and
measurements: audit sections 6.1-6.3.

---

## 2. Proposed change (single, bounded)

In `src/drop_elaboration.rs`, in `elaborate_drops_in_mir`, inside the
`DropStyle::Open` arm (currently `:817`), enter the per-field expansion only when
the drop is for the WHOLE local. If `place` already carries a projection, keep the
instruction unchanged (it IS the residual destruction produced by pass 1) and let
the normal index map record it as emitted.

Shape of the change (illustrative, not the final code):

```rust
DropStyle::Open => {
    // An already-projected drop is the residual destruction produced by the
    // first elaboration pass. It is already per-field: keeping it preserves
    // exactly-once destruction; re-expanding it duplicates it (R*R).
    if !place.projection.is_empty() {
        new_instructions.push(instr.clone());
        // (falls through to the shared `map.push(...)` at the bottom)
    } else {
        // ... existing whole-local expansion (struct_fields lookup, loop) ...
    }
}
```

Note the existing bottom-of-loop `map.push` must still run for the kept
instruction; the implementation should structure the arm so the shared epilogue
runs exactly once (the current arm already `continue`s only on the two early
paths, so care is needed to preserve the index map exactly).

**Nothing else changes.** `Dead` pruning, `Conditional` flag wrapping, `Static`
cloning, the field skip rules, `apply_statement_remap`, and the whole-local
expansion are untouched.

---

## 3. Why this is the sound option (and not the one the existing comment feared)

`drop_elaboration.rs:204-208` records a dilemma:

* re-expand redundant sites => double drop;
* "suppress projection drops on the second pass" => can leak a required
  destruction.

The second horn assumed "suppress" means DELETE the projected drop. That is not
required. The projected drop produced by pass 1 *is* the required destruction for
the residual field, so pass 2 must KEEP it unchanged. Keeping is neither deleting
(no leak) nor re-expanding (no double drop). This scope is exactly that third
option.

**Idempotency argument (why KEEPING is exactly right).** `drop_style_at`
(`:198-214`) returns only `Dead` or `Open` for a partially-moved local, never
`Static`, so after pass 1 NO whole-local `Drop` of a partially-moved local
survives: every such site was either expanded into projected field drops or
pruned as `Dead`. Therefore every pass-2 `Open` site for such a local is already
projected, and `Open` there means only "the residual is still present". Keeping
the projection emits the residual destruction exactly once; re-expanding emits it
R times. For R = 1 the two coincide, which is why the existing
`partial_then_scope_exit` evidence could not distinguish them. `Dead` still
prunes a projected site when the whole local is genuinely not live, so the
no-leak property is unchanged.

Invariants preserved:

* **Exactly-once destruction.** Pass 1 emits exactly one `Drop` per residual
  field; pass 2 keeps each one and adds none. The residual set is emitted once.
* **No leak.** No instruction is removed by this change; the `Dead` prune is
  unchanged and still applies when the whole local really is not live.
* **No new drop site.** The change only prevents creating instructions.
* **Order and records.** The instruction stays at its position; the old->new
  index map continues to anchor records correctly.
* **Scope of effect.** Only partially-moved structs with R >= 2 change. R = 1 is
  unaffected (re-expansion of one field is already a no-op), so existing
  F-PMF3 regression fixtures (`partial_then_scope_exit`, `read_fld_str`, etc.)
  keep their verdicts.

---

## 4. Semantic decisions to record (owner-visible)

1. **A projected `Drop` is treated as already elaborated (idempotent).** The
   second pass preserves it rather than re-deriving it. Rationale: the per-field
   decomposition is a function of the type and the moved-field set, both already
   applied in pass 1.
2. **The `Dead` prune still applies to a projected drop.** If the per-point
   whole-local state is `Uninit` on every path, a projected drop is still removed.
   This keeps the `AO-DROP-SCHEDULE-FIX-01` (S2) point-aware pruning semantics
   intact.
3. **`Conditional` handling for a projected drop is unchanged.** If a projected
   drop's style is `Conditional`, the existing flag wrapper still applies.

If the owner prefers (2) to be different (e.g. never prune a projected drop),
that is a separate decision and must be stated explicitly; it is NOT proposed
here.

---

## 5. Test and evidence plan

1. **New unit test** in `drop_elaboration.rs`'s test module: a partially-moved
   struct with 3 drop-owning fields, one moved (R = 2). Assert (a) the shipping
   drop set contains exactly the 2 residual field drops once each; (b) running
   `elaborate_drops` (or `elaborate_drops_in_mir`) a second time leaves the drop
   count unchanged (idempotency at R >= 2). This is the regression the current
   D2-10 test does not cover.
2. **New CLI verdict cells** (new test file, e.g.
   `tests/cli_drop_partial_move_multi_field.rs`), ASCII-safe Arabic via `\u`
   escapes:
   * s1 (R = 2) Accept; s3 (R = 3) Accept;
   * s2 (R = 1) stays Accept (control, must not regress);
   * s4 (no move) stays Accept (control);
   * each must show `OGA-DROP=Satisfied` and `OGA-DBLFREE=Satisfied`.
3. **Corpus/regression runs** (read-only re-runs; no closed package is
   re-opened):
   * the drop-relevant sweep (`corpus_drop_audit.py`) - expect `s1`/`s3` clean and
     a change in `compiler/diagnostic.sha`'s drop obligations;
   * the C2 closure corpus checker
     (`A:\opencode_tmp\c2_move_inrange.ps1`) - expect the recorded
     `files_with_move_records=5 checks=6 STALE=0 OOR=0` unchanged;
   * `cargo test --lib` - expect 1776 passed / 28 failed / 7 ignored (the
     pre-existing set, unchanged);
   * the F-PMF3 fixtures (`A:\opencode_tmp\pmf3\*`, including
     `partial_then_scope_exit`) and the probes (`p1..p8`, `s1..s4`) - verdicts
     unchanged except s1/s3 flipping Reject -> Accept.
4. **Negative controls** to prove no leak was introduced:
   * a struct with one residual field (R = 1) must still emit that one field
     drop (no missing-drop);
   * a whole-struct move (no partial move) must still emit the whole-local drop;
   * `partial_then_scope_exit` must still emit its single residual drop.
5. **Explicitly watch** `AO-F-PMF3-REMEDIATION-01.md` section 6.1 (Defect 2) and
   section 6.2 (`cli_drop_loss_injection` DBLFREE-R3): both must be unchanged by
   this fix.

---

## 6. Risk

* **Low.** The change is a guard that only prevents emitting instructions for an
  already-projected drop; it cannot create a drop and does not remove one except
  via the existing `Dead` prune.
* **Main risk to check:** an implementation slip that drops the `map.push` for
  the kept instruction, which would mis-anchor records (a 1B-class regression).
  This is covered by test 1 and by the C2 corpus checker.
* **Out of scope:** O-1 (orphaned record in dead code), Defect 2, section 6.2,
  the `nll` fallback, the arena path, and any change to `drop_style_at`,
  `transfer_instr`, `drop_style`, or the `Open` style's definition.

---

## 7. Explicit non-goals

* No change to `Accept`/`Reject`/`Unavailable` semantics, the `Unavailable` cap,
  verdict precedence, or gate obligation formats.
* No change to `drop_style_at`, `collect_init_states`, `DropStyle`,
  `mark_field_moved`, Fix A or Fix B.
* No fix for O-1 or for the two other reported items.
* No corpus count change; no new fixture added to a closed package's corpus
  (that is recommendation 3 of the audit, separately authorized).

---

## 8. Requested authorization

Approve the bounded change in section 2, the recorded decisions in section 4, and
the test plan in section 5? (Yes / No / amend.)
