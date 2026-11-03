# AO-G4-PROJECTED-BORROW-FACT-PARITY-SCOPE-01 -- bounded scope (PROPOSED)

**Status:** PROPOSED. No code written. Awaiting owner authorization.
**Date:** 2026-10-19.
**Finding source:** `AO-CORPUS-REJECT-25-TRIAGE-01.md` section 6.4 and 7.1 (class G4,
2 rows; part of the 7-row FALSE set).
**Target file (only):** `src/semantic_arena.rs`.
**Explicitly NOT touched:** `ast_to_mir.rs`, `ownership_gate.rs`, `mir.rs`,
`mir_optimize.rs`, `drop_elaboration.rs`, `semantic/*`, `mir_to_ir.rs`, `main.rs`.

---

## 1. Defect (measured in the current tree)

Two corpus rows are `verdict=Reject` although the gate's own doctrine grades the
row an *evidence gap* and every other obligation passes:

| fixture | measured today |
|---|---|
| `tests/fixtures/ownership_valid_split_borrow.wtd` | `Reject`; **only** `OGA-PROV` Failed ("2 borrow end-point(s) lack canonical provenance (OGA-07)"); `OGA-BORROW` = **Unavailable** ("2 evidence-gap(s)"); UAM / MOVE / NLL / DROP / DBLFREE all `Satisfied` |
| `tests/fixtures/ownership_invalid_same_field_borrow.wtd` | same class (`OGA-07` x2, `OGA-BORROW-UNRESOLVED` x2) |

Both are pinned as **valid** by `tests/test_ownership_regression.rs` (the
"invalid" in the second name is misleading; the test comment records that the
shape is legal). The lowered MIR is sound (triage section 6.4, re-read here).

The same class is the G3 half of `compiler/lexer_state.sha` and
`compiler/combined.sha` (see section 5, non-goals).

## 2. Root cause (measured, both sides)

The two sides of the borrow authority disagree by exactly one case:

* **Carrier** (`ast_to_mir.rs:5631-5673`) *does* lower a source `&s.x` to a
  structural `Rvalue::Borrow` over `Place::Local { local: base, projection:
  [Field(i)] }` and registers it with the reference expression's span
  (`register_borrow(..., Some(&ref_expr.span))`, line 5665).
* **Materializer** (`semantic_arena.rs:4268-4302`,
  `maybe_record_borrow_fact_ast`) records a canonical `BorrowFact` **only** when
  the referenced expression is an `Identifier` bound in the local scope
  (lines 4283-4285). A `FieldAccess` inner expression returns early; the comment
  at 4277-4281 asserts "only `&identifier` ... lowers to a structural borrow".

That assertion is false for `&s.x`. Consequence chain:

```
borrow_fact_by_span has no entry for the field-borrow span
  -> register_borrow: borrow_span.and_then(borrow_fact_for_span) == None
  -> BorrowData.fact = None
  -> [OGA-07] -> OGA-PROV Failed -> Reject
```

with `OGA-BORROW` correctly grading the *projected* row as an evidence gap
(`ownership_gate.rs:2528-2552`: an absent fact on a projected place is
`OGA-BORROW-UNRESOLVED`, "never a false record"). So the single Failed
obligation is a **table-completeness** failure of the authority channel, not a
claim that the MIR is unsound.

## 3. Proposed change (single file, additive)

Extend `maybe_record_borrow_fact_ast` so its host predicate mirrors the
carrier's `&s.x` branch host-for-host, exactly as the whole-local arm already
mirrors the carrier's `&identifier` branch:

* accept an inner expression that is a `FieldAccess` whose object is an
  `Identifier` bound in the scope chain *and* whose struct type resolves from
  that binding *and* whose field resolves in the struct definition (the same
  three lookups the carrier performs at 5641-5649);
* set `target` type to the **field** type, `kind` from `ref_expr.is_mutable`
  (identical to the carrier's `borrow_kind`);
* record through the single door `record_borrow_fact` and insert into
  `borrow_fact_by_span` keyed by `ref_expr.span` (identical to lines 4294-4301).

No gate change. No carrier change. No verdict logic, obligation-status,
diagnostic-text or precedence change. No Accept/Reject/Unavailable semantic
change: the fact is *supplied*, not waived.

## 4. Why exact parity is load-bearing (the one real risk)

Gate check (2) (`ownership_gate.rs:2744-2790`) requires every indexed golden
`BorrowFact` to be **served by at least one `BorrowData`**; an unserved fact is
`OGA-BORROW-FALSE-PROMISE` -> Failed -> Reject. Therefore the recording
predicate must remain a **subset** of the carrier's emission predicate:
recording a fact for a shape the carrier does not lower to a structural borrow
would fabricate a *stronger* Reject than the one being removed.

* **Risk R1:** carrier and materializer resolution diverge (struct-name
  normalization (heh -> teh-marbuta), scope-chain vs global type lookup, a field whose
  type is unresolved, or an object that is not a plain binding).
* **Mitigation:** the mirrored predicate is written conservatively (record only
  when *all* carrier lookups succeed), and the corpus A/B in section 6 must show
  **zero new Failed diagnostics and zero new `OGA-BORROW-FALSE-PROMISE` rows**.
  If any appear, the predicate is tightened -- the gate is not touched.

## 5. Non-goals (explicit)

* **G3** (implicit `&self` receiver auto-borrow; 5 rows plus the G3 half of
  `lexer_state`/`combined`): there is no `ReferenceExpression` in the AST, so
  there is no span to anchor. Supplying that fact means the authority channel
  must *model implicit receiver borrows* -- a semantic decision, not a parity
  fix. Out of scope; needs an owner ruling.
* **G1 / G2 / G5 / G6** (`OGA-DROP-MISSING-DROP`, `OGA-DBLFREE-R2/R3`): honest
  Rejects of real lowering defects (destruction never emitted; uninitialised
  destruction at a join). They live in the shipping lowering, out of scope.
* **`OGA-NLL-VIOLATION`** rows (methods, methods_simple, combined,
  lexer_state): not adjudicated by this scope.
* **`combined.sha` / `token_stream.sha` per-obligation passes**; **C1-4**;
  **identity retirement**; **`--arena` carrier**; **`debt002`** codegen.
* No reclassification of `OGA-PROV` to an evidence gap (that would move
  Reject -> Unavailable without producing a runnable program).

## 6. Verification plan

| id | check | expected |
|---|---|---|
| V1 | unit: after `materialize_borrow_facts_ast`, `borrow_fact_for_span` resolves the `&s.x` span; a negative control (`&unknown.x`, `&f().x`, field of an unbound object) records **no** fact | additive, fail-closed |
| V2 | CLI on the two fixtures (`--dump-gate-report`) | `Reject` -> **`Accept`**, `OGA-PROV` Satisfied, `oga_07=0`, 0 false-promise/identity; identical under `SHAHIN_NO_MIR_OPT=1` |
| V3 | corpus A/B, two binaries differing only by `semantic_arena.rs` (442 `.sha` fixtures + the recorded 648-file set including the 25 triage rows) | exactly **2** verdict changes (the two G4 fixtures, Reject -> Accept); 0 new Failed; 0 new FALSE-PROMISE; no other verdict or diagnostic change |
| V4 | `cargo test --lib` | green (baseline today: 1813 passed / 0 failed / 7 ignored) + `tests/test_ownership_regression.rs` |
| V5 | byte-compare of `[GATE-*]` stderr for every fixture other than the two, A vs B | identical |

## 7. Authorization requested

1. Edit `src/semantic_arena.rs` only (additive predicate arm + its unit tests).
2. Build the A/B binaries under `A:\opencode_tmp` with the existing recipe.
3. Keep all work uncommitted; no Git operations.
4. On success, record the closure in
   `docs/compiler/AO-G4-PROJECTED-BORROW-FACT-PARITY-CLOSURE-01.md` and update
   the stale rows in `AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md`.

## 8. Why this is the proposed next package

It is the only measured path from `Reject` to `Accept` that (a) needs **no
semantic ruling**, (b) touches **no foreign file**, (c) changes no verdict
semantics, and (d) is provably a *parity* completion of a table whose host
predicate is documented as "mirroring the carrier's host predicate
host-for-host". Every other open item needs either the shipping lowering
(G1/G2/G5/G6) or a semantics adjudication (G3; `OGA-PROV` evidence-gap grading).
