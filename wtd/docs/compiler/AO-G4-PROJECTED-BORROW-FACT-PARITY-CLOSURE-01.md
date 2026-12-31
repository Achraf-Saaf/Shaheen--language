# AO-G4-PROJECTED-BORROW-FACT-PARITY-CLOSURE-01 -- closure record

**Status:** DONE (implemented, verified, uncommitted in the shared tree).
**Date:** 2026-10-19.
**Scope doc (approved):** `AO-G4-PROJECTED-BORROW-FACT-PARITY-SCOPE-01.md`.
**Finding source:** `AO-CORPUS-REJECT-25-TRIAGE-01.md` section 6.4 / 7.1 (class G4,
2 rows; part of the 7-row FALSE set).
**Files changed:** `src/semantic_arena.rs` ONLY (sha256 prefix `ab64d57f89d39ee5`;
CRLF preserved, no BOM, no lone LF). No foreign file, no gate file, no Git
operation.

---

## 1. Defect closed

Two fixtures were `Reject` on a single obligation, with the gate's own doctrine
grading the row an evidence gap:

| fixture | before | after |
|---|---|---|
| `tests/fixtures/ownership_valid_split_borrow.wtd` | `Reject` (`OGA-PROV` Failed, `oga07=2`; `OGA-BORROW` Unavailable, 2 gaps) | **`Accept`** (`OGA-PROV` Satisfied, `oga07=0`; `OGA-BORROW` Satisfied, 2 authentic end-points) |
| `tests/fixtures/ownership_invalid_same_field_borrow.wtd` | `Reject` (same) | **`Accept`** (same) |

Both are pinned as valid by `tests/test_ownership_regression.rs`.

## 2. Root cause (measured on both sides)

The two sides of the borrow authority disagreed by exactly one host shape:

* Carrier `ast_to_mir.rs:5631-5673` (and the expression path 3126-3169) lowers a
  source `&s.x` to a structural `Rvalue::Borrow` over
  `Place { local: base, projection: [Field(i)] }` and registers it with the
  reference expression's `SourceSpan`.
* Materializer `semantic_arena.rs::maybe_record_borrow_fact_ast` recorded a
  canonical `BorrowFact` only for `&identifier`, with a comment asserting that
  `&s.x` does not lower to a structural borrow. That assertion was false.

Chain: no fact in `borrow_fact_by_span` -> `BorrowData.fact = None` ->
`[OGA-07]` -> `OGA-PROV` Failed -> `Reject`, while `OGA-BORROW` correctly graded
the projected place an evidence gap (`OGA-BORROW-UNRESOLVED`), i.e. the gate
contradicted itself on the same row.

## 3. Change (additive, single function)

`maybe_record_borrow_fact_ast` now mirrors the carrier's two hosts
host-for-host:

* host 1 (unchanged): `&identifier` on a bound local -> referent is the local's
  own type;
* host 2 (new): `&s.x` where the object is an `Identifier` bound in the local
  scope chain AND the field resolves in the struct definition
  (`resolve_place_type_id_ast`, the same registry the carrier consults) ->
  referent is the **field** type.

Any other shape (unbound root, nested projection, unresolvable field, unknown
struct) records nothing: the predicate stays a strict subset of the carrier's
emission predicate. `kind` comes from `ref_expr.is_mutable`, identical to the
carrier.

## 4. Verification (all measured on this tree)

| id | check | result |
|---|---|---|
| V1 | 5 new unit tests (`semantic_arena::tests::g4_*`): field host recorded with the field type; two field borrows both recorded; whole-local host still recorded (regression guard); unbound root records nothing; unknown field records nothing | **5/5 pass** |
| V2 | both target fixtures with `--dump-gate-report` | `Reject` -> **`Accept`**, `oga07=0`, `borrow_false_promise=0`, `borrow_false_record=0`, `borrow_false_identity=0` |
| V3a | corpus A/B, `.sha`: A = `ab_B_o1.exe` (post-O-1 / pre-G4), B = post-G4, only `semantic_arena.rs` differs; 448 fixtures, gate reached in 271 | **0 changed**, verdict 261/10 identical on both sides |
| V3b | corpus A/B, `.wtd`: 217 fixtures, gate reached in 134 | **exactly 2 changed**, both `Reject` -> `Accept` (the two rows above); verdicts 116 Accept/18 Reject -> 118/16 |
| V3c | byte-level `[GATE-*]` line A/B over `.sha` + `.wtd` (665 fixtures) | **exactly 2 fixtures differ** (the two above); every other fixture's complete gate output is line-identical |
| V4 | `cargo test --lib` | **1818 passed, 0 failed, 7 ignored** (1813 baseline + 5 new) |
| V5 | no new false promise / false record anywhere | `borrow_false_promise=0` on every B run; the 4 `.sha`/`.wtd` Rejects unrelated to the change are unchanged (`array_recursion.sha`, `token_stream.sha`, `test_minimal_kaf.sha`, ...) |

Risk R1 (carrier/materializer resolution divergence) did not materialize: no new
`OGA-BORROW-FALSE-PROMISE` and no new Failed obligation appeared in any of the
665 fixtures.

## 5. Invariants held

* No change to `Accept` / `Reject` / `Unavailable` semantics, no change to the
  obligation set, precedence, diagnostic codes or text, no gate change.
* The fact is *supplied* to the authority channel; nothing is waived, and
  `OGA-PROV` is Satisfied on a genuine fact (not reclassified as a gap).
* The carrier's MIR is unchanged (`&s.x` still lowers exactly as before).

## 6. Residual (explicitly NOT closed here)

* **G3** -- 5 rows plus the G3 half of `compiler/lexer_state.sha` /
  `compiler/combined.sha`: an implicit `&self` method-receiver auto-borrow has
  no AST `ReferenceExpression`, so there is no span to anchor. Supplying that
  fact means the authority channel must model implicit receiver borrows -- a
  semantic decision, awaiting an owner ruling.
* **G1/G2/G5/G6** -- `OGA-DROP-MISSING-DROP` / `OGA-DBLFREE-R2/R3`: honest
  Rejects of shipping-lowering defects (destruction never emitted; uninitialised
  destruction at a join). See the correction banner in
  `AO-DROP-MISSING-DROP-FAMILY-READONLY-01.md` section 0.
* `OGA-NLL-VIOLATION` rows; C1-4; identity retirement; the `--arena` carrier;
  `debt002`.
