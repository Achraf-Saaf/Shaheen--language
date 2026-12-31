# E1.5 Gate Report — Generic Function Semantics (Call-Site Instantiation)

**Status: PASSED** — 15/15 certification corpus, full regression green.

```
lib tests                1664 passed   0 failed
architecture               35 passed   0 failed
test_arena_e2e             45 passed   0 failed
E1.1 identity contract     24 passed   0 failed
E1.2 lossless bridge       31 passed   0 failed
E1.3 engine authority      26 passed   0 failed
E1.4 surface contract      27 passed   0 failed
E1.5 fn semantics          15 passed   0 failed   ← NEW
certification corpus       10 passed   0 failed
─────────────────────────────────────────────────
TOTAL                    1877 passed   0 failed
```

## The Gate

> **Generic call → concrete substitution → ACTUAL specialized MIR**

Not "the semantic layer knows the type". Each corpus case runs the full
pipeline (lex → parse → normalize → convert → semantic → monomorphization →
MIR → LLVM IR) and asserts on emitted MIR function names and IR signatures.

## THE HISTORICAL BREAK (found + fixed this phase)

Functions were never registered in the canonical symbol table (`self.symbols`).
Only structs (~line 3150) and enums (~line 3240) were registered. Consequence:

- `symbols.lookup(fn_name, SymbolKind::Function, None)` at every generic call
  site returned `None`
- `function_id = None` → in production builds (`#[cfg(not(test))]`) the
  instantiation request was **silently dropped** — no panic, no diagnostic
- Internal I8.1 tests kept passing because test builds enable the legacy
  `InstantiationTarget::FunctionName` fallback (`#[cfg(test)]`), masking the gap

**Fix**: one surgical registration inside `visit_function_declaration`
(mirrors struct registration; `symbols.register` is idempotent per INV-MD9).

This is exactly the class of bug the authority-chain methodology exists to
surface: a masked fallback made a broken production path look green for
months.

## Changes

### `src/semantic_arena.rs`
1. **E1.5-A**: register functions in `symbols` (`visit_function_declaration`)
2. **E1.5-B diagnostics** (`visit_call_expression`):
   - Removed visiting `generic_args` as value identifiers (spurious
     `متغير غير معرّف` on every valid turbofish call)
   - Wrong explicit arity → `"عدد وسائط الأنواع الصريحة ({}) لا يطابق عدد
     المعاملات العامة للدالة '{}' ({})"` — diagnostic, never ICE
   - New `check_explicit_arg_compatibility` helper: `الهوية::<نص>(42)` →
     `"نوع الوسيطة '{}' لا يطابق النوع الصريح '{}' للمعامل العام '{}' في
     الاستدعاء '{}'"` (primitive-kind comparison via `type_name_to_kind`)
3. **E1.5-C deferral**: when an argument is genuinely generic
   (`ArenaTypeKind::TypeVar` — i.e., the call sits inside a template body),
   the semantic request is deferred to monomorphization time. Unknown-typed
   args keep legacy behavior so error-recovery diagnostics are not silenced.

### `src/arena_to_mir.rs`
4. **Phase ordering fix**: Phase 3 (semantic-request drain) extracted into
   `drain_semantic_instantiation_requests` and moved BEFORE lowering.
   Previously lowering ran first, call-site enqueues claimed cache slots,
   and Phase 3 always hit dedup — silently skipping dependency-graph
   registration (caught by I8.6/I8.7 regression).
5. **Call-site dependency discovery** (`enqueue_call_site_instantiation`):
   generic callees reached during lowering are enqueued with instance-cache
   dedup — this makes dependent chains work (`خارجية<عدد>` enqueues
   `داخلية@عدد`). Registers I8.6 graph nodes. Rejects Unknown/TypeVar
   mappings (no junk `__unk` instances).
6. **Structural inference** (`infer_arg_concrete_type(s)`): nested generic
   calls resolve by recursively inferring the inner call's mapping and
   substituting its declared return type (`fn_return_types`). The semantic
   layer only knows `TypeVar` for inner calls.
7. **Termination ceiling [M-2]**: Phase 5 caps processed instantiations at
   4096 with an Arabic diagnostic beyond it — pathological self-expanding
   instantiation terminates instead of hanging.
8. **Type-name seam widened**: Phase 3 resolution accepts the real lexer
   keywords `منطقي` (Boolean) and `فراغ` (Void) alongside legacy spellings.
   Turbofish records user-written names; `::<منطقي>` previously failed
   resolution silently.

## Certification Corpus (`tests/e15_generic_function_semantics.rs`)

| # | Case | Asserts |
|---|------|---------|
| 1 | identity + explicit arg | `الهويه__ad` exists in MIR; zero diags |
| 1b | specialized signature | IR contains `define i64 @` |
| 2 | identity + inferred arg | one specialization |
| 3a | two params, explicit | `اول__ad_ns` |
| 3b | two params, inferred | one specialization |
| 4 | generic return type | concrete type flows into caller (`main -> عدد`) |
| 5a | nested call, same T | dedup → exactly 1 spec |
| 5b | nested call, mixed | inner `نص` flows into outer `ت` |
| 6 | wrong arity | Arabic arity diagnostic, NO ICE |
| 7 | incompatible explicit arg | compatibility diagnostic, NO ICE |
| 8 | same T twice | cache dedup → ONE specialization |
| 9a | two different types | TWO specializations |
| 9b | distinct signatures | عدد→i64 present in IR |
| 10 | dependent instantiation guard | both fns specialize once, terminates |
| + | uncalled template | NOT instantiated |

Test-side note: MIR function names carry lexer-normalized identifiers
(أإآ→ا, ة→ه, ى→ي); the corpus normalizes base names before prefix matching.
Char literals `'س'` remain unsupported (documented backlog item,
`language_surface_backlog.rs:39`) — chars are assigned by codepoint.

## Contract Answers

| Question | Answer |
|---|---|
| Do turbofish calls reach the queue? | Yes — semantic phase pushes `InstantiationTarget::Function(CanonicalFunctionId)` |
| Does inference cover multi-param? | Yes — positional mapping through `GenericParamInfo.type_var` ids |
| Do dependencies enqueue? | Yes — call-site discovery during Phase 5 lowering |
| Dedup? | Instance cache keyed `(fn_key, sorted typevar map)` — O(1) |
| Termination? | Cache dedup (same key never re-enqueued) + hard 4096 ceiling |
| Diagnostics not ICE? | Corpus cases 6/7 prove arity + mismatch paths |

## Invariants Introduced / Honored

- **[INV-E15-1]** Every valid generic call site yields exactly one cached
  specialization per distinct type mapping.
- **[INV-E15-2]** A TypeVar-typed argument defers instantiation to
  monomorphization time; it never produces a junk `غير_معروف` instance.
- **[M-2]** Monomorphization processes ≤ 4096 instances; exceeding is a
  diagnostic, never a hang.
- **[M-4]** Mangling sorts by TypeVar ID (pre-existing, exercised here).

## Deferred (feeds E1.6+)

- Method-level generics end-to-end (requests pushed, but `GenericMethodTemplate`
  lowering shares only part of the new path) — verify in E1.6
- Generic STRUCT instantiation requests (`InstantiationTarget::Type`) use the
  same drain but lack corpus coverage here
- Bounds verification happens at queue-pop time; GAP-01 semantic-phase check
  covers top-level calls, dependency instances rely on Phase 5
- Cross-type infinite expansion (e.g., `ت → قائمة<ت>`) currently hits the
  [M-2] ceiling rather than a precise "infinite type" diagnostic
- Char literal syntax (backlog)

## Next

**E1.6 — Monomorphization Authority/Correctness**: promote the wired chain
(templates → RequiredInstantiation → substitution → work queue → cache →
mangling → MIR) from "works" to "authoritative", including method-level
generics, generic structs, and precise infinite-type diagnostics.
