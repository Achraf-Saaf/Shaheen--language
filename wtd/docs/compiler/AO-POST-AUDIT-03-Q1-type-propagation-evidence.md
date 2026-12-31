# AO-POST-AUDIT-03-Q1 — MIR Result-Type Propagation Audit

**Status: `READ-ONLY AUDIT COMPLETE — IMPLEMENTATION PENDING ARCHITECT APPROVAL`**

- Task: `AO-POST-AUDIT-03-Q1` (Q1 / T2 blocker).
- Mode: READ-ONLY evidence audit. Implementation **NOT AUTHORIZED**.
- Scope: determine the *actual* source of the infix-expression result type, and why
  the semantic type does not reach `arena_to_mir`; separate root cause from symptoms.
- Repository: `A:\wtd` (git path root; crate at `wtd/`). Branch `milestone/i9.3`, HEAD `7d0ac19`.
- Nothing in the working tree was modified, staged, committed, reset, or cleaned. The only
  file added by this task is this report.

> **Note on line numbers.** All `file:line` anchors refer to the current tree as read during
> this audit. The crate is double-spaced (a blank line between most lines); line numbers are
> authoritative for the build under audit (fresh `target/debug/shahin.exe`, 2026-10-09).

---

## 0. Headline finding (read this first)

The AO-POST-AUDIT-03 draft assumed that `SemanticArena::result_type_for_operator` is the
production typing authority and that it "does not reach `arena_to_mir`". The audit shows this
premise is **wrong for the production path**, and it conflates two different pipelines:

1. **Default/production path** (no flag). Selected at `wtd/src/main.rs:783`
   (`use_arena = raw_args.iter().any(|a| a == "--arena")`) and gated at `main.rs:1281`.
   With no `--arena`, the arena block (`main.rs:1281`–`1965`, ending in `return;` at `1963`)
   is **skipped entirely**. Execution falls through to the "old path" (`main.rs:1969`+):
   - `analyzer.analyze_with_arena(&normalized_program, &mut sema_arena)` at `main.rs:1983`
     (the **legacy** `SemanticAnalyzer`, bridged into a `SemanticArena`),
   - `generate_mir_from_program(...)` at `main.rs:2079` — i.e. **legacy `ast_to_mir`**,
     whose only "arena" input is `&mut sema_arena`.
   - `SemanticArena::analyze` and `arena_to_mir` are **never called** on this path.
2. **Experimental path** (`--arena`). `convert_program` → `sema.analyze` (`main.rs:1315`,
   runs `SemanticArena::visit_infix_expression` / `result_type_for_operator`) → `arena_to_mir`
   (`main.rs:1435`).

**Consequence:** the production infix result type is decided by
`ast_to_mir::lower_infix_expression` (`wtd/src/ast_to_mir.rs:5169`), which **hardcodes every
infix result to `self.semantic.number_type()` (Number → i64)**. `result_type_for_operator`
and `ConstraintGen` are not consulted at all on the production path.

The default CLI stage label `4b️⃣ جاري تحويل AST إلى MIR...` (`main.rs:2023`) — not the arena
wording `🔄 جاري تحويل Arena AST إلى MIR...` (`main.rs:1427`) — is the direct observable proof
of which pipeline ran.

The "semantic type does not reach `arena_to_mir`" symptom therefore has **two unrelated
upstream causes**, not one shared one:

- **D1 (production / `ast_to_mir`)** — infix result hardcoded to Number, so comparisons
  (`== != < <= > >=`) are i64 instead of i1. Latent; breaks when the value reaches an i1 sink.
- **D2 (experimental / `--arena`)** — `result_type_for_operator` has no arm for ASCII
  `& | ^ << >>`, returning `Unknown` (`semantic_arena.rs:4202`), which maps to `i32`
  (`mir_to_ir.rs:1487`) while operands are i64.

They **share only a downstream cast/return surface** in `mir_to_ir`
(`wtd/src/mir_to_ir.rs:4474-4518` and the `ret` emission), which is why they can *look* like
one bug. Upstream, they are independent.

---

## 1. Q1-A — Type-source trace

### 1.1 Method and pipeline selection

The CLI selects the pipeline from the argv flag at `wtd/src/main.rs:783`:

```
let use_arena = raw_args.iter().any(|a| a == "--arena");
```

- Default invocation (`shahin.exe FILE`) → `use_arena == false` → `main.rs:1281` block skipped
  → **`ast_to_mir` production path** (`main.rs:2023`, `main.rs:2079`).
- `shahin.exe --arena FILE` → **arena path** (`main.rs:1281`–`1965`).

Both runs emit different stage labels, which is the primary observable discriminator:

| Label | Default | `--arena` | Source |
|---|---|---|---|
| `Arena` semantic engine | — | `🔄 جاري تحويل Arena AST إلى MIR...` | `main.rs:1427` |
| MIR JSON dump | — | `📊 MIR Summary (JSON):` | `main.rs:1459` |
| Legacy MIR conversion | `4b️⃣ جاري تحويل AST إلى MIR...` | `4c️⃣ ...` only | `main.rs:2023` |
| LLVM emission | `4c️⃣ ...` | `4c️⃣ ...` | `main.rs:2341` / `main.rs:1823` |

The reproducer in §6 covers: `س == ص`, `س + ص`, `س & ص`, `س << ص`, `س >> ص`.

### 1.2 Comparison `س == ص`

| Stage | Default/production (`ast_to_mir`) | `--arena` (`arena_to_mir`) |
|---|---|---|
| AST | `InfixExpression { operator: "==" }` | same |
| Lowering site | `ast_to_mir.rs:4909` `lower_infix_expression` | `arena_to_mir` infix arm |
| Operator mapping | `ast_to_mir.rs:5153` `"==" => BinaryOp::Eq` | mapped to `BinaryOp::Eq` |
| **Result type used** | `ast_to_mir.rs:5169` `let var_type = self.semantic.number_type();` → **Number (i64)** | `semantic_arena.rs:4200` `"==" … => ArenaTypeKind::Boolean` → **Boolean (i1)** |
| MIR result local | `mir.add_local(Number, …)` (`ast_to_mir.rs:5170`) | `add_local(Boolean, …)`; JSON `"ty": 6` |
| MIR rvalue | `Rvalue::BinaryOp(Number, Eq, …)` (`ast_to_mir.rs:5174`) | `Assign(13, binop(Eq, …))`, dest `ty 6` |
| `mir_to_ir` result type | `mir_to_ir.rs:4239` `is_comparison → "i1"` | same |
| `mir_to_ir` dest type | `mir_to_ir.rs:4460-4468` `local_types[local]` = `"i64"` | `"i1"` |
| Emitted cast | `zext i1 → i64` (`mir_to_ir.rs:4500-4508`) | none (types match) |
| LLVM IR | `%4 = icmp eq i64 … ; %5 = zext i1 %4 to i64` | `%3 = icmp eq i64 … ; store i1 %3` |

- Expected semantic type: **Boolean**.
- Recorded type in production: **Number** (wrong). Recorded in `--arena`: **Boolean** (right).
- Source of the type used in lowering: production = `number_type()` hardcoded; `--arena` =
  `SemanticArena::result_type_for_operator`.
- Default coercion: `mir_to_ir` widens i1→i64 with `zext`.

### 1.3 Arithmetic `س + ص`

| Stage | Default | `--arena` |
|---|---|---|
| Mapping | `ast_to_mir.rs:5148` `Add` | `Add` |
| Result type | `number_type()` (i64) — `ast_to_mir.rs:5169` | `result_type_for_operator` `"+"` → `Number` (`semantic_arena.rs:4181`) |
| MIR/IR | `add i64` | `add i64` |
| Exec | exit 0 | exit 0 (no cast) |

Both paths agree (**Number/i64**). No defect for arithmetic.

### 1.4 Bitwise `س & ص` (same for `| ^`)

| Stage | Default | `--arena` |
|---|---|---|
| Mapping | `ast_to_mir.rs:5159` `"&" => BinaryOp::And` | arena maps `& → And` |
| Result type | `number_type()` (i64) — `ast_to_mir.rs:5169` | `result_type_for_operator`: **no arm** for `"&"` → `_ => Unknown` (`semantic_arena.rs:4202`) |
| MIR local | Number/i64 | `Unknown`; JSON `"ty": 11` |
| `mir_to_ir` dest | `"i64"` (matches result → no cast) | `Unknown → "i32"` (`mir_to_ir.rs:1487`) ≠ result `"i64"` |
| Emitted cast | none | `zext i64 → i32` (**illegal narrowing**) |
| LLVM | `and i64` | `and i64` then `zext i64 … to i32` |
| Exec | exit 0 (five-op output correct: `6&2=2`, `6\|2=6`, `6^2=4`) | exit 1: llc `invalid cast opcode for cast from 'i64' to 'i32'` |

- Expected: **Number** (there is no `نص & نص` question here; operands are `عدد`).
- Production records Number (correct by coincidence of the hardcode).
- `--arena` records **Unknown** (wrong) — this is the T2/T1 defect.

### 1.5 Shift `س << ص`, `س >> ص`

| Stage | Default | `--arena` |
|---|---|---|
| Mapping | `ast_to_mir.rs:5162-5163` `Shl`/`Shr` | arena maps to `Shl`/`Shr` |
| Result type | `number_type()` (i64) | `_ => Unknown` (`semantic_arena.rs:4202`) → `"ty": 11` |
| IR opcode | `shl i64` / `ashr i64` | same + illegal `zext i64→i32` |
| Guard | `mir_to_ir.rs` shift-amount guard emitted (`shift_trap_*`/`shift_ok_*`, `llvm.trap`) | same |
| Exec | exit 0 (`6<<2=24`, `6>>2=1`) | exit 1 (same cast error as §1.4) |

Note: O-1 (`Shr` = arithmetic `ashr`) and O-2 (amount guard `[0,63]`) are present in the shared
`mir_to_ir` lowering on **both** paths (observed `ashr i64` and the `shift_trap` blocks).

### 1.6 The default production defect — comparison into a boolean sink

The hardcoded Number result only breaks when the value reaches an **i1-typed sink**. Reproducer
`ao03_cmp_ret.wtd`:

```
دالة ف(أ: عدد) -> منطقي {
    ارجع أ == 1
}
```

Observed LLVM IR (default path, `4b️⃣`):

```llvm
define i1 @w_x641(i64 %param_0) {
  ...
  %3 = icmp eq i64 %2, 1
  %4 = zext i1 %3 to i64     ; <- result widened to i64 by ast_to_mir's number_type()
  ...
  ret i1 %5                  ; <- %5 is i64; function returns i1
}
```

llc: `error: '%5' defined with type 'i64' but expected 'i1'` (exit 1).

In condition position the same wrong type is *tolerated* because the condition is lowered as a
`switch i64` on 0/1 truthiness (observed `switch i64 %53` in `ao03q1_all_v2`), and boolean
contexts such as `إذا` still behave correctly (`ao03q1_cmp_if` printed the else branch `9`).

### 1.7 Corroborating internal inconsistency

`ast_to_mir` **already knows** comparisons are Boolean in other contexts:

- `ast_to_mir.rs:4378-4395` (match-arm `Pattern::IntLiteral`): `let bool_type = self.semantic.boolean_type();` then `Rvalue::BinaryOp(bool_type, BinaryOp::Eq, …)` and `SwitchInt` on `bool_type`.
- `ast_to_mir.rs:4801-4808` (range-`for` bound): `bool_type` with `BinaryOp::Le`.

Only the general infix path (`ast_to_mir.rs:5169`) uses `number_type()`. This is a single-point
inconsistency, not a systemic "missing type propagation".

---

## 2. Q1-B — Actual authority

| Concern | Production path (default) | `--arena` path |
|---|---|---|
| In-memory semantic model | legacy `SemanticAnalyzer` bridged into `SemanticArena` (`semantic/mod.rs:2893-2988`) | `SemanticArena::analyze` (`semantic_arena.rs:1260`) |
| Infix result-type authority | **`ast_to_mir::lower_infix_expression`** (`ast_to_mir.rs:5169`, hardcoded) | **`SemanticArena::result_type_for_operator`** (`semantic_arena.rs:4170`, called at `:6038`) |
| Is `result_type_for_operator` used? | **No** (only reached via `SemanticArena::visit_infix_expression`, `semantic_arena.rs:6038`, which only runs under `--arena`) | Yes |
| Is `ConstraintGen` used? | **No** | **No for codegen** — only invoked by `shadow_mode::run_shadow` (`shadow_mode.rs:51-58`), itself only called at `main.rs:1305` (inside `if use_arena`, line 1281). Shadow-only. |
| MIR result-local typing | `mir.add_local(var_type, …)` (`ast_to_mir.rs:5170`) | `mir.add_local(…)` from `mir_type_of` (`arena_to_mir.rs:1162-1174`) |
| Semantic→MIR type conversion | n/a (uses `number_type()` directly) | `mir_type_id_of` is **identity** (`arena_to_mir.rs:553-569`) |
| Backend result type | `mir_to_ir.rs:4239` `is_comparison ? "i1" : lhs_type` | same |
| Backend destination type | `mir_to_ir.rs:4460-4468` from `local_types` | same |

**Conclusion:** there is no single "authority" for the infix result type. Three components
independently (re)derive it, and they disagree:

1. `ast_to_mir::lower_infix_expression` — always `number_type()` (production).
2. `SemanticArena::result_type_for_operator` — comparison-aware, but `Unknown` for `& | ^ << >>`.
3. `mir_to_ir` — `is_comparison ? i1 : lhs_type` (`:4239`), then reconciled to the destination
   local type via the cast reconciler (`:4474-4518`).

`ConstraintGen` (`type_inference/constraint_gen.rs:456-495`, `_` catch-all at `:487-492`) is
**not** the source of truth for codegen in either path.

---

## 3. Q1-C — Root-cause classification (evidence-backed)

The defect is **not** a single shared infix type-propagation bug. It decomposes as:

- **D1 — specific defect, production path.** `ast_to_mir::lower_infix_expression`
  (`ast_to_mir.rs:5169`) hardcodes the result type to Number for *all* operators, so
  comparison results are i64. Evidence: `zext i1→i64` + `ret i1` of i64 (§1.6);
  `switch i64` condition (§1.6). This is a **per-operator result-type decision** in the wrong
  place (a hardcoded default), not a missing type-propagation channel.
- **D2 — specific defect, `--arena` path.** `SemanticArena::result_type_for_operator`
  (`semantic_arena.rs:4171-4203`) has no arm for ASCII `& | ^ << >>`, so `_ => Unknown`
  (`:4202`). `Unknown → i32` (`mir_to_ir.rs:1487`) while operands are i64. Evidence: MIR JSON
  `"ty": 11` for locals 2–11 (§1.4/§6); llc `invalid cast opcode for cast from 'i64' to 'i32'`.
- **S1 — shared downstream surface (symptom, not cause).** `mir_to_ir.rs:4474-4518` emits a
  blind `zext` for any `result_type != dest_type` (only `inttoptr`/`ptrtoint` are special-cased
  at `:4480-4499`); it never validates cast legality (no narrowing/`trunc`). Both D1 (i1→i64 then
  `ret i1`) and D2 (i64→i32) pass through this surface, which is why they can masquerade as one
  bug. The `ret` emission (`mir_to_ir.rs:6620/6680`, `ret {func_return_type} {val}`) likewise
  performs no coercion.

There is **no evidence** of a generic "infix semantic type fails to propagate through a shared
channel". On the production path there is no channel at all (the type is synthesized locally);
on the arena path the channel works (it correctly delivers Boolean for `==`).

Evidence gaps (explicitly not claimed): the exact reason the `--arena` module's `main` wrapper
references an unmangled identifier is **not** traced here (see §7).

---

## 4. Q1-D — Risk scope (`==` vs `& | ^ << >>`)

They **share only the downstream cast/return surface S1**; upstream they are independent, and
in fact they are *opposite* per path:

| Operator | Production (`ast_to_mir`) | `--arena` (`result_type_for_operator`) |
|---|---|---|
| `== != < <= > >=` | **Number (wrong)**, symptom at i1 sinks | **Boolean (right)** |
| `& \| ^ << >>` | **Number (right for i64)** | **Unknown (wrong)** → i32 |

- The `==` invalid IR is **not** evidence that the five ops share the same root cause; it is a
  separate per-operator typing error whose latent manifestation is triggered by an i1 sink
  (function return `منطقي`, `منطقي` parameter, etc.).
- The five ops do **not** reproduce on the production path (they are i64 and correct); their
  failure is confined to the experimental `--arena` path.
- Per the task, comparison rules were **not** changed. This section only classifies risk.

---

## 5. Q1-E — Smallest proposed implementation slice (proposal only)

**No implementation is authorized by this report.** The proven cause sits in
`ast_to_mir::lower_infix_expression`, which the current Q1 constraints explicitly forbid
touching ("لا تلمس legacy `ast_to_mir`"). This is a **decision point for the architect**, not a
silent proposal.

### 5.1 Slice Q1-S1 — operator-aware infix result local (addresses D1, the proven production cause)

- **Authority to modify or consume:** the result-local type at the point of allocation in
  `ast_to_mir::lower_infix_expression` (`ast_to_mir.rs:5167-5174`). Derive `var_type` from `op`
  instead of the constant `number_type()`:
  - comparisons (`Eq|Ne|Lt|Le|Gt|Ge`) → `self.semantic.boolean_type()`,
  - `Add|Sub|Mul|Div|Mod|And|Or|Xor|Shl|Shr` → `self.semantic.number_type()`.
- **Expected files:** `wtd/src/ast_to_mir.rs` (only). This mirrors existing in-file precedent
  `ast_to_mir.rs:4378` and `:4801`, so it is small and locally consistent.
- **Invariants to preserve:** O-1 (`Shr` = arithmetic `ashr`), O-2 (shift-amount `[0,63]` guard),
  O-3 (64-bit signed `Number`/`Constant::Int`; no new widths). `mir_validator.rs` and
  `constraint_gen` untouched. Do not open range-`for` / `LoopKind::For` / `كرر`.
- **Tests that distinguish a real fix from an IR shape change:**
  - EXEC: `دالة ف(أ: عدد) -> منطقي { ارجع أ == 1 }` — currently exit 1
    (`'%5' defined with type 'i64' but expected 'i1'`); must compile **and run** after.
  - EXEC: `6 >> 2 == 1`, `-8 >> 1 == -4` (O-1), `1 << 63` prints `i64::MIN` (O-3).
  - STATIC/MIR: assert the infix result-local `ty` equals `boolean_type()` for comparisons and
    `number_type()` for the rest (this fails today for `==`).
  - IR: assert no `zext i1 … to i64` at a comparison store, and no `ret i1` of an i64.
- **Risks / dependencies:** `ast_to_mir` if/while condition lowering currently consumes an i64
  condition via `switch i64`; `mir_to_ir` already emits `switch i1` correctly (observed on the
  `--arena` path), so switching comparisons to i1 must be verified against the default
  condition-lowering path. Interaction with `mir_optimize` comparison folds must be re-checked.

### 5.2 Optional companion (arena parity + cast safety), if in scope

- Add `& | ^ << >>` arms to `SemanticArena::result_type_for_operator`
  (`semantic_arena.rs:4171-4203`) returning `Number`, so `--arena` stops producing `Unknown→i32`
  (addresses D2). This is within the *permitted* arena authority and does not touch `ast_to_mir`.
- Harden `mir_to_ir.rs:4474-4518` so an illegal narrowing cast (`i64→i32`) is rejected or
  emitted as `trunc` rather than a blind `zext` (addresses S1). This is a *symptom guard*; it
  should not be the primary fix.

### 5.3 Explicitly out of scope

Migrating default codegen from `ast_to_mir` to `arena_to_mir` would be a broad migration and is
forbidden by the task constraints.

---

## 6. Verification commands and results

Environment (per shell):

```powershell
Set-Location 'A:\wtd\wtd'
. .\setup_env.ps1            # detects clang+llvm-18.1.0, sets SHAHIN_LLVM_PREFIX/PATH/LIB
$exe = 'A:\wtd\wtd\target\debug\shahin.exe'
```

Raw, encoding-safe capture:

```powershell
Start-Process -FilePath $exe -ArgumentList $src -NoNewWindow -Wait -PassThru `
  -RedirectStandardOutput out.txt -RedirectStandardError err.txt
```

Run matrix and observed results:

| Probe (temp dir) | Mode | Exit | Key observation |
|---|---|---|---|
| `ao03q1_all.wtd` (safe IDs) | default | 0 | `4b️⃣`; all locals `alloca i64`; `and/or/xor/shl i64`; `ashr i64`; `icmp eq i64` + `zext i1→i64`; `switch i64`; program output `2,6,4,24,1` |
| `ao03q1_all.wtd` | `--arena` | 1 | `Arena AST` + MIR JSON; locals 0,1 `ty:0`; **2–11 `ty:11`**; 12,13 `ty:6`; llc `invalid cast opcode for cast from 'i64' to 'i32'` (`output.exe.ll:100:14`) |
| `ao03_cmp_ret.wtd` (`-> منطقي { ارجع أ == 1 }`) | default | 1 | `define i1 @w_x641`; `icmp eq i64`; `zext i1→i64`; `ret i1 %5`; llc `'%5' defined with type 'i64' but expected 'i1'` |
| `ao03q1_cmp_if.wtd` (`إذا أ == 1`) | default | 0 | `zext i1→i64` + `switch i64`; program printed else `9` (correct) |
| `ao03q1_if_var2.wtd` (`نتيجه = أ==ص; إذا نتيجه`) | default | 0 | `zext i1→i64` + `switch i64`; program printed `9` (correct) |
| `ao03q1_cmp_if.wtd` | `--arena` | 1 | `alloca i1` for the comparison (correct i1); llc fails at `main`: `expected value token` on `@رئيسيه` (unmangled id) |

Note: an earlier probe used variable name `و` (a reserved logical-AND keyword). That probe was
**invalid** and is excluded; with safe identifiers the default path is correct for `==`
conditions. Do not attribute the earlier anomaly to the compiler.

---

## 7. Limitations / not proven

1. **`--arena` executable evidence for the five ops is blocked** by D2 (illegal
   `zext i64→i32`), so only IR-level evidence exists there. The `--arena` path additionally
   fails for a second, separate reason: its `main` wrapper references an unmangled identifier
   (`call i32 @رئيسيه()`), which llc rejects (`expected value token`) — exact root cause not
   traced here (outside Q1's type-propagation scope). Consequently the `--arena` path could not
   be run to completion on these programs.
2. **Runtime behavior was not claimed from IR alone.** Default-path executions reported above
   did run the produced executable and print program output; `--arena` executions did not
   reach runtime.
3. The comparison-in-boolean-sink defect (D1) is proven for function-return position. Whether
   `منطقي` parameters / struct fields / `منطقي` locals exhibit the same failure was not
   exhaustively tested.
4. `ConstraintGen`'s solver behavior was not executed because it is shadow-only and only runs
   under `--arena`; this report establishes only that it is **not** a codegen authority.

---

## Appendix A — file:line anchor index

- Pipeline selection: `wtd/src/main.rs:783`, `:1281`, `:1963`, `:1983`, `:2023`, `:2027`, `:2079`, `:2341`
- Arena-path stages: `wtd/src/main.rs:1291`, `:1305`, `:1315`, `:1427`, `:1435`, `:1459`
- Shadow mode: `wtd/src/main.rs:1305`; `wtd/src/shadow_mode.rs:51-58`
- Production infix typing (D1): `wtd/src/ast_to_mir.rs:4909`, `:5147-5165`, `:5169`, `:5170`, `:5174`
- `ast_to_mir` boolean precedent: `wtd/src/ast_to_mir.rs:4378-4395`, `:4801-4808`
- `ast_to_mir` entry: `wtd/src/ast_to_mir.rs:54-62`, `:6622-6656`
- Legacy→arena bridge: `wtd/src/semantic/mod.rs:2893-2988`
- Arena infix authority (D2): `wtd/src/semantic_arena.rs:4170-4203`, `:4200`, `:4202`, `:6038-6040`, `:5970`
- Arena type accessors: `wtd/src/semantic_arena.rs:933` (`number_type`), `:951` (`boolean_type`)
- `ConstraintGen` (shadow-only): `wtd/src/type_inference/constraint_gen.rs:456-495` (`_` at `:487-492`)
- Shared cast/return surface (S1): `wtd/src/mir_to_ir.rs:4239`, `:4460-4468`, `:4474-4518` (`zext` at `:4500-4508`), `:6620`, `:6680`
- Backend type map: `wtd/src/mir_to_ir.rs:1290` (Boolean→i1), `:1296` (Number|Int64→i64), `:1298` (Int32→i32), `:1487` (`Unknown→i32`)
- MIR local: `wtd/src/mir.rs:146` (`LocalDecl.ty`), `:736` (`add_local`)

## Appendix B — raw evidence excerpts

Default path (`ao03q1_all_v2`, `4b️⃣`), function `تجربة`:

```llvm
%2..%14 = alloca i64
%17 = and i64 %15, %16
%21 = or i64 %19, %20
%25 = xor i64 %23, %24
%33 = shl i64 %27, %28
%41 = ashr i64 %35, %36
%45 = icmp eq i64 %43, %44
%46 = zext i1 %45 to i64
switch i64 %53, label %block_7 [ i64 1, label %block_6 ]
```

`--arena` path (`ao03q1_all_v2`) MIR JSON:

```json
"locals": [
  "0": {"ty": 0},  "1": {"ty": 0},
  "2": {"ty": 11}, "3": {"ty": 11}, "4": {"ty": 11}, "5": {"ty": 11},
  "6": {"ty": 11}, "7": {"ty": 11}, "8": {"ty": 11}, "9": {"ty": 11},
  "10": {"ty": 11}, "11": {"ty": 11},
  "12": {"ty": 6}, "13": {"ty": 6}
]
```

(`ty 0` = Number, `ty 6` = Boolean, `ty 11` = Unknown.)

Default path (`ao03_cmp_ret`, return `منطقي`):

```llvm
define i1 @w_x641(i64 %param_0) {
  %3 = icmp eq i64 %2, 1
  %4 = zext i1 %3 to i64
  ...
  ret i1 %5
}
; llc: error: '%5' defined with type 'i64' but expected 'i1'
```

`--arena` (`ao03q1_all_v2`):

```
llc: output.exe.ll:100:14: error: invalid cast opcode for cast from 'i64' to 'i32'
  %17 = zext i64 %16 to i32
```

---

**END — `READ-ONLY AUDIT COMPLETE — IMPLEMENTATION PENDING ARCHITECT APPROVAL`**
