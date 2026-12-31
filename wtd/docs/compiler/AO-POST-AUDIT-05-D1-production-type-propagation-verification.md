# AO-POST-AUDIT-05 — D1: Production Infix Type-Propagation Fix — Verification Report

**Status:** IMPLEMENTATION COMPLETE (D1) — evidence below. Awaiting architectural closure review.
**Authority:** Chief Architect — AO-POST-AUDIT-05, **D1 ONLY**. Freeze lifted on `wtd/src/ast_to_mir.rs` for this narrow change only.
**Date:** 2026-10-09 · Branch `milestone/i9.3` · HEAD `7d0ac19` (uncommitted working tree, nothing staged/committed/reset/cleaned)

---

## 1. Scope and non-goals

| Item | Decision |
|---|---|
| Defect | `lower_infix_expression` (`wtd/src/ast_to_mir.rs`) hardcoded every infix **result local** to `number_type()`. A comparison therefore produced an i64 result that was widened back to i1 at a Boolean sink — ill-formed IR that `llc` rejects. |
| Fix (D1) | Result local and `Rvalue::BinaryOp` result type now carry the operator's own semantic result type: `Eq|Ne|Lt|Le|Gt|Ge → boolean_type()`; `Add|Sub|Mul|Div|Mod|And|Or|Xor|Shl|Shr → number_type()`. Actual `BinaryOp` variants used; no new types; Number remains 64-bit signed. |
| NOT touched | `mir_validator.rs`, `constraint_gen.rs`, `semantic_arena.rs`, `mir_to_ir.rs`, `aria/pass manager`. The `--arena` path, `رئيسية`-keyword/main wrappers, AO-02 runtime tests, D2, S1, A1 — all OUT OF SCOPE and untouched. |

`مط` not applicable; this is a lowering-front fix. `و`/`أو`/`&&`/`||` parse as `And`/`Or` and therefore follow the Number class (unchanged behavior — they already went through `number_type()` before D1).

---

## 2. Files changed (pre-existing vs D1 separated)

**Pre-existing dirty state at start of D1 (preserved byte-for-byte, NOT mine):**
- `wtd/src/ast_to_mir.rs` — 106 content lines of pre-existing diff (all outside the target region)
- `wtd/src/mir_to_ir.rs` — 4833 · `wtd/src/semantic_arena.rs` — 1177 · `wtd/src/constraint_gen.rs` — 126

**D1 (my change, the only tracked-file delta):**
- `wtd/src/ast_to_mir.rs` — one hunk in `lower_infix_expression`. Content-level diff (`Compare-Object` of the pre-edit vs post-edit `git diff` snapshots `ao05_ast_to_mir_pre.patch` / `ao05_ast_to_mir_final.patch`) shows **exactly one hunk changed**: 24 added lines + 1 replaced line. Nothing pre-existing was removed or altered.

**New (untracked, mine):**
- `wtd/tests/ao_post_audit_05_d1_type_propagation.rs` — 8 regression tests (production path)
- `wtd/docs/compiler/AO-POST-AUDIT-05-D1-production-type-propagation-verification.md` — this report
- (pre-existing untracked from AO-03/AO-04, untouched: `AO-POST-AUDIT-03-Q1-type-propagation-evidence.md`, `AO-POST-AUDIT-03-operator-typing-contract.md`, `AO-POST-AUDIT-04-type-propagation-decision-and-plan.md`)

### The D1 hunk (before → after)

Before (`ast_to_mir.rs:5169`):
```rust
let var_type = self.semantic.number_type();
```
After (`ast_to_mir.rs:5167-5192`):
```rust
let local_id = self.next_local_id;
self.next_local_id += 1;
// AO-POST-AUDIT-05 (D1): the infix result carries the operator's own
// semantic result type. Comparisons produce منطقي (Boolean → i1);
// arithmetic, bitwise and shift operators produce عدد (Number → i64).
// Before this, every operator was hardcoded to Number, so a comparison
// result was an i64 that then had to be widened back to i1 at a Boolean
// sink (an illegal `zext i1 -> i64` immediately followed by `ret i1`).
let var_type = match op {
    BinaryOp::Eq
    | BinaryOp::Ne
    | BinaryOp::Lt
    | BinaryOp::Le
    | BinaryOp::Gt
    | BinaryOp::Ge => self.semantic.boolean_type(),
    BinaryOp::Add
    | BinaryOp::Sub
    | BinaryOp::Mul
    | BinaryOp::Div
    | BinaryOp::Mod
    | BinaryOp::And
    | BinaryOp::Or
    | BinaryOp::Xor
    | BinaryOp::Shl
    | BinaryOp::Shr => self.semantic.number_type(),
};
mir.add_local(var_type, Mutability::Immutable, None);
```

---

## 3. Rationale — the exact defect, pre-fix IR (from Q1 evidence, verbatim)

Program: `دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }`

```
define i1 @w_x641(i64 %param_0) {
  ...
  %3 = icmp eq i64 %2, 1
  %4 = zext i1 %3 to i64          ; ← result was typed Number, widened back to i64
  ret i1 %5                        ; ← %5 is that i64 value, but signature requires i1
```
`llc` rejection (verbatim):
```
A:\wtd\wtd\output.exe.ll:89:10: error: '%5' defined with type 'i64' but expected 'i1'
  ret i1 %5
         ^
```

Post-fix IR (verbatim, same program):
```
define i1 @w_x641(i64 %param_0) {
  %3 = icmp eq i64 %2, 1
  ret i1 %4
```
No `zext i1` anywhere in the module (asserted by test `d1_ir_boolean_return_is_direct_i1` over the full IR text).

---

## 4. Evidence — levels kept separate

> EXEC conclusions are NEVER inferred from IR or exit codes. The main wrapper always executes `ret i32 0`, so exit code is not an observable; runtime behaviour is observed on **stdout** (via `اطبع_عدد`, mapped to runtime `print_i64`).

### Level 1 — STATIC/MIR result typing (per operator class)

Fresh `SemanticArena` primitives: `boolean_type` id = **6** = `Boolean`; `number_type` id = **0** = `Number`.

Exact function `دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }` — production MIR locals:

| local | ty | resolved | role |
|---|---|---|---|
| local[0] | 0 | Number (i64) | parameter `أ` |
| local[1] | 6 | Boolean (i1) | **comparison result** |
| `BinaryOp Eq → local[1]` | rvalue_ty=6 | local_ty=6 | result operand type == destination local type |

16-operator sweep (`دالة تجربه(ك: عدد, ل: عدد)` with all 16 infix operators on parameters; every result consumed so MIR DCE keeps the `BinaryOp`s):

| Operator class | Operators (actual `BinaryOp` variants) | rvalue_ty → local_ty |
|---|---|---|
| Comparisons | `Eq, Ne, Lt, Le, Gt, Ge` | **6 → 6 (Boolean)** for all six |
| Arithmetic | `Add, Sub, Mul, Div, Mod` | **0 → 0 (Number)** |
| Bitwise / logical | `And, Or, Xor` | **0 → 0 (Number)** |
| Shifts | `Shl, Shr` | **0 → 0 (Number)** |

(Two extra `Add` rows from the combining return expression — expected, also Number.)

**Command:** `cargo test --test ao_post_audit_05_d1_type_propagation d1_static_comparisons_are_boolean_others_number -- --nocapture`
**Result:** `test result: ok. 1 passed` (asserts every observed operator's result type AND destination local type, per class, all 16 distinct operators present).

### Level 2 — IR

**Command:** `cargo test --test ao_post_audit_05_d1_type_propagation d1_ir -- --nocapture`
**Results:**
- `d1_ir_boolean_return_is_direct_i1 ... ok` — module contains `icmp eq i64`, `ret i1`, and **no** `zext i1`.
- `d1_ir_comparison_in_if_uses_i1_discriminant ... ok` — `اذا أ == 1 { ارجع 5 }` lowers to `icmp eq i64` + **`switch i1`**, i.e. the `اذا` condition is a genuine i1 discriminant.

CLI probe IR (verbatim, `ao05_d1_bool_ret`):
```
define i1 @w_x641(i64 %param_0) {
  %3 = icmp eq i64 %2, 1
  ret i1 %4
switch i1 %5, label %block_3 [
switch i1 %7, label %block_6 [        ; `اذا ف(1)` / `اذا ف(2)` branch on i1 results
call void @w_x627x637x628x639_x639x62fx62f(i64 111)
call void @w_x627x637x628x639_x639x62fx62f(i64 222)
```

### Level 3 — COMPILATION (proved independently of execution)

Real CLI (`target\debug\shahin.exe` on each probe, LLVM toolchain env set via `setup_env.ps1`):

| Probe | `shahin.exe` exit |
|---|---|
| `ao05_d1_bool_ret.wtd` (`ف` returning boolean) | 0 |
| `ao05_d1_if_cmp.wtd` (comparisons inside `اذا`) | 0 |
| `ao05_d1_o1_ashr.wtd` (`(-8) >> 1 == -4`) | 0 |
| `ao05_d1_o3_shl.wtd` (`1 << 63`) | 0 |

All four reached `✅ تم تجميع الملف التنفيذي بنجاح` then ran. The Rust exec tests also call `compile_to_exe` and would `.expect` on failure.

### Level 4 — EXEC (stdout, the decisive end-to-end evidence)

| Probe (source) | stdout | Contract satisfied |
|---|---|---|
| `دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }` + `اذا ف(1)` / `اذا ف(2)` | `111` (no `222`) | boolean return = i1; true branch taken, false skipped |
| `اذا ن == 9 { 909 }`, `اذا ن != 9 { 0 }`, `اذا ن < 10 { 919 }`, `اذا ن > 10 { 0 }` | `909` `919` | comparisons inside `اذا` no regression |
| `متغير س = 0 - 8`; `اذا س >> 1 == 0 - 4 { 310 } والا { 0 }` | `310` | **O-1:** `(-8) >> 1 == -4` |
| `اطبع_عدد(1 << 63)` | `-9223372036854775808` | **O-3:** `1 << 63 == i64::MIN` |

O-3 constant-folding also verified in production MIR JSON (`1 << 63` literal = `-9223372036854775808`), and the same value was **printed at runtime** (never inferred from IR alone).

**Command:** `cargo test --test ao_post_audit_05_d1_type_propagation -- --test-threads=1`
**Result:** 8 passed:
```
d1_static_comparisons_are_boolean_others_number ... ok
d1_ir_boolean_return_is_direct_i1               ... ok
d1_ir_comparison_in_if_uses_i1_discriminant     ... ok
d1_exec_boolean_return_comparison               ... ok
d1_exec_comparison_in_if_no_regression          ... ok
d1_exec_o1_arithmetic_shift_comparison          ... ok
d1_o3_shl_63_folds_to_i64_min_in_production_mir ... ok
d1_exec_o3_shl_63_runtime                       ... ok
```

---

## 5. Regression results (related suites — all green)

**Command:** `cargo test --test ao_post_audit_01_pipe_parser --test ao_post_audit_02_slice2_bitwise_lowering --test ao_post_audit_02_slice3_shift_semantics --test e033_mir_validator_pipeline --test ao_post_audit_05_d1_type_propagation -- --test-threads=1`

| Suite | Result |
|---|---|
| AO-01 pipe parser | 8 passed |
| AO-02 slice2 bitwise lowering | 5 passed |
| AO-02 slice3 shift semantics | 10 passed, **2 ignored** (pre-existing `#[ignore]` D2/A1 runtime blocks — untouched/frozen) |
| e033 mir validator pipeline | 9 passed |
| AO-05 D1 (this report) | 8 passed |

**Build sanity:** `cargo check --lib` → exit **0** (only pre-existing unused-import warnings).

---

## 6. Unresolved failures / limits (reported, NOT expanded)

- `--arena` path remains non-executable because of the pre-existing D2 illegal `zext i64 → i32` and A1 unimplemented `@رئيسيه` main wrapper. Not part of D1; AO-02 runtime tests stay `#[ignore]`.
- Canonicalizer warning `Block 1 references non-existent block 3` observed on the `والا` (else) probe. Pre-existing, non-fatal (exit 0), unrelated to type propagation.
- Without the LLVM toolchain env (`setup_env.ps1`), the CLI compile stage reports `Failed to compile runtime: program not found` — an environment artifact, not a compiler defect.
- The in-process test harness calls `اطبع_عدد` → `print_i64` via `get_c_runtime_name` (no stdlib *definitions* emitted); the CLI includes the full stdlib (`@w_x627x637x628x639_x639x62fx62f` calling `print_i64`). Both link and run against `runtime.c`.

---

## 7. Final diff-scope check

- Content-level hunk list of `ast_to_mir.rs`: **only the D1 hunk** differs from the pre-edit snapshot (`Compare-Object` pre/post patch: 24 `+` lines + 1 replaced line; zero pre-existing lines lost).
- Tracked files carrying a change attributable to me: **only `wtd/src/ast_to_mir.rs`**. `mir_to_ir.rs`, `semantic_arena.rs`, `constraint_gen.rs`, `mir_validator.rs` untouched; all pre-existing diffs preserved.
- New untracked files: the D1 test file, this report, and the pre-existing AO-03/AO-04 docs.
- Nothing staged / committed / reset / cleaned. CLI artifacts (`output.exe*`) and the throwaway evidence dumper were removed; `git status` shows no residue.

---

## 8. STOP — requested action

D1 is complete and evidenced at all four levels (STATIC/MIR, IR, COMPILATION, EXEC), with per-operator-class proof and no `اذا` regression or O-1/O-3 change. **Stopping here for architectural closure review.** D2, S1, A1 and the AO-02/AO-04 follow-ons remain UNAUTHORIZED.