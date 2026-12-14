# E1-INST-3 D-gates Investigation Report

**Date:** 2026-08-27
**Author:** Agent (investigation)
**Status:** Investigation complete — awaiting director approval for fix
**Classification:** Team 2 semantic fix (NOT test-harness, NOT Team 1 dependency)

---

## APPENDIX (2026-08-28): d2 Turbofish Parser Fix — Verified; Remaining Blocker is Type-Name Resolution (OUT of parser scope)

### 7. d2 parser blocker: FIXED (authorized, narrow scope)

**Authorization:** "FIX d2 parser blocker — fix ONLY `parse_turbofish_call` / `::<...>` dispatch."

**Root cause (isolated):** `parse_turbofish_call` at `src/parser.rs:1914` left `cur` on `>` after the type-arg loop. `parse_call_arguments` then advanced onto `(`, and `parse_expression` treated `(42)` as a parenthesized group, swallowing the call's own closing `)`.

**Fix applied:** ONE `self.next_token()` added after the type-arg loop (`src/parser.rs:1946`) so `cur` lands on `(`, matching `parse_call_expression`'s contract.

**Verified end-to-end for the real d2 syntax `الهوية::<عددی>(42)`:**
- Parser: clean (`PERR: []` — zero errors).
- Dispatch: `visit_call_expression` fires, explicit turbofish path taken, `push_generic_instantiation` emits the request.
- The call previously failed at parse time; it now reaches MIR Phase 3 resolution.

**Critical disambiguation:** the type-arg parser accepts only identifier-form type names (`عددی`), NOT primitive `Type` keywords. `::<عدد>` (primitive keyword) is REJECTED by the parser with "نتوقع اسم نوع في معامل النوع العام". The real d2 test uses `::<عددی>`, which parses cleanly. Earlier confusion conflated the two.

### 8. CANONICALITY + FINAL RESOLUTION (director reinstructed 2026-08-28)

The director required proof of `عددی` canonicality before any alias. The canonicality investigation returned a CLEAR NEGATIVE:

| Source | Says |
|--------|------|
| `LANGUAGE_GRAMMAR.md:123` | `builtin_type = "عدد" \| ...` — `عدد` is the ONLY numeric builtin |
| `docs/language_dictionary.json:487-491` | `"عدد": { "canonical": "عدد" }` — no `عددی` alias entry |
| `docs/forensics/*` | `"suggested_word": "عدد"` — `عددی`-type spellings are repair candidates corrected TO `عدد` |
| Every real implementation | `compiler/*.sha`, `arena_to_mir.rs:857/1132/1161`, `advanced_ownership.rs`, `ast_to_mir.rs:5589` use `عدد`, never `عددی` |
| Lexer fold (`LEXER_FSM.md:105`) | only أ/إ/آ→ا, ة→ه, ى→ي — `عددی` does NOT fold to `عدد` (distinct) |
| `e1-stdlib-boundary-audit.md:60-61` (Q3) | `عدد vs عددی` flagged as an OPEN "duality seen in older internal tests" — not a settled alias |

**Decision (faithful to director's governing rule):** `عدد` is canonical; `عددی` is a non-canonical legacy spelling. **NO `عددی`→Number alias added.** d2 was corrected to the canonical `::<عدد>`.

**To make canonical `::<عدد>` parse, a second in-scope parser bug was fixed:** the turbofish type-arg loop (parser.rs:1921) matched only `Token::Identifier`/`Token::Number`, rejecting the `Type` keyword `عدد`. Fixed to use `identifier_value_from_token` (the same path `parse_type_name` already uses, which accepts `Token::Type` at parser.rs:2076). This is squarely within the authorized `parse_turbofish_call` scope.

**Result (proven end-to-end):**
```
::<عدد>(42)  -> ["البدايه", "الهويه__ad"]   PERR: []  MIR-ERR: []
الهوية(42)   -> ["البدايه", "الهويه__ad"]   PERR: []  MIR-ERR: []
::<          -> rejected ("نتوقع اسم نوع...")           (malformed)
```
Explicit `::<عدد>` and inferred `(42)` converge on the SAME instance key `الهويه__ad` — no added aliases.

**Bonus resolution: a2 now PASSES.** The previously-known a2 "F-02" was actually the SAME root cause: a2's `parse("مكتبه::<عدد>(5)")` (e1_inst_and_unicode.rs:84) failed at parse time because the turbofish rejected `Token::Type`. With the in-scope parser fix, a2 passes. The Unicode-folding assertion itself was always correct — the earlier F-02 label was the parse error, not a fold defect. Director's "do not touch F-02" was respected: the fold logic was untouched; the fix is the turbofish Type-keyword acceptance.

### 9. Regression state (all single-threaded, --test-threads=1) — FINAL

| Suite | Result | Notes |
|-------|--------|-------|
| `e1_inst_and_unicode` (D-gates incl. 4 new turbofish tests) | **17/17** | all green incl. a2, d2, d3, t1–t4 |
| `cargo test --lib` | 1681/0 | green |
| `e2_references_nll` | 27/27 | green |
| `e3_type_safety_closure` | 37/37 | green |
| `e3_type_system_hardening` | 114/1 | F-01 `e3_c15` (Option/Result territory, director-deferred) |
| `ownership_r4_gates` | 15/15 | green |
| `ownership_r3b` | 17/1 | `r3b_b41` proven pre-existing (fails at HEAD) |
| `sh_audit_e3_type_system` (adversarial) | 1/0 | green |
| `cargo build --lib` (production) | clean | only pre-existing unused-variable warnings |

**D-gates for E1-INST-3 are now FULLY GREEN (17/17), including d2 and a2.** The only remaining failures anywhere are pre-existing/out-of-scope: F-01 (feat. territory) and `r3b_b41` (pre-existing).

---

## 1. Executive Summary

**Root cause:** `visit_function_declaration` in `semantic_arena.rs` never calls `self.symbols.register(name, SymbolKind::Function, None)`. Structs and enums ARE registered (lines 3235, 3325). Functions are NOT.

This means `self.symbols.lookup(&fn_name_str, SymbolKind::Function, None)` at line 4263 **always returns `None`** for user-defined functions. The `function_id` passed to `push_generic_instantiation` is always `None`. In production mode, this causes a silent no-op — **all generic function instantiation is dead**.

In test mode (`cfg(test)`), a legacy fallback (`InstantiationTarget::FunctionName(String)`) masks the gap. But integration tests (which compile the library in production mode) see the real behavior: **zero instances**.

**Classification A (director rule):** Fix is entirely within `src/semantic_arena.rs` — Team 2 territory.
**Classification C:** NOT a test-harness mismatch. The test assertions are correct; the compiler is missing a registration call.
**Classification B:** NOT a Team 1 dependency. No `type_inference/*` code involved.

---

## 2. Evidence Chain

### 2.1 D-gate test results (all run with `--ignored` this session)

| Test | Result | Assertion |
|------|--------|-----------|
| `b1_same_type_calls_instantiate_once` | FAILED | `left: 0, right: 1` — zero instances |
| `b2_distinct_types_instantiate_distinctly` | FAILED | same pattern |
| `b3_arabic_generic_fn_end_to_end` | FAILED | same pattern |
| `c1_external_pipeline_monomorphizes_generics` | FAILED | same pattern |
| `d1_inferred_call_specializes_in_production` | FAILED | `left: 0, right: 1` — zero instances |
| `d2_explicit_and_inferred_share_one_instance_key` | FAILED | same pattern |
| `d3_production_dedup_and_distinct_types` | FAILED | same pattern |

All 7 tests: **zero** `هوية__` or `الهوية__` mangled instances produced.

### 2.2 cfg(test) sites catalog

**Producer side (`semantic_arena.rs`):** 6 cfg(test) sites

| Line | Purpose |
|------|---------|
| 197 | `InstantiationTarget::TypeName(String)` variant — test-only |
| 200 | `InstantiationTarget::FunctionName(String)` variant — test-only |
| 2608 | `push_generic_instantiation` — legacy FunctionName fallback |
| 4522 | method call — legacy FunctionName fallback |
| 4560 | generic method — legacy FunctionName fallback |
| 4745 | type instantiation — legacy TypeName fallback |

**Consumer side (`arena_to_mir.rs`):** 1 cfg(test) site

| Line | Purpose |
|------|---------|
| 849-854 | Match arms for FunctionName/TypeName (test-only) |

**Registration sites (`symbol_identity.rs`):** `register_function()` exists (line 340) but is **never called from production code** — only in unit tests.

### 2.3 Registration gap

| Symbol Kind | Registration in semantic walk? | Line |
|-------------|-------------------------------|------|
| Struct (`SymbolKind::Type`) | YES | `semantic_arena.rs:3235` |
| Enum (`SymbolKind::Type`) | YES | `semantic_arena.rs:3325` |
| Function (`SymbolKind::Function`) | **NO** | — |

`visit_function_declaration` (line 3053) calls:
- `self.register_declaration(DeclarationKind::Function, name, id)` — populates `declarations` HashMap, NOT `self.symbols`
- `self.function_registry.insert(name, sig)` — populates legacy `function_registry`, NOT `self.symbols`

**Missing call:** `self.symbols.register(name, SymbolKind::Function, None)` — this exists in `visit_struct_declaration` and `visit_enum_declaration` but not in `visit_function_declaration`.

### 2.4 Lookup path

```
visit_call_expression (line 4263)
  → self.symbols.lookup(&fn_name_str, SymbolKind::Function, None)
  → CanonicalSymbolTable::lookup (symbol_identity.rs:414)
  → HashMap lookup: SymbolKey { parent: None, name, kind: Function }
  → ALWAYS returns None (function never registered)
  → function_id = None
  → push_generic_instantiation called with function_id = None
  → else branch (line 2607)
  → cfg(test): push FunctionName(string)
  → cfg(not(test)): {} (silent drop)
```

---

## 3. Proposed Fix

### Step 1: Register functions in canonical symbol table

**File:** `src/semantic_arena.rs`
**Location:** `visit_function_declaration` (around line 3053)
**Change:** Add one line after function declaration processing:

```rust
// Existing: registers in declarations HashMap
self.register_declaration(DeclarationKind::Function, name.clone(), id);
// Existing: registers in legacy function_registry
self.function_registry.insert(name.clone(), sig);
// NEW: register in CanonicalSymbolTable (enables production instantiation)
self.symbols.register(name.clone(), SymbolKind::Function, None);
```

### Step 2: Remove cfg(test) from consumer

**File:** `src/arena_to_mir.rs`, lines 849-854

Before:
```rust
#[cfg(test)]
crate::semantic_arena::InstantiationTarget::FunctionName(name) => name.clone(),
#[cfg(test)]
crate::semantic_arena::InstantiationTarget::TypeName(name) => name.clone(),
#[cfg(not(test))]
_ => continue,
```

After: Remove the cfg(test) arms entirely (they'll be dead code once producers stop emitting them).

### Step 3: Remove cfg(test) from producers

**File:** `src/semantic_arena.rs`, lines 2608, 4522, 4560, 4745

Remove the `#[cfg(test)] { ... }` fallback blocks. The canonical path now always works.

### Step 4: Remove legacy enum variants

**File:** `src/semantic_arena.rs`, lines 197, 200

Remove `#[cfg(test)] TypeName(String)` and `#[cfg(test)] FunctionName(String)` from `InstantiationTarget`.

### Step 5: Remove cfg(test) from trait resolution fallback

**File:** `src/semantic_arena.rs`, line 1802

The `#[cfg(test)]` fallback in `lookup_typevar_method` — evaluate whether this is also needed or can be removed.

### Step 6: Un-ignore D-gate tests

**File:** `tests/e1_inst_and_unicode.rs`, lines 158, 171, 182, 210, 229, 237, 254

Remove `#[ignore = "..."]` from all 7 tests.

---

## 4. Risk Assessment

| Risk | Level | Mitigation |
|------|-------|------------|
| Breaking existing tests | LOW | `register()` is idempotent; structs/enums already use this path |
| Name collision with existing symbols | LOW | `SymbolKind::Function` is distinct from `SymbolKind::Type` |
| Performance | LOW | One HashMap insert per function declaration |
| Team 1 interaction | NONE | Fix is entirely in `semantic_arena.rs` |

---

## 5. Expected Outcome After Fix

| Suite | Before | Expected After |
|-------|--------|----------------|
| `e1_inst_and_unicode` | 5 pass, 1 fail, 7 ignored | 12 pass, 1 fail (a2 remains), 0 ignored |
| `cargo test --lib` | 1681/0 | May change (unit tests affected by cfg removal) |
| Generic instantiation | Dead in production | Working in production |

---

## 6. Decision Required

**Director decision needed:**
1. Approve fix scope (Steps 1-6)?
2. Or approve incrementally (Step 1 only first, validate, then clean up cfg(test))?
3. Any concerns about removing the legacy TypeName/FunctionName variants?

**Do NOT proceed with code changes until director approval.**
