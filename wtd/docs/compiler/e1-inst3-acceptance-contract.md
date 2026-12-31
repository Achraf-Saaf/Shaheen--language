# E1-INST-3 — Acceptance Contract for D-Gates

Status: FROZEN until Team 1 signals "API stable". Team 2 owns this contract.
Rule: adapt tests to the NEW API contract after verifying signatures;
never modify `GenericParamInfo` / semantic / type_inference for old tests.

## Harness (public pipeline only)
Lexer -> Parser -> normalize -> convert -> SemanticArena::analyze
-> ArenaToMir::generate_mir. cfg(test) channels are NOT valid observables.

## D1 — Production generic actually monomorphizes
Source:
    دالة الهوية<ت>(س: ت) -> ت { رجع س }
    دالة البداية() -> عددي { الهوية(42) }
Observable chain (ALL must hold):
  1. RequiredInstantiation queue non-empty during generation
     (observable via instantiation_cache entries after generate_mir).
  2. Exactly ONE specialized function exists whose name starts "الهوية__".
  3. Its MIR body contains the concrete instance (parameter typed number),
     not an unresolved template.
NOT sufficient: generate_mir() returning Ok / no errors.

## D2 — Explicit == inferred canonical instance identity
Two sources differing ONLY in call spelling:
    الهوية::<عدد>(42)   vs   الهوية(42)
Observable: sorted list of specialized names ("الهوية__*") is IDENTICAL
for both runs => same InstanceKey => same mangled identity => shared cache.
Note: the numeric type's canonical spelling is "عدد" (LANGUAGE_GRAMMAR.md:123,
language_dictionary.json). The earlier "::<عددی>" was a non-canonical legacy
spelling; no discount alias is added for عددی (director decision 2026-08-28).

## D3 — Cache dedup + type-distinct instances
Run A: three same-type calls (42/7/100)  => exactly 1 instance "الهوية__ad".
Run B: adds الهوية("a")                  => exactly 2 instances (number + text).
Observable: count + distinct mangled suffixes of "الهوية__*" functions.

## Un-freeze protocol
1. Receive Team 1 change report FIRST; diff it against this contract.
2. Fix E0609-style drift in tests only (e.g. Option<&GenericParamInfo> usage).
3. Open gates strictly in order: D1 passes -> then D2 -> then D3.
4. Never raise [ignore] on a gate whose predecessor has not passed.

## Evidence lineage
- Parity gap: arena_to_mir.rs:848–854 consumer + semantic_arena.rs producer
  cfg(test) legacy InstantiationTarget channel (E1-INST-1).
- Identity convergence point: name_to_shahin_type (arena_to_mir.rs:1136) ->
  ShahinType -> shahin_type_encoding; CanonicalTypeId injection site (E1-INST-2).
- type_name_to_encoding = vestigial (zero production callers); pinned by test a5.
