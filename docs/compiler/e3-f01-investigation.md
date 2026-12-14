# E3 Type-Enforcement Closure — Investigation Report (E3-F01)

Status: UNDER DIRECTOR REVIEW — NO FIXES APPLIED
Date: 2026-08-30
Gate: E3-F01 = `e3_c15_result_eq_same_type_ok` (tests/e3_type_system_hardening.rs:626)
Suite: e3_type_system_hardening 114/1 (only this test fails)

---

## 0. Executive Summary

The failure of `e3_c15_result_eq_same_type_ok` is **NOT** the `==` equality operator and
**NOT** the `نتيجه<عدد، نص>` return-type annotation. The true root cause is:

> **`نجاح` and `فشل` (the Result `Ok`/`Err` constructors) are not first-class language
> tokens.** They are parsed as plain identifiers, converted to ordinary `CallExpression`s
> to functions named `نجاح`/`فشل`, which are never registered in the semantic arena's
> function registry. Semantic analysis therefore emits
> **`متغير غير معرّف: نجاح`** (undefined variable) — firing **before** any equality check.

This **refutes** the GLOBAL_GAP_MATRIX F-01 root-cause claim ("`==` operator not permitted
for Result return type").

The asymmetry that proves the diagnosis: the **Option** constructor `بعض` (Some) works,
because it maps to a dedicated lexer token `Token::Some` → `SomeExpression` →
`Node::OptionalValue`, which the semantic arena recognizes. `Result` has no equivalent
token/conversion for `نجاح`/`فشل`.

---

## 1. Reproduction Table (oracle-backed, `shahin::check`)

All probes run with `--test-threads=1` (nondeterminism guard). Diagnostic text dumped as U+
codepoints (Arabic corrupts in console). The error `متغير غير معرّف: X` decodes as cp
`0645 062A 063A 064A 0631 ... 0645 0639 0631 0651 0641 003A 20 <X>`.

| Variant | Source shape | Result | Diagnostic |
|---|---|---|---|
| ctl_bare_num | `-> عدد { ارجع x }` + call | **OK** | — |
| ctl_num_eq | `-> عدد`, `ر = ف(1); س = ر == ر` | **OK** | — |
| O1/v1 | `-> نتيجه<عدد، نص> { نجاح(x) }` (NO `==`) | **REJECT** | `متغير غير معرّف: نجاح` |
| A1/e3 (gate) | `-> نتيجه<عدد، نص> { نجاح(x) }`, `ر == ر` | **REJECT** | `متغير غير معرّف: نجاح` |
| A2 two-vars | `نجاح(1)` bound twice, same ty | **REJECT** | `متغير غير معرّف: نجاح` |
| B1 | `نجاح(1) == نجاح(1)` | **REJECT** | twice `متغير غير معرّف: نجاح` |
| B2 | `فشل("x") == فشل("x")` | **REJECT** | twice `متغير غير معرّف: فشل` |
| B3 | `نجاح(1) == فشل("x")` | **REJECT** | `نجاح` + `فشل` |
| B4 | `نتيجه<نص، عدد>` order swap | **REJECT** | `نجاح` |
| B5 | `نجاح(1) == 1` (Result vs Number) | **REJECT** | `نجاح` |
| B6 | `نجاح(1) == نجاح("x")` | **REJECT** | `نجاح` x2 |
| C1 (control) | struct `==` same type | **OK** | — |
| D1 | Option return `خيار<عدد>`, `س = x == x` | **REJECT** | `الدالة تعلن نوع الإرجاع Optional... ولا يرجع قيمة في كل المسارات` (different: missing-return) |
| D2 | `بعض(1) == بعض(1)` | **OK** | — |
| v4 | `-> عدد` + `==` | **OK** | — |
| v5 | `-> عدد { نجاح(x) }` (body uses نجاح, Number return) | **REJECT** | `متغير غير معرّف: نجاح` |
| v7 | `-> عدد { ارجع x }` + call | **OK** | — |

**Reading the table:**
- `==` on numbers / structs works (ctl_num_eq, C1, v4). → equality operator is fine.
- `بعض` (Option Some) works (D2). → Option constructor recognized.
- `نجاح`/`فشل` fail in **every** occurrence, even with a `عدد` return type (v5) and with
  no `==` (O1/v1). → the failure is the identifier resolution of `نجاح`/`فشل`, nothing else.
- `v5` (Number return + `نجاح(x)` body) failing with the SAME `نجاح` error proves the
  return-type annotation does not contribute; only the `نجاح` token does.

---

## 2. Trace: parser → convert → semantic (end-to-end)

1. **Lexer** (`src/lexer.rs:398-419`): `بعض`→`Token::Some`, `فارغ`→`Token::Null`,
   `لا_شئ`→`Token::None`. **No `Token::Ok` / `Token::Err` exists.** `نتيجة`→
   `Token::Type("نتيجة")` (a type name, not a constructor).

2. **Parser**: `بعض(...)` → `SomeExpression` (parser.rs:3305 area). `نجاح(...)` / `فشل(...)`
   → plain `CallExpression` with `Identifier("نجاح"/"فشل")` because they are not keywords.

3. **Convert** (`src/convert.rs:570-573`): `SomeExpression` → `Node::OptionalValue`.
   There is **no branch** converting `نجاح`/`فشل` to a Result node; they stay generic
   `CallExpression`s to bare identifiers.

4. **Semantic** (`src/semantic_arena.rs`):
   - `visit_optional_value` handles `Node::OptionalValue` (Option Some) — recognized.
   - `visit_call_expression` (semantic_arena.rs:4308) visits the callee identifier
     `نجاح`; the non-generic path looks up `function_registry.get(name)` (line 4426) and
     finds **nothing**.
   - `visit_identifier` (semantic_arena.rs:3783): `نجاح` is not a variable, not a named
     type, not a builtin → hits the final `else` at line 3874 and emits
     `self.error(format!("متغير غير معرّف: {}", name_str), ...)` at **line 3860**.
   - Result node type = `Unknown` → no downstream equality check is ever reached for the
     failing operand.

---

## 3. Exact Root Cause

- **Missing first-class representation for Result `Ok`/`Err` constructors** (`نجاح`/`فشل`):
  no lexer token, no parser expression node, no convert branch, no semantic recognition.
- Consequence: any source using `نجاح(...)`/`فشل(...)` produces an **undefined-variable**
  semantic error, regardless of operator or return type.
- Contrast: Option `Some`/`None` map to dedicated tokens and `Node::OptionalValue`, so
  `بعض(1) == بعض(1)` type-checks.

---

## 4. Classification

**Implementation gap** (optionally plus a *test-expectation / contract* nuance):

- GLOBAL_GAP_MATRIX F-01 root cause claim (`==` not permitted for Result) is **REFUTED**.
- This is a genuine missing-language-feature gap in the **arena** semantic pipeline for the
  Result constructors. It is not an oracle mismatch, not a shared type-system policy
  (equality of same-typed values is allowed — see C1/v4), and not the `==` check.
- The test expectation itself (`نتيجه<عدد، نص>` same-type equality should be `ok()`) is
  **consistent** with the language contract (same-type equality is valid for structs and
  numbers). The test fails only because its fixture uses `نجاح(x)`, which trips the
  constructor gap.

---

## 5. Minimal Fix Proposal (implementation ONLY when/if director authorizes)

Two candidate scopes, smallest first:

- **A (minimal, recommended):** Teach the semantic arena to recognize the bare Result
  constructors `نجاح`/`فشل` as constructing `نتيجه<T, E>`.
  - Optionally mirror Option's design: add lexer tokens `Token::Ok`/`Token::Err`
    (lexer.rs keyword table) → parser `OkExpression`/`ErrExpression` → convert to a Result
    node (parallel to `SomeExpression`/`OptionalValue`, convert.rs:570) → semantic
    `visit_result_value` (parallel to `visit_optional_value`, semantic_arena.rs:339).
  - OR minimally: in `visit_identifier`/`visit_call_expression`, special-case the names
    `نجاح`/`فشل` as builtin Result constructors whose result type is
    `نتيجه<T, E>` (inferred from the payload), avoiding the undefined-variable error.
  - The `==` branch (semantic_arena.rs:4510-4515) already permits same-type comparison,
    so once `نجاح(1)` yields a concrete Result kind, `ر == ر` will pass without touching
    equality logic.
- **B:** Full Result feature parity (constructors, `نتيجه` unification, Option-like
  `OptionalValue` treatment). Larger; may belong to dtype feature gate.

**Constraint:** the director must first classify the root cause; NO fix has been applied.

---

## 6. Adversarial Probes & Recommended Follow-ups

Distinguishing probes that would separate an equality bug from a constructor bug:
- `متغير ر: نتيجه<عدد، نص> = ...` then `ر == ر` where the value came from an already-bound
  Result (no `نجاح` in the expression being compared) — if that passes, `==` is proven
  fine and the fix is purely constructor recognition.
- Qualified constructor form `نتيجه::نجاح(1) == نتيجه::نجاح(1)` (Path D, semantic_arena.rs:4695)
  — determines whether the qualified enum-variant path already yields a concrete Result
  kind (informative for the fix design).
- `خيار` (Option) return + proper body returns, to confirm the D1 failure is a separate
  return-path gap (distinct diagnostic: "declares Optional return but body does not return
  in all paths").

---

## 7. E3-F02 / E3-F03 (scoped note, not drilled)

Per docs/compiler/e4-layer1-closure.md:82-88, E3-F02 = "Type annotation enforcement gap"
and E3-F03 = "Pattern match type narrowing gap" are OPEN → Layer 2 design-gap
classifications, NOT concrete failing probes in the current 114/1 suite. They are notes for
later layer-2 work and are not blocking E3-F01 closure. Recommend re-classifying them with
concrete failing fixtures before any fix, consistent with the director's FAIL→REPRODUCE→
ROOT CAUSE→ORACLE→MINIMAL FIX→ADVERSARIAL→REGRESSION→CLOSURE standard.

---

## 8. Audit Trail

- Reproduction via `shahin::check` (src/lib.rs) on throwaway integration test; all scratch
  files and output logs removed (none committed).
- UNKNOWN-CONCAT-01 doc untouched; status remains OBSERVED / oracle ESTABLISHED /
  recommendation F1 / implementation NONE. No concurrent fix started.
- Invariants preserved: E4 = 45/45, FINDING-04 = FIXED + MIR-PROVEN, E1-INST-3 = CLOSED.
- No source files modified by this investigation.
