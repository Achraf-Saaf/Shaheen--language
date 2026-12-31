# AO-P2-S2-TEXT-DEFECT-01 — literal string concatenation crashes (recorded before fix)

**Date:** 2026-12-22
**Slice:** P2 / S2 — نصوص.
**Status:** MEASURED DEFECT, recorded before touching production code, as required by
`AO-P2-S2-TEXT-PREREG-01.md` §0.
**CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** remains in force.

## 1. Observation (independent probe, both routes)

Program (`p.sha`):

```
دالة رئيسية() -> عدد {
    اطبع_نص("a" + "b")
    رجع 0
}
```

Running the existing `target/debug/shahin.exe` on this program, on both routes:

| Route | Compile | Runtime exit | stdout |
|---|---|---|---|
| Legacy (default) | executable emitted, driver reports failure of run step | `0xC0000005` (access violation) | empty |
| Arena (`--arena`) | executable emitted, driver reports failure of run step | `0xC0000005` (access violation) | empty |

Earlier probes hit the same crash for literal-involved concatenation such as
`"[" + نص_قص(س) + "]"`, `"a" + نص_أصغر("A")`. Variable-to-variable
concatenation (`س + ص` where both are text locals) worked in probes.

## 2. Root cause (measured in generated LLVM IR)

For the program above, `src/mir_to_ir.rs` emits (same shape on both routes):

```llvm
%1 = getelementptr inbounds [2 x i8], [2 x i8]* @.str.0, i32 0, i32 0
%2 = getelementptr inbounds [2 x i8], [2 x i8]* @.str.1, i32 0, i32 0
%3 = load i8*, i8** %1
%4 = load i8*, i8** %2
%5 = call i8* @shahin_string_concat(i8* %3, i8* %4)
```

`operand_to_string` already materializes a `Constant::String` operand as an
`i8*` value (`%1 = getelementptr ...`), but the string-concat branch in
`Rvalue::BinaryOp` then decides whether to emit a `load` using the lexical
heuristic:

```rust
let lhs_is_local = lhs_val.starts_with('%')
    && !lhs_val.contains(".")
    && lhs_val[1..].chars().all(|c| c.is_ascii_digit());
```

That heuristic conflates a bare-local alloca (`%N`, an `i8**` slot whose
contents must be loaded) with an already-materialized SSA temporary (`%N` from
a constant GEP or a projected-field load, already `i8*`). It therefore emits
`load i8*, i8** %1` where `%1` is the address of the string bytes in
`.rodata`, dereferencing the bytes `"a\0"` as a pointer and crashing with
access violation. The same mis-load applies to projected-field string
operands materialized inside `operand_to_string`.

## 3. Planned fix (frozen before code change)

In `src/mir_to_ir.rs` string-concat branch, replace the lexical heuristic with
the operand-shape predicate: only `Operand::Copy` / `Operand::Move` of a bare
local place (`place.projection().is_empty()`) yield an alloca address that
needs a load. Constant and projected operands are already `i8*` values.

## 4. Addendum (measured 2026-12-22, after the mir_to_ir fix, before touching ast_to_mir)

After the `mir_to_ir` operand-load fix, Arena (`--arena`) produced the correct
output for control 14, but Legacy still failed. Inspecting the Legacy IR for
the same program showed a second, independent defect:

```llvm
%16 = call i8* @shahin_string_concat(i8* %14, i8* %15)
store i8* %16, i64* %1          ; inner concat result local typed i64
...
%18 = load i64, i64* %1
%19 = load i8*, i8** %17        ; string GEP treated as i8** again
%20 = ptrtoint i8* %19 to i64
%21 = add i64 %18, %20
```

In `src/ast_to_mir.rs` (`lower_infix_expression`), the result local type
(`var_type`) for every arithmetic operator — including `BinaryOp::Add` — is
hardcoded to `self.semantic.number_type()`, so a text-concatenation result is
stored as `i64`. A nested concatenation then reads its left operand as
`i64`, misses the `i8*`/`i8*` concat path in `mir_to_ir.rs`, and falls into
numeric `add` with the broken eager string load. Single-level concatenation
also stored an `i8*` into an `i64*` slot and passed an `i64` value to
`print_str`.

Second part of the fix (frozen before editing `src/ast_to_mir.rs`): when
`op == BinaryOp::Add` and both operands have ShahinType `Str`, set `var_type`
to `self.semantic.string_type()` instead of `number_type()`. Control 14 and
mutation 8 cover the eager-load defect on both routes; mutation 9
(`p2s2-legacy-concat-result-typed-number`) in `src/ast_to_mir.rs` reverts the
Legacy result type to Number and must be killed by control 14 on the Legacy
route.

## 5. Added control and mutation (frozen before code change)

- New control 14 in `tests/p2_s2_text_controls.rs`:
  `p2_s2_literal_concat_both_routes` — literal+literal, local+literal,
  literal+local, nested literal concat with Arabic UTF-8 text, asserted on
  both Legacy and Arena, plus MIR/IR exit success.
- New mutation 8 in the S2 manifest:
  `p2s2-literal-concat-eager-load` (in `src/mir_to_ir.rs`) — reintroduces the
  eager `load` for `Constant::String` left operands; killer control 14. Must
  be killed and restored byte-identically.
- Re-measurement: targeted S2 controls debug + release, full mutation manifest
  (all 8), full debug and release test chains, then documentation and a new
  freeze snapshot.
