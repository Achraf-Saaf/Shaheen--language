# AO-POST-AUDIT-03 — Operator Typing & Runtime Evidence Contract

**Status: CONTRACT DRAFT — PENDING ARCHITECT REVIEW**

- Scope: operators `&` `|` `^` `<<` `>>` (bitwise AND/OR/XOR, logical/arithmetic left/right shift).
- Phase: **READ-ONLY**. No source, test, spec, or `mir_validator.rs` change is made by this
  document. This file is the only artifact produced.
- Explicitly out of scope: `constraint_gen` semantics changes, legacy `ast_to_mir` migration,
  range-`for` / `LoopKind::For` / `كرر`, PGR03/PGR04, frozen tracks, any new integer width or
  global signedness migration.
- All file:line references below are from the working tree at investigation time
  (`milestone/i9.3`, HEAD `7d0ac19`). The executable evidence in §1.8 was produced with the
  current `target/debug/shahin.exe` (last built 2026-10-09 17:37), freshly from the working-tree
  sources (last edited 2026-10-09 17:18 for the relevant lowering files).

---

## 0. Evidence conventions

This contract separates three kinds of evidence and never substitutes one for another:

| Class | Meaning | How it is checked |
|---|---|---|
| **STATIC** | Source/AST/type-arena state or an emitted diagnostic, before any LLVM | unit/integration test on parser, `SemanticArena`, or `arena_to_mir` |
| **IR** | Text of the generated LLVM IR (`generate_ir_from_mir`) | string assertion on the IR |
| **EXEC** | `compile_to_exe` + `run_exe` actually build and run | process test (currently partially blocked, see §1.8, §4) |

A passing IR test is **not** runtime proof. This is an explicit architect requirement carried
over from AO-POST-AUDIT-02.

---

## 1. Current-state trace (evidence-backed)

### 1.1 Lexing (operator tokens)

| Operator | Token | Evidence |
|---|---|---|
| `&` | `Token::Ampersand` | `src/lexer.rs:881` |
| `|` | `Token::Pipe` | `src/lexer.rs:884` |
| `^` | `Token::Caret` | `src/lexer.rs:885` |
| `<<` | `Token::Shl` | `src/lexer.rs:891-893` |
| `>>` | `Token::Shr` | `src/lexer.rs:898-903` |

Known lexer quirk (pre-existing, not fixed here): ASCII `||` is emitted as two `Token::Pipe`,
not a single token; only the Arabic `أو` / `||` string forms are recognized downstream.

### 1.2 Parser / AST (syntax authority)

- Precedence enum and ordering (`src/parser.rs:8-25`):
  `Lowest < Or < And < BitwiseOr < BitwiseXor < BitwiseAnd < Equals < LessGreater < Shift < Sum
  < Product < Prefix < Call < Cast < Index < Dot`.
- Precedence binding (`src/parser.rs:2066-2082`): `Ampersand → BitwiseAnd`, `Pipe → BitwiseOr`,
  `Caret → BitwiseXor`, `Shl | Shr → Shift`.
- Operator string mapping in `parse_infix_expression` (`src/parser.rs:1495-1502`):
  `&` → `"&"`, `|` → `"|"`, `^` → `"^"`, `<<` → `"<<"`, `>>` → `">>"`.
- The AST node is `InfixExpression { left, operator, right, .. }` (`src/parser.rs:1508-1514`).
- `LANGUAGE_GRAMMAR.md` §7.1 is the declared syntax authority for this precedence; §7.7 defines
  `for` using `الى` (unchanged, frozen by AO-02).

### 1.3 ConstraintGen — the *shadow* type engine (NOT the production authority)

`src/type_inference/constraint_gen.rs::visit_infix_expression` (`:456-495`):

- `+ - * / %` (`:463-469`): unify a fresh var with both operands and require the `قابل_للجمع`
  trait; result = fresh var.
- `== != < > <= >=` (`:470-475`): unify a fresh var with both operands; result = `Boolean`.
- `&& ||` (`:476-481`): unify both; result = `Boolean`.
- `=` (`:482-486`): unify with rhs; result = `Void`.
- **`_` catch-all (`:487-492`)**: creates a fresh var, unifies it with both operands via
  `ConstraintOrigin::BinaryOp`, and sets the node to `TypeTerm::Var(fresh)` — i.e. **no numeric
  constraint on the operands and no concrete result type.**
- Number literals are typed `PrimitiveType::Number` (`:309`).

There is **no arm for `& | ^ << >>`**; they fall into `_`.

Critically, this engine runs in **shadow mode only**: `src/main.rs:1299-1307` calls
`shadow_mode::run_shadow(...)` and then `src/main.rs:1321` only *compares* its facts against the
arena (`extract_old_facts`). Its result is **not applied** to the pipeline that reaches MIR/IR.
Therefore ConstraintGen is **not** the production typing authority for these operators.

### 1.4 SemanticArena — the production typing authority observed by codegen

`src/semantic_arena.rs::result_type_for_operator` (`:4170-4204`) is the operand/result typing
table actually on the codegen path:

- `+` (`:4172-4186`): `Str + Str → Str`; numeric + numeric → `Float`/`Number`; else `Unknown`.
- `- * / %` (`:4187-4199`): numeric + numeric → `Float`/`Number`; else `Unknown`.
- `== != < > <= >=` (`:4200`): `Boolean`.
- `و && أو ||` (`:4201`): `Boolean`.
- **`_ => ArenaTypeKind::Unknown` (`:4202`).**

There is **no arm for `& | ^ << >>`** → they resolve to `Unknown`.

`visit_infix_expression` (`:5970-6042`) computes `result` at `:6034-6038` via
`lt.result_type_for_operator(&rt, op_str)` and stores it with `set_node_type(id, result)` at
`:6040`. `set_node_type` (`:1760-1764`) interns the kind and writes **both** `node_types` and
`node_type_ids`. `type_of` (`:3376-3378`) reads `node_type_ids`.

`ArenaTypeKind::Unknown → ShahinType::Unknown` at `:1605`.

> **Finding T1 (contract-critical):** the five operators have **no entry** in the production
> result-type table; the only production answer is `Unknown`. There is likewise **no operand
> validation** for them (the `_ => {}` arm at `:6031`), so `نص & نص` is accepted (no error) and
> `عدد & نص` is not rejected by this table (any rejection seen in the CLI comes from another
> engine — see §1.8 probe F).

### 1.5 arena_to_mir — semantic type → MIR

- `map_semantic_type` (`src/arena_to_mir.rs:587-599`, `:788`): `Number → ShahinType::Number`,
  `Int32 → Int32`, `Int64 → Int64`, `Boolean → Boolean`, `Unknown → ShahinType::Unknown`.
- `mir_type_of` (`:1162-1174`) returns the semantic `TypeId` for a node.
- `fresh_local_typed` (`:914-926`) stores that `TypeId` verbatim on the MIR local.
- `LetStatement` lowering (`:3981-4019`): the local's type is
  `mir_type_of(value)` else fallback `number_type()`; the assignment carries
  `Rvalue::Use(mir_type_of(value).unwrap_or(number_type()), ..)`.
- `Node::InfixExpression` lowering (`:4567-4665`):
  - operator mapping (`:4591-4599`): `و | && | &` → `BinaryOp::And`, `أو | او | || | |` →
    `BinaryOp::Or`, `^` → `Xor`, `<<` → `Shl`, `>>` → `Shr`.
  - `_` fallback (`:4601-4618`): pushes `AO-POST-AUDIT-02: المشغّل '{}' غير مدعوم في خفض MIR
    (لا يوجد تعيين BinaryOp)` and returns `Constant::Int(0)` (AO-02 Slice 2 — no silent
    `Int(0)`).
  - static shift-amount diagnostic (`:4625-4643`): a `NumberLiteral` rhs outside `[0,63]` pushes
    `AO-POST-AUDIT-02: مقدار الإزاحة {} خارج المجال الصالح [0, 63] للمشغّل '{}'`.
  - result local (`:4647-4665`): `fresh_local_typed(mir, mir_type_of(expr_id))` else
    `fresh_local_typed(mir, number_type())`; `result_ty` likewise falls back to
    `number_type()`.

### 1.6 MIR → LLVM IR (`mir_to_ir`)

Width mapping (`shahin_type_to_ir`):

| ShahinType | IR | Evidence |
|---|---|---|
| `Boolean` | `i1` | `src/mir_to_ir.rs:1290` |
| `Number`, `Int64` | `i64` | `:1296` |
| `Int32` | `i32` | `:1298` |
| `Unknown` | `i32` | `:1487` |

`mir_type_to_ir` default `_ => "i32"` (~`:7276`).

Binary-op emission (`:4101-4530`):

- `result_type` for comparisons is `i1`; otherwise `lhs_type` (`:4239`).
- `dest_type` is the destination local's type, defaulting to `i64` (`:4460-4468`).
- **Width reconciliation (`:4474-4518`) is unconditional `zext`** for any non-pointer width
  change: `zext <result_type> %reg to <dest_type>`. `zext` is only legal when the destination is
  **wider**. If `result_type = "i64"` and `dest_type = "i32"`, this emits illegal IR
  (`zext i64 … to i32`) and `llc` fails.

Shift lowering:

- `Shr` → `ashr` (arithmetic) and `Shl` → `shl` (~`:7406`); O-1 frozen semantics.
- `if matches!(op, BinaryOp::Shl | BinaryOp::Shr) { emit_shift_amount_guard(...) }` (`:4430-4434`).
- `emit_shift_amount_guard` (`:7431-7475`): `icmp slt <ty> <amt>, 0`; `icmp uge <ty> <amt>, 64`;
  `or i1`; `br i1 %bad, label %shift_trap_N, label %shift_ok_N`; trap block `call void
  @llvm.trap()` + `unreachable`; valid block is `shift_ok_N`. `declare void @llvm.trap()` at
  `:524`. O-2 frozen.

### 1.7 Constant folding / canonicalization (must agree with runtime)

- `src/mir_canonicalize.rs:565-566`: `Shl`/`Shr` fold only when `(0..64).contains(&rhs)`, using
  `wrapping_shl`/`wrapping_shr`.
- `src/mir_optimize.rs::fold_binary_op` (`:472`; shift folds at `:577-578`): guarded
  `*b >= 0 && *b < 64`. Identity folds at `:525-526`, `:1210`, `:1214`.
- Fold and runtime therefore agree on range; both are guarded so LLVM never sees a poison
  amount.

### 1.8 Executable evidence (fresh, read-only; scratch files in the approved temp dir)

Driver path confirmed: `src/main.rs:1137` parse → `:1291 convert_program` → `:1305 run_shadow`
→ `:1315 sema.analyze` → `:1431-1435 generate_mir` → `:1471 mir_functions = arena_mir_functions`
→ `:1827 generate_ir_from_mir` → `:1859 ir_code` → `:1893 compile_to_exe` → `:1909 run_exe`.

| Probe | Source shape | Observed IR | Result |
|---|---|---|---|
| A | `متغير ن = 1 >> س` with `س = 3` | constant-folded; prints `0` | EXEC pass (exit 0) |
| B | helper fn `(س: عدد)` with `متغير ن = 1 >> س` | all `alloca i64`; `%8 = ashr i64 1, %3`; guard `icmp slt/uge`, `br i1 %6, label %shift_trap_7, label %shift_ok_7`, `call void @llvm.trap()`, `unreachable` | EXEC pass (exit 0) |
| C | helper fn `(أ: عدد)` with `متغير ن = أ & 1` | `%4 = and i64 %3, 1`; all `alloca i64` | EXEC pass (exit 0) |
| D | helper fn `(أ: عدد)` with `متغير ع = أ == 1` then `إذا ع` | local `ع` = `alloca i64`; `%5 = icmp eq i64 %4, 1`; `%6 = zext i1 %5 to i64` | EXEC pass (exit 0) |
| E | `دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }` | `define i1 @…`; `%1 = alloca i64`; `%4 = zext i1 %3 to i64`; `store i64 %4, i64* %1`; `%5 = load i64`; **`ret i1 %5`** (i64 value returned as i1) | EXEC **fail** (exit 1) |
| F | `متغير ن = "a" + 1` | — | exit 1, `[errorE20003] تضارب في الأنواع: نص لا يتطابق مع عدد` emitted from the legacy/shadow engine (`src/semantic/mod.rs:1756`), not from `result_type_for_operator` |

> **Finding T2 (contract-critical; new):** Probes B–D show that the operator result **local** is
> `i64` even where `result_type_for_operator` would say otherwise (`==` should be `Boolean → i1`
> per `:4200`). Together with the `zext i1 → i64` in D/E, this means the semantic infix result
> type is **not reaching `arena_to_mir`** for these nodes; lowering falls back to
> `number_type()` (i64). The exact mechanism is **not yet proven** and is recorded as **Open
> Question Q1**. Consequences:
>
> - For `& | ^ << >>` the current fallback happens to be self-consistent (i64 op result into
>   i64 local); the latent `zext i64 → i32` (below) therefore **did not reproduce** in B/C.
> - The AO-02 `alloca i32` / `zext i64 … to i32` symptom remains **unreproduced by these
>   constructs**. It is only reachable if some construct actually materializes an `Unknown`/`i32`
>   destination local while the op emits i64 (mapping `Unknown → i32` at `:1487`, default `i32`
>   at `:7276`, unconditional `zext` at `:4500-4508`). That construct must be pinned before any
>   EXEC claim for shift semantics is accepted. This is the top open item.
> - Probe E produced genuinely invalid IR (`ret i1` of an i64) and failed to build — additional
>   evidence that operator/ABI result typing is not reliably materialized.

> **Finding T3:** `نص & نص` acceptance (§1.4) and `عدد & نص` rejection (§ probe F, via the
> legacy/shadow engine) are produced by **different** engines; neither is the arena result-type
> table. AO-03 must not assume `نص & نص` is valid or invalid by contract — it requires its own
> authorized scope.

---

## 2. Proposed per-operator typing rules (draft)

Assumptions fixed by the frozen record: existing signed 64-bit `Number` / `Constant::Int`; no new
types/widths; `Shr` = arithmetic (`ashr`); valid shift amount `[0,63]`.

**Canonical result:** when all operands are valid, every one of `& | ^ << >>` has result type
`Number` (i64).

### 2.1 `&` (AND), `|` (OR), `^` (XOR)

| Aspect | Rule |
|---|---|
| Accepted operands | both operands integer-numeric (`Number`; `Int32`/`Int64`/`Byte`/`Char` only insofar as they already exist and are integer kinds) |
| Rejected operands | `نص`, `منطقي`/Boolean, `Float`/`Float64`, struct/enum/array/optional/pointer, function, unit |
| Result type | `Number` (i64) |
| Compile-time validation | both operands must be integer-numeric; else a hard diagnostic |
| Invalid-case behavior | compile-time diagnostic; no silent coercion; rejection recorded as a lowering/semantic error (mirrors AO-02 Slice 2 diagnostic style) |
| Relation to 64-bit `Number` | operates on the signed 64-bit representation; no width change |

### 2.2 `<<` (SHL), `>>` (SHR)

| Aspect | Rule |
|---|---|
| Accepted operands | lhs integer-numeric; rhs integer-numeric (shift amount) |
| Rejected operands | any non-integer on either side |
| Result type | `Number` (i64) |
| Amount range | static: `[0,63]`; out-of-range → compile-time diagnostic (already in `arena_to_mir:4625-4643`) |
| Runtime amount | dynamic amount out of `[0,63]` → deterministic trap **before** the LLVM shift (already `emit_shift_amount_guard:7431-7475`) |
| `>>` semantics | arithmetic right shift (`ashr`); `-8>>1 == -4`; `i64::MIN>>1 == -4611686018427387904` (O-1) |
| `<<` semantics | `1<<63 == i64::MIN` (O-3); no new width |
| Relation to 64-bit `Number` | both operands and the result are i64 in IR |

**Where the rules must live (proposed, subject to review):**
1. `SemanticArena::result_type_for_operator` (`src/semantic_arena.rs:4170-4204`): add explicit
   `& | ^ << >>` arms returning `Number` for integer-numeric operands, and a validation
   diagnostic for non-integer operands. This is the production authority.
2. `constraint_gen::visit_infix_expression` (`:456-495`): add mirror arms so the *shadow* engine
   agrees (result `Number`, operands constrained to numeric). Shadow must remain non-authoritative.
3. Optionally, an explicit check in `arena_to_mir` lowering that the destination local type is
   `Number` for these ops (defence in depth against Q1).

---

## 3. Invariants and exclusions

### 3.1 Invariants (must hold after the slice)

- **I-1** — For valid integer operands, the result type of each of `& | ^ << >>` is `Number`
  (i64) consistently across `SemanticArena`, `arena_to_mir`, MIR, and IR.
- **I-2** — The five operators never accept a non-integer operand; no implicit
  string/bool/float conversion.
- **I-3** — For the five operators, operand type == result type == `i64` in IR; no widening or
  narrowing cast is emitted for their result.
- **I-4** — Static shift amount outside `[0,63]` is a compile-time error; a dynamic amount is
  range-guarded before the LLVM shift; no LLVM poison.
- **I-5** — If `constraint_gen` arms are added, shadow results agree with `SemanticArena` but the
  shadow engine never becomes the codegen authority.
- **I-6** — `mir_optimize` folds and `mir_canonicalize` evaluations agree with runtime for all
  five operators.

### 3.2 Exclusions (must not be changed by this slice)

- **E-1** — No new integer types/widths (`i8`/`i16`/`i32` ops, `u64`, etc.).
- **E-2** — No global signedness/width migration.
- **E-3** — `نص & نص` acceptance/rejection is **not** defined here; its own authorized scope.
- **E-4** — No range-`for` lowering/inference, no `LoopKind::For` change, no `كرر`, no PGR03/PGR04,
  no reopening of frozen tracks, no `mir_validator.rs` change.
- **E-5** — No `ast_to_mir` legacy-path migration in this slice (declared limitation; legacy path
  lacks the AO-02 diagnostics).
- **E-6** — The general `mir_to_ir:4474-4518` cast bug (`zext` used for narrowing) is **not** fully
  redesigned here; this slice only requires that the five operators never reach it. A separate
  authorized cast-safety slice may fix it generally.

---

## 4. Test matrix (static / IR / executable separated)

| # | Kind | Assertion | Current status |
|---|---|---|---|
| T-1 | STATIC | `result_type_for_operator(Number, "&"/"|"/"^"/"<<"/">>")` == `Number` | to add (fails today: `Unknown`) |
| T-2 | STATIC | `result_type_for_operator` rejects `نص`/`منطقي`/`Float` operands with a diagnostic | to add (fails today: no arm) |
| T-3 | STATIC | `arena_to_mir` result local for `Number & Number` is `Number` (not `Unknown`) | to add |
| T-4 | STATIC | static shift amount `1 << 64` / `1 >> 64` emits the AO-02 amount diagnostic | exists (AO-02 Slice 2) — keep |
| T-5 | IR | `Number & Number` emits `and i64`, no cast | to add (currently `and i64` but via fallback) |
| T-6 | IR | `>>` emits `ashr i64` (not `lshr`) | exists (AO-02 Slice 3) |
| T-7 | IR | shift emits the `shift_trap_*`/`shift_ok_*` guard + `llvm.trap` | exists (AO-02 Slice 3) |
| T-8 | IR | a valid `& | ^ << >>` chain emits **no** `zext i64 … to i32` and no `alloca i32` | to add (depends on Q1) |
| T-9 | EXEC | `echo 3 | prog`-style dynamic shift builds and prints arithmetic result (`-8>>1==-4`) | blocked (§1.8; Q1 + cast bug) |
| T-10 | EXEC | dynamic out-of-range shift traps deterministically | blocked (same) |
| T-11 | EXEC | `1<<63` prints `-9223372036854775808` (`i64::MIN`) | blocked (same) |
| T-12 | STATIC | `constraint_gen` mirror rules agree with `SemanticArena` (shadow parity) | to add |

EXEC tests T-9..T-11 must be reported as IR-evidence-only until Q1 and the cast defect are
resolved; they must **not** be marked runnable based on IR presence.

---

## 5. Smallest implementation slice (post-authorization)

Ordered, each independently reviewable:

1. **S1 — Typing authority (smallest core).**
   Files: `src/semantic_arena.rs` (`result_type_for_operator` + the `visit_infix_expression`
   match). Add the four/5 arms and the non-integer diagnostic. Expected effect: `type_of(infix)`
   for these ops becomes `Number`; T-1/T-2/T-3 become green.
   Risk: `result_type_for_operator` is shared by all consumers of arena node types; adding arms
   could change downstream assumptions if any consumer relied on `Unknown`. Mitigation: scope the
   change to the five operators only and add T-8.
2. **S2 — Shadow parity.**
   Files: `src/type_inference/constraint_gen.rs`. Add mirror arms. Risk: shadow engine must not
   become authority; scope strictly to constraint emission.
3. **S3 — Root-cause Q1.**
   Add a STATIC test that asserts `sema.type_of(<infix node>) == Boolean` for `==` immediately
   after `analyze` (a Boolean, not Unknown/absent). If it fails, the missing-type mechanism is
   proven and fixed; if it passes, `arena_to_mir` is reading a different node/arena and that is
   fixed. This must precede any EXEC claim.
4. **S4 — Cast safety (optional, may be its own slice).**
   Files: `src/mir_to_ir.rs:4474-4518`. Select `trunc`/`zext`/`sext` by integer width instead of
   unconditional `zext`; or assert result_type == dest_type for the five ops. Risk: shared cast
   path for every operator; guard with regression tests.
5. **S5 — Tests** per §4.

Absolute prohibitions for all of S1–S5 (from AO-03/AO-02): no `constraint_gen` authority change,
no `mir_validator.rs` edit, no legacy `ast_to_mir` migration, no range-`for`/`LoopKind::For`/`كرر`,
no PGR03/PGR04/frozen-track reopening, no new widths, no commit/stage/reset/stash.

---

## 6. Verifiable acceptance criteria

The contract is satisfied (and only then may "operator typing complete" be declared) when:

1. **AC-1 (authority):** `SemanticArena::result_type_for_operator` returns `Number` for
   `& | ^ << >>` on integer-numeric operands, and returns a rejection for non-integer operands —
   proven by T-1/T-2.
2. **AC-2 (materialization):** For a parsed source containing each operator, `arena_to_mir`
   assigns the result local type `Number` (no `Unknown` fallback) — proven by T-3, with Q1
   resolved.
3. **AC-3 (IR):** The generated IR for valid `& | ^ << >>` contains no `alloca i32`, no
   `zext i64 … to i32`, `Shr` uses `ashr`, and the shift guard is present — proven by T-5..T-8.
4. **AC-4 (executable):** At least one dynamic-amount program and one constant program for each
   operator compile via `compile_to_exe`, run via `run_exe`, and print the arithmetic-correct
   result (`-8>>1 == -4`, `1<<63 == i64::MIN`); an out-of-range dynamic amount traps — proven by
   T-9..T-11. Until these run, the status remains **IR-evidence-only**.
5. **AC-5 (parity):** `constraint_gen` shadow results agree with `SemanticArena` for the five ops
   — proven by T-12.
6. **AC-6 (guardrails):** No file outside S1–S5's declared scope is modified; `mir_validator.rs`
   is byte-identical; no commit/stage/reset/stash occurred.

**This draft does not itself satisfy any AC.** It records the current state, the proposed rules,
and the evidence plan. `CONTRACT DRAFT — PENDING ARCHITECT REVIEW`.

---

## Appendix A — Open questions

- **Q1 (blocker for EXEC):** Why does the semantic infix result type (`Boolean` for comparisons,
  `Unknown` for the five ops) not reach `arena_to_mir` (observed i64 fallback in probes B–E)?
  Proposed proof/fix: S3. Until resolved, EXEC evidence is not admissible.
- **Q2:** The exact construct that triggers `alloca i32` + `zext i64 … to i32` (AO-02 observation)
  was not reproduced. Must be pinned before AC-3/AC-4.
- **Q3:** Byte-encoding of CLI diagnostics on Windows (the temp output is not UTF-8-clean to the
  shell); Arabic-message greps must be done with UTF-8-aware tooling to avoid false negatives.

## Appendix B — Evidence index (file:line)

- Lexer: `src/lexer.rs:881,884,885,891-893,898-903`
- Parser: `src/parser.rs:8-25,1495-1502,1508-1514,2066-2082`
- ConstraintGen: `src/type_inference/constraint_gen.rs:309,456-495`
- Shadow-only: `src/main.rs:1299-1307,1321`
- SemanticArena: `src/semantic_arena.rs:1605,1760-1764,3376-3378,4170-4204,5970-6042,4501-4511`
- arena_to_mir: `src/arena_to_mir.rs:587-599,788,914-926,1162-1174,3981-4019,4591-4665`
- MIR→IR: `src/mir_to_ir.rs:524,1290,1296,1298,1487,4239,4430-4434,4460-4530,7406,7431-7475`
- Folding: `src/mir_canonicalize.rs:565-566`; `src/mir_optimize.rs:472,525-526,577-578,1210-1214`
- Executable: `src/qamar/compile.rs:40,93-107,121,174`; `src/main.rs:1137,1291,1305,1315,1431-1435,1471,1827,1859,1893,1909`
- Frozen record: `spec/contract.md §14.1/§14.2/§14.3`; `spec/03_operators.md §3.12`; `LANGUAGE_GRAMMAR.md §7.1/§7.7`
- Mirror `src/mir.rs`: `BinaryOp` enum `:240-257`; `LocalDecl.ty` `:146`; `MirFunction` `:578-603`
