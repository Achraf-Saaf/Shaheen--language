# M1-RECOVERY-2 — Void/ABI Root-Cause Analysis (source of truth for omitted return type)

**Status:** ANALYSIS COMPLETE — implementation NOT started.
**Date:** 2026-09-28
**Author:** Compiler Engineer (opencode)
**Supersedes the root-cause claim in:** `M1_BLOCKER_CAPSTONE_FRONTEND_RECORD_R0.md` §"Void functions/lowering"
**No commits were made.**

---

## 0. Why this record exists

Leadership's order for M1 recovery was: *establish the source of truth for the omitted
return type inside `type_inference` **before** implementing DoD-2, and do not apply an
arbitrary compatibility fix.*

This record is that investigation. Its headline finding is that **DoD-2 is not one bug
and not located in `type_inference`.** There are three distinct defects on three
different layers, and the previously recorded root cause identified only the last one.

---

## 1. Language model: implicit return, not explicit void

`type_inference` does implement a void type. `PrimitiveType::Void` exists
(`src/type_inference/error.rs:73`), maps to `ShahinType::Void`
(`pipeline_bridge.rs:39`), and is produced for empty blocks.

The implemented model is **implicit return**, in two places:

- `constraint_gen.rs:372-382` — `visit_block_statement` types a block as the type of
  its **last statement**, seeded to `Void` so an *empty* block is `Void`.
- `constraint_gen.rs:749-756` — `visit_function_declaration`:

  ```rust
  let ret_ty = if let Some(rt) = return_type {
      let t = self.type_annotation_to_term(rt, arena);
      let fr = self.fresh();
      self.emit_eq(fr, body_ty, ConstraintOrigin::Return);
      t
  } else {
      body_ty              // <-- omitted `->` means "returns the body's last expr"
  };
  ```

So **an omitted `->` does not mean void; it means "yield the body's last expression."**
That is a coherent design. It is also *not* the design the lead-authored blocker record
assumed.

Note the declared-`Some(rt)` branch emits a `Return` constraint tying the body to the
declared type; the `None` branch emits no constraint at all. The omitted case is
therefore completely unchecked.

### 1.1 What this means for DoD-2

Both readings agree on the authoritative probe: a body ending in a void call must yield
`void`. So the design fork (implicit-return vs. explicit-void) **does not block DoD-2**
and does not need to be settled first. It only affects programs such as
`دالة f() { 5 }`, which is out of M1 scope. Recorded, not decided.

---

## 2. The three defects

### Defect C — the literal `i64` forgery (previously recorded, correctly located)

`src/mir_to_ir.rs:1997-2043`, `get_function_return_type`:

```rust
for block in &mir.blocks {
    if let Terminator::Unreachable = block.terminator { continue; }
    if let Terminator::Return { value } = &block.terminator {
        if let Some(val) = value {
            return self.operand_to_type(val);   // only value-carrying returns count
        }
    }
}
// Default to i64 for functions (not void) to match common calling convention
// This ensures function definitions and calls match
"i64".to_string()
```

The function's LLVM return type is **inferred from its return terminators**, not read
from its signature. A void function's MIR carries `Return { value: None }`; the
`if let Some(val)` at line 2025 **skips exactly that signal**, and control falls to the
literal `"i64"` at line 2041.

**The information needed for a correct answer is already present in MIR and is being
discarded one line above the guess.** The trailing comment states the intent was
"functions (not void)", but the function has no way to detect void, so it guesses `i64`.

This is the direct cause of the observed `define i64 @w_foo()` / `ret i64 0`.

#### Isolation proof for Defect C

Probe `empty_body.sha` — a function with an **empty** body, which removes every
competing explanation (no callee to resolve, no trailing expression, and
`visit_block_statement:374` seeds an empty block to `Void`, so the inferred return type
is unambiguously `Void`):

```
دالة foo() {
}

دالة main() -> عدد {
    foo()
    ارجع 0
}
```

Emitted IR:

```llvm
define i64 @w_foo() {
ret i64 0
}
define i64 @shahin_main() {
%tmp_1 = call i64 @w_foo()
ret i64 0
```

The inference layer yields `Void`; the backend emits `i64`. Defect C is therefore
proven in isolation, with no dependency on Defects A or B.

The same output also shows the backend *can* emit `void` correctly — the stdlib function
in that run is emitted as `define void @w_...print_number(i64 %value) { … ret void }`
and called as `call void @print_i64(i64 %value)`. It is specifically the
infer-return-type-from-terminators path that fails.

### Defect B — callee return types never reach call sites (`type_inference`)

`src/type_inference/constraint_gen.rs:497-507`, `visit_call_expression`:

```rust
let result_var = self.fresh();
self.set_type(id, TypeTerm::Var(result_var));
```

Every call result is a **fresh unconstrained inference variable**. It is never tied to
the callee's declared return type. `visit_method_call` (`:691`), `visit_index_expression`
(`:509`) and `visit_dereference_expression` (`:705`) do the same.

Decisive check — `function_sigs` is **write-only** inside the generator. Its only
non-test occurrences are:

| line | occurrence |
|------|-----------|
| 24 | field declaration |
| 39 | field declaration |
| 60 | construction |
| 116 | cloned out into `GenResult` |
| 761 | **the one and only `insert`** |

It is never read. Signatures are produced and published, but no call site consults
them. Consequence: a call to a void function yields an unconstrained var, which the
solver's defaulting rule resolves to `i64` — the same forgery, one layer earlier.

Consequence for the probe: the AST checker prints `foo : دالة() -> T0`, where `T0` is
that unconstrained var, defaulting to `i64` downstream.

Existing test `gate_d_empty_block_returns_void` (`constraint_gen.rs:1657`) only covers
the **empty**-block case, which works. The "block ending in a void call" case — the
actual defect — is untested.

### Defect A — stdlib builtin return types unresolvable (`ast_to_mir`)

Running the authoritative probe emits exactly one such warning:

```
WARNING: Could not find return type for function 'w_x627x637x628x639_x639x62fx62f',
         falling back to Number
```

Decoding the mangled name gives codepoints `U+0627 U+0637 U+0628 U+0639 _ U+0639 U+062F
U+062F` = **`اطبع_عدد`** (`print_number`) — a stdlib builtin.

`src/ast_to_mir.rs:5753-5763` is the source:

```rust
} else {
    // Fallback - this shouldn't happen for valid code
    eprintln!("WARNING: Could not find return type for function '{}', falling back to Number", func_name);
    ShahinType::Number
}
```

So user code **cannot resolve the return type of the `اطبع_عدد` builtin**. Note that
`اطبع` (the void one) *does* resolve — only `اطبع_عدد` fails. This is an independent
lookup defect, and it is why the probe's first call is typed `Number`.

#### Isolation proof for Defect A

The `empty_body.sha` run emits the *same* builtin as:

```llvm
define void @w_x627x637x628x639_x639x62fx62f(i64 %value) {   ; اطبع_عدد
    call void @print_i64(i64 %value)
    ret void
}
```

The **definition** is `void`, while `ast_to_mir.rs` types the **call site** as `Number`
(per the warning above). Definition and call disagree — a direct, observed ABI
contradiction, independent of DoD-2's `foo` signature.

---

## 3. Why fixing only Defect C would be wrong

Defect C alone produces the forbidden `define i64` / `ret i64 0`. But if C is fixed
alone, the probe's call sites are still typed `Number` (Defect A) and the inference
layer still produces `T0` (Defect B). The result would be a `void` definition paired
with `Number`-typed call sites — **a new mismatch, not a fix.**

This is the concrete justification for the mandated ordering. DoD-2 is a three-part
change, and the three parts must land together:

| Part | File | Change |
|------|------|--------|
| C | `src/mir_to_ir.rs:2023-2041` | `Return { value: None }` must yield `void`, not fall through to `"i64"`. Remove the guess. |
| B | `src/type_inference/constraint_gen.rs:497-507` | Constrain call result vars to `function_sigs[callee].ret`. |
| A | `src/ast_to_ir` → `src/ast_to_mir.rs:5753-5763` | Make `اطبع_عدد` resolvable; the `Number` fallback must not be reachable for valid code. |

---

## 4. Known constraint on Part B (ordering)

`ConstraintGen::generate` (`constraint_gen.rs:~108`) is a **single walk**:

```rust
self.visit_node(arena, root);
```

`function_sigs` is therefore filled in **statement order**. A call that appears before
the callee's declaration — including any stdlib builtin registered elsewhere — sees no
signature at the moment it is typed. Part B cannot be a local change to
`visit_call_expression`; it requires either

1. a **declaration pre-pass** that collects all signatures before bodies are typed, or
2. **deferred constraints** resolved after the walk completes.

Option 1 is the smaller change and matches how the rest of the pipeline is structured,
but it is an architectural decision and is not made here.

---

## 5. Corrections to existing records

`docs/compiler/decisions/M1_BLOCKER_CAPSTONE_FRONTEND_RECORD_R0.md` states:

> Void functions/lowering: `mir_to_ir.rs` `get_function_return_type` defaults to `"i64"`
> (`:914-938`) → void fn emitted `define i64 ... ret i64 0` while call sites emit
> `call void @fn()`.

- The **defect and function name are correct** (now at `mir_to_ir.rs:1997-2043`).
- The **line numbers are stale** — `:914-938` is now unrelated entry-point-scanning
  code.
- The record presents it as *the* void/ABI root cause. It is one of three (§2). Parts A
  and B were not recorded.

This record should be corrected, and the blocker record's line references re-anchored,
as part of M1 closure review.

---

---

## 7. M1-ABI-AUTHORITY — A.1 reconnaissance (complete)

Leadership authorised **M1-ABI-AUTHORITY** with the rule: *establish one canonical
return-type fact upstream of codegen; delete terminator→return-type inference in
`mir_to_ir`; no `i64` fallback; do not create a second authority if one already exists.*

### A.1 result — an authority carrier already exists, with a hole

`src/arena_to_mir.rs` already maintains a function-return-type store:

| field | line |
|-------|------|
| `method_return_types: HashMap<String, TypeId>` | 295 |
| `fn_return_types: HashMap<String, TypeId>` | 302 |
| `fn_return_types_by_id: HashMap<FunctionId, TypeId>` | 305 |
| `current_fn_return_type: Option<TypeId>` | 315 |

**Reuse is therefore mandated by the A.1 rule — do not invent a parallel store.**

The hole is at `arena_to_mir.rs:1392-1412`. Both the map insert and `current_fn_return_type`
are guarded by `if let Some(ret_ann) = return_type` (and by `semantic.type_of(...)`
succeeding). A function with an **omitted** return type records **nothing at all** —
so for precisely the functions DoD-2 is about, the authority is absent and codegen is
left to guess. This is the correct place to fix: record the fact whether or not the
annotation is present.

### A.2/A.3 blast radius — small

`MirFunction` (`src/mir.rs`) has **no** return-type field, and `MirFunction::new()` is a
single default constructor. Production builders all use `MirFunction::new()` then mutate:

- `ast_to_mir.rs:770, 896, 1021, 1566, 1610` (`lower_function`, `lower_struct_method`, main)
- `arena_to_mir.rs:3434` `lower_function`

The remaining `MirFunction { … }` struct literals (`mir_canonicalize.rs:578`,
`mir_cfg.rs:356`, `mir_optimize.rs:3385`, `dataflow.rs:1123`, `polonius.rs:1657`,
`verifier.rs:881`, `integration_tests.rs`) are `#[cfg(test)]` helpers. So the change is
one struct field, one `new()` default, and population at ~2 production builders.

### A.5 needs no type-system work — the mapping already exists

Verified in `src/mir_to_ir.rs`:

- `shahin_type_to_ir`: `ShahinType::Void => "void".to_string()` — already correct.
- `mir_type_to_ir(ty)` first calls `resolve_shahin_type(ty)` and only then falls back to
  raw `TypeId` numbering.

So once a canonical return type resolving to `ShahinType::Void` is available, the existing
path emits `void` with **no new type-system code**. The only broken link is
`get_function_return_type`, which returns the literal `"i64"` before any type resolution
is attempted.

One latent trap to handle during A.3: `mir_type_to_ir`'s **fallback** maps `TypeId(0)` to
`"i32"` while commenting it `// void`. Any function reaching codegen without a resolvable
canonical type will therefore emit `i32`, not `void`. A.3 should make an unresolvable
return type a hard error rather than letting it fall through to that mapping.

### Plan of record

| step | change |
|------|--------|
| A.2 | Extend the **existing** `fn_return_types` carrier so the fact is recorded for unannotated functions too, and expose it on `MirFunction` as `return_type: Option<TypeId>`. One producer. |
| A.3 | Rewrite `get_function_return_type` to read `mir.return_type`. Delete the terminator scan. Delete the `"i64"` fallback. An absent/unresolvable type becomes an explicit error. |
| A.4 | Verify `Return { value: Some(v) }` is compatible with `return_type`, and that `Return { value: None }` is valid **only** when `return_type` resolves to `Void`. Route call lowering through the same canonical signature. |
| A.5 | `Void → "void"`, `ret void`; other types via the existing `mir_type_to_ir`. No fake value. |

Boundaries respected: no type-system redesign, no generics redesign, no I11, no
SemanticArena identity migration, no ABI redesign, no runtime redesign.

---

## 8. Not decided here
- Whether omitted `->` is implicit-return or explicit-void. Both satisfy DoD-2's
  acceptance criteria; the fork only affects programs like `دالة f() { 5 }`. Out of M1
  scope (§1.1).
- Which of the two Part-B mechanisms (§4) to adopt. **Resolved by A.1**: reuse the
  existing `fn_return_types` carrier rather than a deferred-constraint scheme (§7).
- The 58 `ownership_gate` failures and the 1 `arena_to_mir` generic-instantiation
  failure. Unrelated to this analysis; tracked in
  `REPORT_M1_CAPSTONE_CLOSURE.md` §0-B.
