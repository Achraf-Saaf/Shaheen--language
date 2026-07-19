# Unsupported Features Registry — Shahin Compiler

> Phase F1.4: Unsupported Features Inventory
> Last updated: 2026-07-18

## Classification

| Priority | Meaning |
|----------|---------|
| Critical | Blocks self-hosting or core language expressiveness |
| High | Commonly expected language feature |
| Medium | Niche but useful |
| Low | Nice-to-have |

| Layer | Where implementation is missing |
|-------|-------------------------------|
| Lexer | Token not emitted |
| Parser | Token parsed but no AST node |
| Semantic | AST exists but no type-checking |
| MIR | Lowering not implemented |
| LLVM | Codegen not implemented |

---

## UF-001: Slices (`[]`)

- **Layer:** Parser
- **Priority:** High
- **ETA:** Generics Phase
- **Status:** Lexer token exists (`Slice`), parser has no handler
- **Tests failing:** 11 slice-related tests in `ast_100/`
- **Notes:** `[]` token (`Slice`) in lexer. Parser encounters `Slice` and produces error "لا يوجد معرب بادئ للرمز Slice في السطر"

---

## UF-002: Question Mark Operator (`?`)

- **Layer:** Parser
- **Priority:** High
- **ETA:** Generics Phase
- **Status:** Lexer token exists (`Question`), parser has no handler
- **Tests failing:** Majority of 57 failing tests in `ast_100/`
- **Notes:** `?` token (`Question`) in lexer. Parser produces "لا يوجد معرب بادئ للرمز Question في السطر" across many test files

---

## UF-003: Comma in List Contexts

- **Layer:** Parser
- **Priority:** Medium
- **ETA:** Generics Phase
- **Status:** `Comma` token causing "لا يوجد معرب بادئ للرمز Comma في السطر"
- **Notes:** Parser doesn't accept comma-separated lists in certain positions (enum variants, function args in certain contexts)

---

## UF-004: If-Let Pattern Matching

- **Layer:** Parser
- **Priority:** Medium
- **ETA:** Generics Phase
- **Status:** Not implemented
- **Notes:** Parser doesn't recognize `if let` syntax

---

## UF-005: While-Let Pattern Matching

- **Layer:** Parser
- **Priority:** Medium
- **ETA:** Generics Phase
- **Status:** Not implemented
- **Notes:** Parser doesn't recognize `while let` syntax

---

## UF-006: Macro Invocation (`!`)

- **Layer:** Lexer
- **Priority:** High
- **ETA:** Macros Phase
- **Status:** `Bang` token exists, but parser has no macro invocation handler
- **Notes:** `println!()`, `assert!()` etc. would require macro system

---

## UF-007: Concurrency Primitives (async/await, spawn)

- **Layer:** Lexer
- **Priority:** Low
- **ETA:** Post-1.0
- **Status:** Tokens defined but no parser support
- **Notes:** `Async`, `Await`, `Spawn` tokens exist in lexer

---

## UF-008: Generics (Type Parameters)

- **Layer:** Semantic
- **Priority:** Critical
- **ETA:** E5+ (After F1 + E4)
- **Status:** Partial support — `generic_functions` HashMap exists but unused
- **Notes:** Foundation laid in `semantic.rs::generic_functions`, `instantiated_generics`. No concrete implementation.

---

## UF-009: Traits / Type Classes

- **Layer:** Semantic
- **Priority:** Critical
- **ETA:** After Generics
- **Status:** `قابل_للطباعة` (Printable) trait exists as hardcoded special case
- **Notes:** No general trait system. Single built-in trait (`Display` equivalent)

---

## UF-010: Closure Type Inference

- **Layer:** Semantic
- **Priority:** Medium
- **ETA:** Generics Phase
- **Status:** Closure codegen exists but type inference is limited
- **Notes:** Closures work when types are unambiguous

---

## UF-011: RParen / Delimiter Mismatch in Complex Expressions

- **Layer:** Parser
- **Priority:** Medium
- **ETA:** F1.2
- **Status:** Parser produces "كنا نتوقع الرمز RParen لكننا وجدنا" in nested expressions
- **Tests failing:** Multiple `ast_100/` tests
- **Notes:** Likely related to expression nesting limit or parenthesization handling

---

## UF-012: Null/Optional (`عدم`) in Complex Contexts

- **Layer:** Semantic
- **Priority:** Medium
- **ETA:** Generics Phase
- **Status:** "Null expression failed: المتغير 'عدم' غير معرف"
- **Tests failing:** `test_null_expression`
- **Notes:** `عدم` (null) keyword handling incomplete in some expression contexts

---

## UF-013: Self-Host (Compiler Compiling Itself)

- **Layer:** All
- **Priority:** Critical
- **ETA:** Post-Generics
- **Status:** 93 parser errors when parsing `combined_self_host.sha`
- **Tests failing:** `test_self_host_trace`, `test_compiler_lexer_sha`, `test_compiler_lexer_sha_mir`
- **Notes:** Separate project milestone. Requires all UF-001 through UF-012 to be resolved first, plus language features needed for self-compilation (Generics, Traits, Macros)

---

## UF-014: Encoding — Windows-1256 / Legacy Arabic Encodings

- **Layer:** All
- **Priority:** High
- **ETA:** F1.1
- **Status:** 61 test files contain Windows-1256 encoded bytes instead of UTF-8
- **Tests failing:** 61 encoding-related failures (filenames with `?` replacing Arabic chars)
- **Notes:** Files were corrupted during a transfer between encoding systems. `?` character replaces Arabic letters in filenames and content. Storage-level corruption, not compiler bug.

---

## UF-015: Package Manager / Module System

- **Layer:** All
- **Priority:** Low
- **ETA:** Post-1.0
- **Status:** Not implemented
- **Notes:** Import/export exists within single file, no multi-file module system

---

## UF-016: IDE / LSP Protocol

- **Layer:** Infrastructure
- **Priority:** Low
- **ETA:** Post-1.0
- **Status:** LSP server skeleton exists (`lsp_server.rs`) but incomplete
- **Notes:** Diagnostic publishing works but completions/hover/go-to-definition not fully implemented
