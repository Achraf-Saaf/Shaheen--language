# AO-POST-AUDIT-06 — D2 Scope & Evidence Review

**Authority:** D1 = CLOSED. Preserve current working tree and all existing tracked/untracked work.

**Date:** 2026-10-09 (per environment "Today's date: Fri Oct 09 2026")

**Status:** Proposed decision artifact (read-only review). Do **not** begin implementation until D2 decision is explicitly approved.

## 1. Preflight (Read-Only)

Repository root: `A:\wtd` (git repo).

- Branch: `milestone/i9.3`
- HEAD: `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`
- Working tree: 231 entries (dirty, consistent with prior state). Key tracked diffs (diffstat):
  - `wtd/src/ast_to_mir.rs` | 131 ±
  - `wtd/src/mir_to_ir.rs` | 4833 insertions(+), 575 deletions(-)
  - `wtd/src/semantic_arena.rs` | 1177 insertions(+), 575 deletions(-)
- `A:\wtd\wtd\docs\compiler\AO-POST-AUDIT-06-D2-scope-and-evidence.md` does **not** exist (artifact path free).

**Observation vs prior reports:** The tree matches the post-D1 state (D1 closed). No assumptions made beyond what was observed.

## 2. Relevant Code Locations (Files Read)

- `wtd/src/semantic_arena.rs`
  - `result_type_for_operator(&self, other: &ArenaTypeKind, operator: &str) -> ArenaTypeKind` (line ~4170) — **inspected**.
  - `visit_infix_expression` (lines ~5970–6104) — **inspected**; calls `result_type_for_operator` and sets node type; has no arm for `& | ^ << >>`.
  - `register_primitive_types()` (lines ~667–685) — **inspected**; primitive TypeId order: Number(0), Int32(1), Int64(2), Float(3), Float32(4), Float64(5), Boolean(6), Str(7), Char(8), Byte(9), Void(10), Unknown(11).
  - `check_condition_boolean(&cond_type: &ArenaTypeKind, ...)` (lines ~4081–4089) — **inspected**; errors if not Boolean and not Unknown. So Unknown-typed conditions are lenient (current).
  - `visit_if_statement` / `visit_if_expression` (lines ~5258–5305) — **inspected**; check condition is Boolean via `check_condition_boolean`.
- `wtd/src/arena_to_mir.rs`
  - Infix expression lowering (Node::InfixExpression, lines ~4553–4704) — **inspected**; maps `& | ^ << >>` to `BinaryOp::And|Or|Xor|Shl|Shr` (single-char `& | |` map to bitwise; `و &&` and `أو ||` also map to And/Or). `mir_type_of` derives MIR type from semantic node type (identity of TypeId).
  - `mir_type_id_of` identity (lines ~553–569) — **inspected**.
  - Entry mapping: `is_main` recognizes `"رئيسيه"|"الرئيسية"|"main"|"Main"|"MAIN"` → `shahin_main` (lines ~3505–3521); MIR marks entry.
- `wtd/src/mir_to_ir.rs`
  - BinaryOp emission (lines ~4093–4530) — **inspected**: `result_type = lhs_type.clone()` for non-comparison; instruction uses `final_type`; `dest_type = local_types[dest]` (defaults `i32` or `i64` depending on code path). If `result_type != dest_type`: for non-pointer, emits `zext {result_type} {result_reg} to {dest_type}` (legal/illegal depending on direction).
  - Type mapping: `ShahinType::Unknown => "i32"` (line ~1487); local_types defaults to `"i32"`/`"i64"` at various sites (e.g. 2975, 3803, 4468). **This is the "int-width default" mapping.**
- `wtd/tests/ao_post_audit_02_slice2_bitwise_lowering.rs` — **inspected** (canonical arena lowering of `&|^<<>>` to BinaryOp; mismatch rejection via legacy `check` path, arena semantic lenient).
- `wtd/tests/ao_post_audit_02_slice3_shift_semantics.rs` — **inspected** (ignored runtime tests document the exact D2 failure; non-ignored static IR tests pass).
- `wtd/src/main.rs` — **inspected**: `--arena` flag; arena pipeline prints MIR JSON after `generate_mir` (lines ~1459–1465).

## 3. Exact Current Behavior for `&`, `|`, `^`, `<<`, `>>`

**Status: OBSERVED FACTS (distinguished from hypotheses).**

### Semantic (arena path)
- `result_type_for_operator(&self, other: &ArenaTypeKind, operator: &str)` returns `ArenaTypeKind::Unknown` for `&`, `|`, `^`, `<<`, `>>` (falls through `_ => Unknown`). 
- `visit_infix_expression` has no match arm for these operators; it sets the infix node type to the value returned by `result_type_for_operator` → **result node type = `Unknown`**.
- Because the node type is `Unknown`, subsequent consumers (including chained expressions) inherit `Unknown` (no Numeric constraint). Variables initialized by such expressions get `Unknown`-typed locals. Comparisons (`== != < > <= >=`) already return `Boolean` (ty 6) — correct.

**Observation (CLI `--arena`, MIR JSON):** With probe `5 & 3 | 5 ^ 3 | 1<<3 | 64>>2 | 5==5` returning sums, the arena MIR `shahin_main.locals` showed: 0–9 → `ty: 11` (Unknown), 10–11 → `ty: 6` (Boolean for `5==5`), 12–15 → `ty: 11` (Unknown) — **all operator-result temps and chained results for arithmetic/bitwise are Unknown; only comparison is Boolean.** (TypeIds per §2 registration: 11=Unknown, 6=Boolean.)

### Lowering to MIR (arena_to_mir)
- Maps `& | ^ << >>` to `BinaryOp::And|Or|Xor|Shl|Shr` respectively (single-char forms). So MIR shape is correct (canonical ops). The defect is **typing of the result local**, not which BinaryOp.
- `mir_type_of(expr_id)` uses semantic node type → **MIR result local typed `Unknown` (TypeId 11)**. This propagates to variable locals initialized from such expressions.

### IR emission (mir_to_ir)
- `ShahinType::Unknown => "i32"` (line ~1487). `local_types[...]` defaults to `"i32"` in many paths (lines 2975, 3803; dest default `"i64"` at 4468 in the store-dest branch). 
- BinaryOp emission: for non-comparison, `result_type = lhs_type.clone()`; instruction uses `final_type = lhs_type` (operand width). `dest_type` is the destination local’s IR type (`local_types[dest]`, default `"i32"` when the local maps to Unknown). 
- If `result_type != dest_type`, non-pointer branch emits: `zext {result_type} {result_reg} to {dest_type}` (no `trunc` when narrowing). 
- **Observed failures (arena path):**
  1. **Canonical D2 (llc rejects):** operands compute in `i64` (e.g. `ashr i64 %7,1`) → result_reg is `i64`, dest is `i32` (Unknown local) → `zext i64 %12 to i32` (illegal cast opcode: narrowing zext not allowed). llc error: `error: invalid cast opcode for cast from 'i64' to i32` (observed in `ao_post_audit_02_slice3_shift_semantics` ignored runtime tests: `ao02_ashr.exe.ll:100`, `ao02_trap.exe.ll:95`).
  2. **Secondary (token/error formatting, same root):** when Unknown propagates through chained i32-typed values, the return shim may produce `zext i32 %%33 to i64` (double `%` token error in the emitted operand string) — a distinct secondary manifestation driven by the same Unknown→i32 chain; also eliminated by correct typing (no cast needed).
- Shift guard (`icmp slt/uge ... or; br shift_trap/shift_ok`) is present and functions as intended (AO-02 O-2 guard remains correct) — D2 is purely the type/mismatch emission, not the guard.

### Condition semantics (relevant invariant)
- `اذا`/conditional checks require condition to be Boolean; `check_condition_boolean` accepts Unknown (lenient) but rejects other non-Boolean types (errors). After fixing result types for bitwise to `Number`, an `اذا (س & 1)` condition becomes `Number` → condition check will **error** (tightening). This matches production contract (conditions must be Boolean); `&|^<<>>` are arithmetic/bitwise (Number). No existing arena test uses a non-comparison condition.

### A1 (arena EXEC blocker — independent)
- Arena path maps entry names `رئيسيه`/`رئيسية`/`main`/`Main`/`MAIN` → `shahin_main` (arena_to_mir). A1 (`@رئيسيه` unmangled main wrapper) was reported as blocking arena EXEC in AO-05; **not re-verified in this track**. A1 remains an **independent blocker** for arena end-to-end EXEC acceptance. D2 does not address A1.

### S1 (conversion legality/policy — independent)
- The emitter’s generic mismatch policy (when `result_type != dest_type`, always `zext` in that non-pointer branch) is the conversion policy layer. D2’s minimal fix is to eliminate the mismatch for `&|^<<>>` by correcting the source types (semantic → MIR) so the `zext` branch is not taken for these operators. **D2 does not propose changing the emitter’s conversion rules** (zext/trunc policy, pointer handling). S1 is recorded as a **separate dependency/policy concern**.

## 4. Proposed D2 Change Scope (Smallest Viable)

**Core fix (semantic layer, arena path):** In `semantic_arena.rs::result_type_for_operator`, add explicit arms for `& | ^ << >>` returning the numeric result type consistent with arithmetic (`+ - * / %`).

Proposed minimal arm (mirroring production contract §3.12: result is Number when operands numeric; no float-promotion special-case required beyond existing practice, but simplest is to return `Number` when both numeric):
```rust
"==" | "!=" | "<" | ">" | "<=" | ">=" => ArenaTypeKind::Boolean,
"و" | "&&" | "أو" | "||" => ArenaTypeKind::Boolean,
"&" | "|" | "^" | "<<" | ">>" => {
  if self.is_numeric() && other.is_numeric() { ArenaTypeKind::Number } else { ArenaTypeKind::Unknown }
},
_ => ArenaTypeKind::Unknown,
```
(Note: the method takes `&self` as the left kind and `&other` as right; `self.is_numeric()`/`other.is_numeric()` match existing arithmetic arms’ logic.)

**Alternative/nuance:** Existing `- * / %` arms promote to Float if either is Float (`if self.is_float() || other.is_float() { Float } else { Number }`) — D2 can mirror that for bitwise/shift for full parity, but bitwise/shift on floats is semantically odd and the emitter will still lower to integer ops if MIR types are Number/i64; float operands under bitwise/shift represent a pre-existing boundary. The minimal, contract-faithful choice is Number when both numeric (no float promotion). Either is acceptable as long as consistent with production direction; record as a **decision point** (see §6 Unresolved Questions).

**Rationale:** This makes the semantic node type `Number` for `&|^<<>>` on numeric operands; `arena_to_mir` uses that type (MIR result local = Number → i64 in practice), so the BinaryOp emission produces `and i64/or i64/xor i64/shl i64/ashr i64` with `dest_type == i64 == result_type` (for i64 operands) — the mismatch branch is never taken. Unknown only remains when operands are non-numeric (current lenient behavior preserved for the result type itself; validation parity is optional).

**What D2 does NOT change (explicit exclusions):**
- No changes to `mir_to_ir.rs` (emitter) — D2 fixes types at source; conversion policy (S1) untouched.
- No changes to `arena_to_mir.rs` (lowering logic beyond what naturally follows from semantic types).
- No changes to `ast_to_mir.rs` (D1-closed; frozen).
- No changes to `constraint_gen.rs`, `constraint_generator.rs`, `type_inference/*` (separate paths).
- No changes to `mir_validator.rs`, spec files, or existing contracts.
- No implementation of S1, A1, AO-02 follow-ons.
- No stage/commit/stash/reset/clean; no deletion/movement of existing files; do not overwrite existing untracked files.

## 5. Invariants

- Comparisons (`== != < > <= >=`) remain `Boolean` (unchanged).
- Logical AND/OR (`و &&` / `أو ||`) remain `Boolean` (unchanged). Single-char `& |` become `Number` on numeric operands — this is a semantic correction (bitwise vs logical distinction by operator string is preserved).
- Arithmetic `+ - * / %` behavior unchanged.
- `اذا` condition validation remains: conditions must be Boolean or Unknown (current `check_condition_boolean`); with D2, `&|^<<>>` results become `Number` on numeric operands → `اذا (expr_bitwise)` becomes a semantic error (tightening, matches production contract). This is an **intended invariant consequence**, not a regression against contract.
- Shift guard (O-2/O-range semantics) remains exactly as-is (arena_to_mir emits the guard; unchanged).
- MIR/IR separation: correctness established via MIR typing + IR legality (no `zext i64→i32`), independent from arena EXEC (blocked by A1).

## 6. Acceptance Criteria

MIR/IR (primary, verifiable without full arena EXEC):
1. **MIR typing (arena):** For numeric operands, `&|^<<>>` infix expressions have semantic node type `Number` (0) and arena_to_mir produces a result local with MIR type corresponding to Number (i64). 
2. **IR legality (arena):** Generated IR for `&|^<<>>` uses integer ops of width matching operands/result (e.g. `and i64`, `or i64`, `xor i64`, `shl i64`, `ashr i64`) and **contains no `zext i64 to i32`** emitted for these operators. The `zext i64→i32` path is not exercised for numeric cases.
3. **Propagation:** Chained expressions using variables initialized by `&|^<<>>` inherit numeric typing (no collapse to Unknown) — MIR locals for subsequent `+ - * / %` results are Number-typed.
4. **Comparisons unchanged:** `== != < > <= >=` still produce Boolean at MIR (ty 6); `إذا` over comparison still uses `switch i1`-style semantics in IR (unchanged).
5. **Logical ops unchanged:** `و && أو ||` remain Boolean-typed.
6. **Non-numeric operands:** unchanged lenient behavior (result remains `Unknown`) — no new validation introduced by D2’s minimal change (see Optional below).

Static/MIR (existing slice2 parity):
7. **Lowering mapping preserved:** slice2’s assertions (`&|^<<>>` → `BinaryOp::And|Or|Xor|Shl|Shr`) remain true (no change to arena_to_mir mapping). Precedence/structure unchanged.
8. **No new MIR errors for valid numeric cases:** valid programs with `&|^<<>>` on numeric operands produce empty MIR errors (arena_to_mir).

IR compileability (arena path compile to IR + llc acceptability for the fixed cases):
9. **llc accepts:** arena IR for `&|^<<>>` numeric cases compiles without the `invalid cast opcode for cast from 'i64' to i32` error. The secondary `%%33` formatting artifact is not produced when casts are unnecessary.
10. **Shift guard intact:** O-2 guard remains present and correct (no change to guard emission).

Regression guardrails:
11. **No changes to D1 artifacts/tests** (ast_to_mir production path unchanged). Production path behavior unchanged.
12. **Existing arena tests not broken:** slice2 (bitwise lowering) and other non-ignored arena tests remain green. AO-02 slice3 non-ignored static tests remain green; ignored runtime tests’ *root cause* is fixed (they may transition to runnable or be re-evaluated separately).
13. **Condition check behavior:** `إذا (bitwise_numeric_result)` becomes a semantic error (documented tightening). This is expected per contract; no existing arena tests rely on this.

**EXEC note (separates levels):** End-to-end arena EXEC remains **blocked by A1** (unmangled main wrapper) — EXEC evidence is not required for D2 acceptance; MIR+IR legality are sufficient and required.

## 7. Focused Tests (Spec Only — Do Not Implement Now)

Tests should follow existing arena conventions (e.g. `ao_post_audit_02_slice2*`, `ao_post_audit_02_slice3*`, e19). New tests go in a **new** test file (e.g. `wtd/tests/ao_post_audit_06_d2_arena_bitwise_typing.rs`) — do not modify frozen AO-02 files.

### A. MIR typing (arena_to_mir + semantic)
- `arena_bitwise_result_type_numeric`: `دالة f() { متغير أ=5&3; متغير ب=5|3; متغير ج=5^3; متغير د=1<<3; متغير ه=8>>2 }` → semantic node types for the 5 infix exprs are `Number` (0); MIR result locals typed Number (i64) equivalent; chained `أ+ب` result Number.
- `arena_comparisons_still_boolean`: `5==5`, `5!=3`, `5<6`, `5<=5`, `5>4`, `5>=5` → Boolean (6) at MIR; unchanged.
- `arena_logical_still_boolean`: `true && false`, `true || false`, `صحيح و خطأ`, `صحيح أو خطأ` (Arabic logical) → Boolean (6).
- `arena_bitwise_unknown_on_non_numeric`: e.g. `5 & "نص"` → result type `Unknown` (11) (lenient, unchanged validation surface by D2 minimal). Optionally assert no new error introduced.

### B. IR emission (mir_to_ir from arena MIR)
- `arena_bitwise_ir_no_zext_i64_to_i32`: compile arena IR for a numeric bitwise program; assert IR text contains `and i64`/`or i64`/`xor i64`/`shl i64`/`ashr i64` and does **not** contain `zext i64 to i32`.
- `arena_bitwise_ir_has_shift_guard`: numeric shifts include the AO-02 shift guard (`icmp slt/uge`, `or i1`, branch to `shift_trap`, else `shift_ok`) — unchanged.
- `arena_chained_ops_ir_types_consistent`: `5&3 | (1<<2)` chained → all integer ops at i64 width (no i64→i32 zext) in the relevant instructions.
- `arena_comparison_ir_retains_i1`: comparison result used in condition context → `icmp` produces `i1`/uses `i1` (unchanged); no `zext i1→i32` introduced by D2 (and D2 doesn’t touch comparison path).

### C. Negative/condition behavior (documented tightening)
- `arena_if_bitwise_numeric_errors`: `دالة f() { إذا (5 & 3) { } }` → semantic error `"الشرط يجب أن يكون منطقيًا..."` (or equivalent Arabic message) because condition becomes Number (tightening). This is expected; mark as a behavioral change (matches contract). **Do not skip as “regression”** — it’s a fix to type-correctness.

### D. Non-regression (production path)
- Production (ast_to_mir) tests unchanged: AO-01/02 slice3/e033 remain green (no changes to ast_to_mir). Explicitly verify production bitwise/comparisons behavior unchanged.

**Notes on test style:** Follow slice2/slice3 helpers (`lower`, `binary_ops`, `ir`, `optimized_mir` or equivalent). For IR string asserts, be specific to the operator lines (avoid brittle full-IR snapshots).

## 8. Dependencies & Separation

- **MIR/IR vs EXEC:** D2 acceptance is MIR typing + IR legality. Arena EXEC requires A1 resolution (wrapper/mangling/entry) — treat as **independent blocker**, out of D2 scope.
- **S1 (conversion legality/policy):** The emitter’s zext/trunc policy is a general concern (what to do on true width mismatch). D2 avoids that by eliminating mismatches for these ops; **do not expand D2 into a general S1 repair**. If future cases require narrowing, S1 is the right track.
- **Validation parity (optional):** Adding semantic errors for `&|^<<>>` on non-numeric operands (parity with `- * / %` in the legacy `check` path) is a reasonable follow-on but **not required** for D2’s minimal fix; current arena semantic leniency is a pre-existing gap (explicitly noted in slice2). Recommend deferring unless contract requires it.

## 9. Unresolved Questions (Decision Points)

1. **Float promotion parity:** Mirror `- * / %` (promote to Float if either operand is Float) vs return `Number` when both numeric (no float promotion). Rationale: bitwise/shift float operands are ill-defined; minimal fix → Number.
2. **`& |` single-char semantics in arena:** They become `Number` on numeric operands (bitwise). Logical `و &&`/`أو ||` remain `Boolean`. Is this the intended Arabic/DSL mapping? (Confirmed by production D1 contract direction; arena_to_mir already distinguishes by string forms.)
3. **Condition tightening scope:** Treat `إذا (bitwise_numeric)` → semantic error as **intended** (contract-aligned). Any stdlib/tests in arena path that might hit this? (None observed; e19 uses option/result/comparisons.)
4. **The `%%33` artifact:** Is the double-`%` token a pre-existing emitter bug independent of D2? Observed only when casts occur; D2 eliminates the cast path for these ops → artifact disappears. Treat as secondary manifestation (out of scope to “fix” emitter generally).
5. **Freeze boundary:** Proposed D2 touches `semantic_arena.rs::result_type_for_operator` only. `semantic_arena.rs` is on the AO-05 freeze list ("do not touch semantic_arena.rs"). Explicit D2 authorization lifting that narrow freeze is required.

## 10. Files Read (Complete List)

- `wtd/src/semantic_arena.rs` (4170, 5970–6104, 667–685, 4081–4089, 5258–5305, 4065–4104, 574, 639, 927, 1605, 2345)
- `wtd/src/arena_to_mir.rs` (4553–4704, 553–569, 3505–3521, 788, 11778, 1891, 3521)
- `wtd/src/mir_to_ir.rs` (4093–4530, 4315–4351, 4430–4530, 1487, 2975, 3803, 4468, 4502–4508, 6650–6660, 1298, 155, 1134, 1176)
- `wtd/tests/ao_post_audit_02_slice2_bitwise_lowering.rs` (1–144)
- `wtd/tests/ao_post_audit_02_slice3_shift_semantics.rs` (254–308)
- `wtd/src/main.rs` (783, 881, 1281, 1429–1498, 1459–1465)
- `wtd/src/shadow_mode.rs` (brief grep)

## 11. Artifacts Created in This Track

- `A:\wtd\wtd\docs\compiler\AO-POST-AUDIT-06-D2-scope-and-evidence.md` (this document) — **new** untracked decision artifact.

## 12. Observed Evidence Summary (Canonical)

- **Mechanism (code):** semantic Unknown → MIR Unknown → IR `i32` → mismatch `zext i64→i32` (illegal). 
- **Reproduction (ignored tests):** `llc` rejects with `invalid cast opcode for cast from 'i64' to i32` for arena shifts (`ao02_ashr.exe.ll:100`, `ao02_trap.exe.ll:95`).
- **MIR (arena CLI):** `&|^<<>>` result locals `ty: 11` (Unknown); comparisons `ty: 6` (Boolean). Propagation produces all-i32 body in chained cases.
- **Root cause:** `result_type_for_operator` returns `Unknown` for `& | ^ << >>` (semantic_arena.rs:4170). Fix point: add Number arm for those operators.

## 13. Recommendation

**Approve D2 (minimal semantic fix):** lift the narrow freeze on `semantic_arena.rs` **only for `result_type_for_operator`** (and no other changes), apply the minimal arm mapping `& | ^ << >>` → `Number` when both operands numeric (else `Unknown`), with acceptance criteria §6. Keep emitter unchanged (S1 separate). Defer validation parity and float-promotion nuance to decision points §9; record condition tightening as intended. A1 remains independent blocker for arena EXEC.

**Stop this track.** Do not begin implementation until the D2 decision is explicitly approved.