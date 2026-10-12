# E1-STD-BOUNDARY — Stdlib Boundary Audit (Team 2, exploratory)

Status (director): E1.10/E1.11 BOUNDARY CONTRACT. E1.11 not opened; Q1-Q5 must be settled before real Stdlib/Collections construction.
Scope: decide what belongs where BEFORE E1.11 stdlib work starts.
Evidence base: e19 (live Option lowering), e033 validator pipeline,
c31–c34 optimization pipelines, qamar exe path, crt_stub/tls_stub link
strategy, E0.3 mangling ABI. No production code changed by this audit.

## Layer map

    Shahin source
      ↓  (parser/semantic/type engine)
    خيار<T> / Result<T,E> as builtin generic enums (tagged layout:
    "enum_خيار<عدد>" observed live in MIR)
      ↓  (ArenaToMir monomorphization + instance cache)
    MIR  →  LLVM IR (qamar)  →  exe
      ↓                          ↓
    runtime ABI calls       C runtime (w64devkit) → OS

## Classification

### Compiler intrinsic (compiler MUST know the type; cannot be a library fn)
- some/لا_شيء construction + discriminant tagging (type-directed layout)
- طابق destructuring of wrapper enums (pattern compilation)
- move/borrow rules through pattern bindings (ownership is semantic, not
  callable)
- ? propagation desugar (needs enclosing error type = type-engine data)
- niche/layout POLICY for wrappers (uniform tag+payload now; pointer-niche
  optimization is a later ABI v2 decision, NOT a library concern)

### Runtime (small C/shim surface, stable ABI)
- allocation/free for payload-bearing variants (strings, boxed payloads)
- panic/abort entrypoint + message printing (single symbol, mangled-free)
- string primitives used by اطبع formatting
- NOTHING generic ever crosses this boundary: no type identity, no
  dispatch tables, no per-T code. Runtime sees bytes + one abort symbol.

### Pure Shahin (stdlib as ordinary generic code, zero ABI cost)
- all combinators: map / and_then / or_else / unwrap_or over خيار/Result
- default/fallback chains, validation helpers, iterator adapters later
- these monomorphize through the EXISTING instance cache — free reuse of
  everything E1 proved (D2 explicit==inferred, D3 dedup)

### Must NOT enter runtime (explicit exclusion list)
- generic instantiation decisions, cache keys, mangling
- ownership checks / use-after-move detection (compile-time only)
- Option/Result variant policy (tag width, ordering) — compiler-owned ABI
- trait resolution (build_std_trait_registry stays compile-side)

## Ownership concern hotspots found during audit
1. Payload drop on last move out of some(T) for T: نص/boxed — needs
   compiler-emitted drop glue, not runtime RTTI.
2. Nested خيار<خيار<T>> double-tag: inner لا_شيء is a VALUE; outer drop
   must consult exactly one level per destructuring step (e19 adv03 pins).
3. Borrowed arm bindings must not extend lifetime past the match scope.

## ABI questions to settle before E1.11 (decision list)
- Q1 tag width: i8 vs i32 per wrapper? (recommend fixed i32 now, revisit)
- Q2 payload alignment rule for خيار<نص> vs خيار<عدد>
- Q3 single canonical spelling for int keyword (عدد vs عددی duality seen
  in older internal tests) — fold into unicode contract ADR
- Q4 panic symbol name + link contract with crt_stub strategy
- Q5 does ? require Result before خيار unification (error-type inference)

## Verification hooks already in place
- tests/e1_or_adv.rs (Team 2): ownership abuse, diagnostic classes,
  determinism, explicit==inferred wrapper keys, boundary hygiene
- tests/e19_option_result_contract.rs (Team 1): constructive gates +
  executable capstone
