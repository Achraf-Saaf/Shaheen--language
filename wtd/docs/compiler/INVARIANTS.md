# Compiler Invariants

These rules define the contract between stages of the Shahin compiler. They must not be violated by any contribution.

## Scope & Applicability

- All invariants apply to **both** legacy and arena pipelines.
- Violation of any invariant is a compiler bug.
- Exception requires documented justification approved by the project lead.

---

## 1. Parser → AST

**I1.1** Every `تطبيق TraitName لـ StructName { ... }` produces a distinct AST node (or arena `Node::ImplDeclaration`). It must NOT be silently wrapped in an `ExpressionStatement` or other node that loses the `trait_name` field.

**I1.2** Trait method signatures (name, parameters, return type) must be preserved identically from source to AST.

**I1.3** Generic type parameters on functions and structs must produce `GenericParam` nodes with their bounds preserved.

---

## 2. Semantic Analysis → Type Resolution

**I2.1** Every `MethodCall` node must exit semantic analysis with a valid `MethodResolution` stored in `node_method_resolutions`. If the call cannot be resolved, a diagnostic must be emitted.

**I2.2** `MethodResolution::TraitBoundMethod` must contain:
- `typevar_id`: the TypeVar ID of the receiver
- `trait_name`: the normalized name of the trait defining the method
- `method_name`: the method name
- `param_types` / `return_type`: from the trait declaration

**I2.3** `MethodResolution::StructMethod` must contain the concrete struct name and the matched method signature.

**I2.4** For any TypeVar with trait bounds, all bounds must be registered in `type_bounds[typevar_id]` before any method call resolution.

---

## 3. Semantic → Registry

**I3.1** After semantic analysis of a `تطبيق ... لـ ... { ... }` block:
- The impl must be registered in `trait_impls` (accessible via `get_trait_impls()`)
- Each method must be registered in `struct_methods` (via `register_struct_method_legacy()`)
- The trait must be registered in `trait_registry` (via `register_trait_legacy()`)

**I3.2** All Arabic identifiers (trait names, struct names) must be stored normalized. Normalization replaces ه → ة at word endings via `normalize_arabic_name()`.

**I3.3** The `trait_registry` and `trait_impls` must be consistent: every method listed in a trait impl must have a corresponding method in the trait definition (default methods excepted).

---

## 4. Semantic → MIR

**I4.1** MIR lowering must NOT redo semantic analysis. It must consume the `MethodResolution` and `method_origins` produced by the semantic phase.

**I4.2** `ArenaToMir` must NOT read the AST directly to resolve trait methods. It must only use:
- `node_method_resolutions` (for method call lowering)
- `method_origins` (for monomorphization patching)
- `trait_impls` (for concrete dispatch resolution)

**I4.3** When lowering a trait-bound method call (`MethodOrigin::TraitBound`), the `func` operand of the Call terminator must use the intermediate mangling convention `TraitName@methodName`. This is a placeholder — not a final name.

**I4.4** A `MethodOrigin::TraitBound { typevar_id }` must be recorded for every lowered method call that resolved through a TypeVar trait bound.

---

## 5. MIR → Monomorphization

**I5.1** The monomorphizer must NOT read the arena AST. It operates only on MIR, `typevar_map`, and `trait_impls`.

**I5.2** After monomorphization of a generic function, every `TraitName@methodName` in Call terminators must be patched to `ConcreteStruct#methodName` OR a diagnostic must explain why patching failed.

**I5.3** `patch_trait_bound_calls()` must:
- Walk `method_origins` for every monomorphized function
- For each `MethodOrigin::TraitBound`, check if the TypeVar is in the `typevar_map`
- Resolve via `resolve_trait_bound_call()` or `resolve_trait_impl()`
- If resolution succeeds, patch the Call terminator's `func` operand

**I5.4** `InstantiationRequest` must carry a `typevar_map: HashMap<usize, ShahinType>` that maps TypeVar IDs to their concrete types. The map must NOT use positional parameter names.

---

## 6. Monomorphization → LLVM (Future)

**I6.1** The LLVM backend must NEVER encounter a `TraitName@methodName` mangled name. All such names must be resolved by the end of monomorphization.

**I6.2** The LLVM backend must NEVER encounter a `TypeVar` in type information. All type variables must be resolved to concrete types by the end of Phase 5.

---

## 7. Cross-Cutting

**I7.1** The shared module `trait_resolution.rs` must remain a pure data-transformation layer. It must not import or depend on `SemanticArena` or `SemanticAnalyzer`.

**I7.2** `trait_checker.rs` owns `normalize_arabic_name()`. No other module may define its own normalization.

**I7.3** The arena pipeline (`SemanticArena`) is the source of truth. The legacy pipeline (`SemanticAnalyzer`) bridges to the arena when `arena_for_analysis` is set. When both are active, they must agree on all registered types, traits, and trait impls.

**I7.4** No diagnostic or error message may originate from MIR or the LLVM backend for trait resolution failures. All trait resolution diagnostics must be emitted by the semantic phase.

**I7.5** Every default trait method body must be lowered to MIR **exactly once** (at trait declaration time). During monomorphization, the default MIR must be cloned and substituted — never re-analyzed from AST. Violation: re-analyzing a default method body from AST during monomorphization.

**I7.6** Every default trait method must have **exactly one** MIR representation for the entire lifetime of the compiler. Cloning is permitted. Re-lowering the same method body (via `ArenaToMir` or any other lowering pass) more than once is forbidden.

---

## 8. Const Generics (CG)

> Added after I7. These invariants ensure that const generic parameters (`Array<T, N>`) survive all compiler stages without silent information loss.

**CG-1** No stage may drop `ConstExpr` to `None` unless the type is dynamic by origin. All conversion functions (`shahin_type_to_kind`, `shahin_type_to_type_id_readonly`, `intern_shahin_type`, `shahin_type_to_type_id`, `type_id_to_shahin_type`, `map_semantic_type`) must carry the `Option<ConstExpr>` through.

**CG-2** All array size specialization must pass through `substitute_const_expr()`. No hand-written parameter-name-to-value replacement outside that function.

**CG-3** Mangling must use the specialized (substituted) `ConstExpr`, never the unspecialized parameter name. `mangle_const_expr()` must produce deterministic output based only on the `ConstExpr` variant, not `Debug`/`Display` formatting.

**CG-4** `TypeId` must produce distinct ids for `Array<T, 4>`, `Array<T, 8>`, and `Array<T>` (no size). The `size` field of `ShahinType::Array` must participate in type interning and type-id computation.

---

## 9. Runtime Dispatch (I10)

> These invariants ensure the separation between compile-time specialization (I9) and runtime dispatch (I10). VirtualCall is the final stage and must never re-enter compile-time resolution.

**INV-VC1** VirtualCall Never Re-enters Compile-Time Resolution

The pipeline for trait method dispatch is strictly unidirectional:

```
Semantic Resolution
        │
        ▼
TraitImplSpecialization (I9)
        │
        ▼
VTable Generation
        │
        ▼
VirtualCall (I10)
        │
        ▼
IR Indirect Call
```

**Forbidden flows:**
- VirtualCall → Ranking (compile-time candidate selection)
- VirtualCall → CandidateProvider (trait impl lookup)
- VirtualCall → TraitImplSpecialization

**Verification:**
- Code review: `mir_to_ir.rs` VirtualCall arm generates only indirect calls via vtable
- No call to `resolve_trait_bound_call()` or `resolve_trait_impl()` from VirtualCall IR generation
- MIR validator: VirtualCall terminator never contains `TraitName@methodName` mangled names

---

## 10. Symbol Identity & Module System (I11)

> These invariants ensure the compiler transitions from name-based to identity-based compilation (AP-01). All semantic entities have canonical SymbolId, and registries are views over the CanonicalSymbolTable.

**INV-MD1** Symbol Identity Independent From Files

Moving a definition between files within the same module does not change its canonical identity.

**Verification:**
- Rename file → Same SymbolId
- Split file → Same SymbolId
- Merge files → Same SymbolId

**INV-MD2** Import Resolution Is Deterministic

Given the same workspace, import resolution always produces the same module graph.

**Verification:**
- Repeated builds produce identical graphs
- No dependence on file system ordering

**INV-MD3** Import Order Does Not Affect Semantics

```
import a
import b
```

vs.

```
import b
import a
```

Must produce identical symbol resolution and MIR.

**INV-MD4** No Duplicate Registration Across Modules

Every semantic entity is registered exactly once in the CanonicalSymbolTable.

**Verification:**
- No duplicate SymbolIds for the same entity
- Aliases resolve to the same SymbolId
- Imports do not create new symbols

**INV-MD5** Import Cycles Detected Before Semantic Analysis

Cycle detection happens during Module Graph construction, before Semantic Analysis.

**Verification:**
- Pipeline: Package Discovery → Module Graph → Cycle Detection → Semantic Analysis

**INV-MD6** File Layout Does Not Define Symbol Identity

Symbol identity is defined by PackageId + ModuleId + SymbolName, NOT by file path or directory structure.

**Verification:**
- Moving definitions between files preserves SymbolId
- Renaming files preserves SymbolId

**INV-MD7** Semantic Analysis Never Performs Filesystem Lookup

Semantic Analysis has no knowledge of file paths, file names, or import statements.

**Verification:**
- Semantic operates only on resolved identities
- No `lookup("name")` in Semantic Analysis

**INV-MD8** Every Identifier Resolves Before Semantic Analysis

After Name Resolution, the following operations are forbidden:
- `lookup("name")` in Semantic Analysis
- `lookup("name")` in Trait Resolution
- `lookup("name")` in Specialization
- `lookup("name")` in MIR lowering

**Verification:**
- Code review: no string-based lookups after Name Resolution
- All consumers use SymbolId/TypeId/TraitId/FunctionId

**INV-MD9** Every Semantic Entity Has One Canonical Identity

No entity has multiple SymbolIds. No aliases create new identities.

**Verification:**
- `test_symbol_identity_uniqueness`: same registration → same SymbolId
- No `SymbolId(10)` and `SymbolId(99)` for the same entity

**INV-MD10** Registries Never Own Identity

Registries are Views over CanonicalSymbolTable, not owners of identity.

**Verification:**
- CanonicalSymbolTable is the sole owner of identity
- Registries store SymbolId references, not independent IDs

**INV-MD11** Semantic Decisions Use Identities, Not Display Names

No semantic decision may depend on user-visible name strings after canonical resolution.

**Applies to:**
- Overload resolution
- Trait matching
- Specialization
- Monomorphization
- MIR lowering

**Verification:**
- Code review: no string comparisons in semantic decisions
- All decisions use SymbolId/TypeId/TraitId/FunctionId

**INV-MD12** Specialized IDs Never Own Identity (ADR-024)

TypeId, TraitId, FunctionId are typed views over SymbolId. They never allocate or own semantic identity.

**Verification:**
- TraitId = newtype wrapper around SymbolId
- TypeId = newtype wrapper around SymbolId
- FunctionId = newtype wrapper around SymbolId
- `test_trait_symbol_identity_consistency`: TraitId wraps SymbolId

**INV-MD13** Registries Are SymbolId Indexed (ADR-024)

Every semantic registry stores SymbolId references. String keys are allowed only during unresolved frontend stages.

**Verification:**
- TraitImplRegistry: HashMap<SymbolId, ...> (after migration)
- Type Registry: HashMap<SymbolId, ...> (after migration)
- Function Registry: HashMap<SymbolId, ...> (after migration)

**INV-MD14** Unresolved Names Exist Only Before Name Resolution

Strings are allowed only in parser and unresolved frontend stages. Semantic, Trait Resolution, Specialization, and MIR must consume canonical identities.

**Verification:**
- Code review: no `trait_name: String` as decision source in Semantic/TraitResolution/Specialization/MIR
- `test_no_string_identity_after_resolution`: verifies no string-based identity after Name Resolution
- NameResolver is the single point of String → SymbolId conversion

**INV-MD15** Trait Resolution Uses Canonical Identity

Trait resolution decisions are performed only using TraitId and TypeId. Names are allowed only during compatibility adaptation.

**Verification:**
- Code review: Trait resolution uses TraitId/TypeId, not string names
- `test_trait_resolution_uses_canonical_identity`: verifies trait resolution uses IDs
- SymbolTraitImplRegistry uses TraitId/TypeId keys, not String

**INV-MD16** Compatibility Layers Cannot Own Semantic State

Compatibility adapters may translate legacy interfaces to canonical identities, but they never store or decide semantic information.

**Verification:**
- Code review: no HashMap<String, TraitImpl> in adapters
- `test_adapter_no_duplicate_storage`: verifies adapter does not store data
- Adapters only translate → forward, never own state

**INV-MD17** Type Resolution Uses TypeId Only After Resolution

After name resolution, all type semantic decisions operate on TypeId. Type names exist only for diagnostics and user-facing output.

**Verification:**
- Code review: Type resolution uses TypeId, not string names
- `test_type_resolution_uses_type_id`: verifies type resolution uses IDs
- SymbolTypeRegistry uses TypeId keys, not String

**INV-MD18** Adapters Cannot Bypass Canonical Resolution

Compatibility adapters must resolve names through NameResolver and may not construct or allocate SymbolId/TypeId directly.

**Verification:**
- Code review: adapters use NameResolver, never construct IDs manually
- `test_adapter_uses_name_resolver`: verifies adapter goes through NameResolver
- No manual SymbolId/TypeId allocation in adapters

**INV-MD19** Functions Are Resolved by FunctionId After Name Resolution

After canonical resolution, function identity and call resolution use FunctionId. Function names exist only for lookup and diagnostics before resolution.

**Verification:**
- Code review: Function resolution uses FunctionId, not string names
- `test_function_resolution_uses_function_id`: verifies function resolution uses IDs
- SymbolFunctionRegistry uses FunctionId keys, not String

**INV-MD20** Function Adapter Preserves Canonical Identity

Function registry adapters must resolve names through NameResolver and may not construct or allocate FunctionId directly. Function display names are for diagnostics only.

**Verification:**
- Code review: FunctionRegistryAdapter uses NameResolver, never constructs IDs
- `test_function_adapter_preserves_identity`: verifies adapter preserves FunctionId
- No manual FunctionId allocation in function adapters

**INV-MD21** Module Identity Is Independent From File Layout

ModuleId is canonical and independent from file paths. Renaming or moving files does not change ModuleId.

**Verification:**
- Code review: ModuleId allocation uses PackageId + ModuleName, not file path
- `test_module_identity_file_independence`: verifies file rename doesn't change ModuleId
- Module identity persists across file system changes

**INV-MD22** Module Graph Is Built Before Semantic Analysis

Module graph construction and cycle detection complete before semantic analysis begins.

**Verification:**
- Code review: Module graph built in early compilation phase
- `test_module_graph_before_semantic`: verifies graph construction precedes semantic analysis
- Import cycles detected before semantic resolution

**INV-MD23** Import Resolution Does Not Own Symbols

Import resolver only links modules and symbols; it does not own or allocate symbol identities.

**Verification:**
- Code review: ImportResolver uses existing ModuleId/SymbolId, never creates new ones
- `test_import_resolver_no_symbol_ownership`: verifies resolver doesn't own symbols
- Import resolution is lookup-only after identity allocation

**INV-MD24** Import Cycles Are Detected Before Semantic Resolution

Circular import dependencies are detected and reported before semantic analysis starts.

**Verification:**
- Code review: Cycle detection in module graph phase
- `test_import_cycle_detection_before_semantic`: verifies cycles caught early
- ImportCycleError raised before SemanticError

**INV-MD25** Import Resolution Produces Canonical Identities

After import resolution, all imports reference canonical ModuleId/SymbolId. String names exist only for diagnostics.

**Verification:**
- Code review: Import resolution uses ModuleId/SymbolId, not string names
- `test_import_resolution_uses_canonical_ids`: verifies imports use canonical identities
- ResolvedImport contains ModuleId/SymbolId, not String

**INV-MD26** Import Resolver Does Not Own Symbols

Import resolver only links existing modules and symbols; it does not own or allocate symbol identities.

**Verification:**
- Code review: ImportResolver uses existing ModuleId/SymbolId, never creates new ones
- `test_import_resolver_no_symbol_ownership`: verifies resolver doesn't own symbols
- Import resolution is lookup-only after identity allocation

**INV-MD27** Import Order Does Not Affect Resolution

Import resolution produces the same canonical identities regardless of import statement order.

**Verification:**
- Code review: Import resolution is order-independent
- `test_import_order_independence`: verifies different import orders produce same result
- Deterministic import resolution regardless of statement order

**INV-MD28** Semantic Resolution Consumes Canonical Identifiers Only

Semantic analysis must use SymbolId for all resolution, not string names. String names exist only for diagnostics.

**Verification:**
- Code review: Semantic analysis uses SymbolId, not String lookups
- `test_semantic_uses_symbol_ids`: verifies semantic consumes canonical identities
- No HashMap<String, ...> in semantic resolution paths

**INV-MD29** Every Identifier Has Exactly One Resolution Result

Each identifier resolves to exactly one SymbolId in a given scope. Ambiguous imports are errors, not implicit choices.

**Verification:**
- Code review: Name resolution returns single SymbolId or error
- `test_identifier_single_resolution`: verifies one-to-one mapping
- AmbiguousSymbolError raised for conflicts

**INV-MD30** Visibility Is Checked After Identity Resolution

Visibility (public/private/module-private) is checked after identity resolution, not before. Symbol identity exists regardless of visibility.

**Verification:**
- Code review: Visibility checks happen after SymbolId resolution
- `test_visibility_after_identity`: verifies identity exists before visibility check
- VisibilityDeniedError separate from NotFoundError

**INV-MD31** Import Aliases Never Create New Identity

Import aliases (e.g., `use foo::List as MyList`) reference existing SymbolId, never create new identity.

**Verification:**
- Code review: Import aliases map to existing SymbolId
- `test_alias_preserves_identity`: verifies aliases don't create new SymbolId
- MyList and List resolve to same SymbolId

**INV-MD32** Visibility Checks Never Create or Modify Symbol Identity

Visibility checks can only accept or deny access; they never create, modify, or copy SymbolId. Symbol identity exists regardless of visibility.

**Verification:**
- Code review: VisibilityChecker never creates or modifies SymbolId
- `test_visibility_no_identity_creation`: verifies visibility doesn't create identity
- VisibilityDeniedError separate from NotFoundError

**INV-MD33** Trait Resolution Never Performs String-Based Lookup After Name Resolution

Trait resolution must use TraitId and TypeId for all lookups after name resolution. String-based lookups are only allowed during name resolution itself.

**Verification:**
- Code review: trait_resolution.rs has no string-based lookup after name resolution
- `test_trait_resolution_uses_ids`: verifies trait resolution uses TraitId/TypeId
- Specialization receives IDs, not names
- Candidate provider operates on IDs only

**INV-MD34** Identity Migration Does Not Change Semantic Behavior

(ADR-025) During the I11 identity migration, semantic entities are registered into both legacy and canonical registries. Introducing canonical identity must never change resolution results, impl selection, or type lookup.

**Verification:**
- Code review: registration writes both registries from the same analysis event; neither is derived from the other
- `test_bridge_does_not_change_resolution`: same resolution before/after `trait_id` introduction
- `test_bridge_populates_trait_id`: canonical identity populated and idempotent
- Legacy consumers (arena_to_mir, candidate providers, trait_checker) unchanged until decommission

---

## E2 Closure: NLL Borrow-Ending with Dummy Spans

### E2-CLOSURE-1: NLL Location Ordering

**Invariant:** The ownership engine's NLL borrow-liveness checks must produce a total ordering of AST operations even when all source spans are `(0, 0)` (NullResolver path).

**Authority:** `ownership.rs` → `Location.seq` field + custom `Ord`; `ownership_context.rs` → `stamp()` method

**Root Cause (now fixed):** `convert_program()` uses `NullResolver`, producing `(0, 0)` spans for every AST node. The original `Location` type compared only `(line, column)`, making all operations appear simultaneous. This broke `nll_end_for()` (always returned `None` → borrows always live) and `move_variable()` (used a simple boolean `is_borrowed` flag instead of NLL-aware liveness).

**Implementation Chain:**
1. `Location` struct (`ownership.rs:44`): added `seq: usize` field with custom `Ord` — `(line, column, seq)` comparison provides total ordering even when source positions are equal.
2. `OwnershipContext::stamp()` (`ownership_context.rs:57`): monotonically increments `visit_seq` counter, stamping every `Location` that passes through `update_last_use`, `check_access`, or `move_variable`.
3. `move_variable()` (`ownership.rs:1613`): replaced `is_borrowed(from)` boolean with NLL-aware `is_borrow_live_at()` check — iterates active borrows and only rejects if a borrow is LIVE at the move location.
4. `nll_end_for()` (`ownership.rs:2479`): holder's last-use gets stamped `seq > 0`, borrow start remains `(0,0,0)` from `Location::from_span`, so `loc > start` correctly evaluates to `true`.

**Verification:**
- `e2_references_nll.rs`: 27/27 (was 25/27, C2 and C3 now pass)
- `--lib ownership`: 1681/1681 (zero regressions)
- All integration test suites pass

### E2-CLOSURE-2: NLL-Aware Move Checking

**Invariant:** `move_variable()` must check borrow liveness at the move location, not just the existence of a borrow. A move after the holder's last use must be accepted.

**Authority:** `ownership.rs:1613` → `move_variable()`

---

## E3 Closure: Pattern-Match Narrowing Authority

### E3-CLOSURE-1: Optional Type Narrowing

**Invariant:** When matching on a value of type `Optional(T)` with the pattern `بعض(بinded)`, the bound variable MUST have type `T` (the inner type), not `Optional(T)` or an unconstrained TypeVar.

**Authority:** `semantic_arena.rs` → `narrow_pattern_bindings` (line ~2907) and `visit_identifier` (line ~3687)

**Implementation Chain:**
1. Parser (`parser.rs`): `Token::Some` → `parse_some_expression()` → `SomeExpression`; `Token::None` → `NoneExpression`; both as prefix expressions and match patterns
2. Converter (`convert.rs`): `SomeExpression` → `Node::OptionalValue { inner: Some(...) }`; `NoneExpression` → `Node::OptionalValue { inner: None }`
3. Semantic arena (`semantic_arena.rs`): `visit_optional_value` → types node as `Optional(inner_type)`
4. Pattern matching (`semantic_arena.rs`): `narrow_pattern_bindings` handles `Optional(T)` discriminant by extracting inner type for `PatternEnum` args
5. Variable resolution (`semantic_arena.rs`): `visit_identifier` checks `narrowed_pattern_vars` before declaration type

**Verification:** `e3_type_safety_closure.rs` — 6 P0-C tests + 2 cross-cutting tests

### E3-CLOSURE-2: Optional Unicode Canonical Spelling

**Invariant:** The `match_checker.rs` Optional pattern matching must use the canonical Arabic spelling `لا_شئ` (with ئ U+0626, 5 chars) matching the parser's `Token::None` definition (`parser.rs:3302`). NOT `لا_شيء` (with ء U+0621).

**Authority:** `match_checker.rs:230,234` + `parser.rs:3302`

**Root Cause (now fixed):** `match_checker.rs` used `لا_شيء` (ء) while the lexer canonicalizes to `لا_شئ` (ئ). The lexer's `normalize_char` folds all ة→ه, ى→ي, and أ/إ/آ→ا, but ء and ئ are distinct. This caused 4 E3 test failures (33/37 → 37/37).

**Verification:** `e3_type_safety_closure.rs` — 37/37 (was 33/37)

---

## E4 Closure: Pattern Classification Authority

### E4-CLOSURE-1: Pattern Classification

**Invariant:** Pattern branches with specific value bindings (`StringLiteral`, `NumberLiteral`) must NOT be treated as catch-all. The `analyze_patterns` function must track covered literal values separately.

**Authority:** `match_checker.rs` → `PatternCoverage` struct and `analyze_patterns` function

**Verification:** `match_checker::tests` — 19/19 (8 new E4 adversarial probes added)

---

## Known Limitations

### ADV01/ADV02: Generic Enum Copy-Derivation Not Yet Propagated

**Symptom:** Two sequential `طابق` (match) operations on the same `خيار<عدد>` (Option<Number>) value produce a `UseAfterMove` error, even though `عدд` is Copy and `خيار<عدد>` should be Copy under §3.9.

**Root Cause:** The enum Copy-derivation in `semantic_arena.rs:942-951` checks variant field types at **declaration time** when the type parameter is still a `TypeVar` (unresolved → defaults to `move_type()`). The derived `is_copy=false` is never re-evaluated after generic instantiation resolves `ت` → `عدд`.

**Impact:** Two tests marked `#[ignore]`:
- `adv02_copy_payload_allows_rematch`
- `adv01b_sibling_copy_exemption_still_valid`

**Soundness:** Conservative non-Copy for generic enums is **sound** (may reject valid programs but never allows invalid ones). No UseAfterMove can slip through.

**Fix Path:** Re-evaluate enum Copy-derivation after generic instantiation, or add a post-instantiation pass to `TypePropertyMap` that checks all enum types again with resolved field types.

---

## Invariant Verification

Each invariant is verified by at least one of:
- **Compiler test** (unit test or integration test)
- **Static assertion** (compile-time check)
- **Validation pass** (MIR validator, type checker)
- **Regression harness** (cross-pipeline comparison)

| Invariant | Verification |
|-----------|-------------|
| I1.1 | `test_trait_bound_monomorphization_concrete_dispatch` |
| I2.1 | `lookup_method_resolution()` tests |
| I2.2 | `MethodResolution` debug assertions |
| I3.1 | `trait_impls` key assertions in tests |
| I4.1 | Code review: no `arena.get()` in MIR lowering for trait resolution |
| I4.3 | MIR test: `func` contains `@` for TraitBound |
| I5.2 | MIR test: `func` does NOT contain `@` after monomorphization |
| I5.4 | `RequiredInstantiation.typevar_map` type signature |
| I7.1 | `trait_resolution.rs` imports: no `use crate::semantic_arena` |
| I7.2 | Grep: no other `normalize_arabic_name` definitions |
| I7.5 | Code review: monomorphization clones MIR, does not re-parse AST for default methods |
| I7.6 | Test: default method MIR generated exactly once; `ArenaToMir` not invoked again on same body |
| CG-1 (I-043) | `test_array_const_expr_preserved_through_shahin_type_to_kind` and similar for all 5 conversion functions |
| CG-2 (I-044) | Call graph analysis: `substitute_const_expr()` is the only call site handling `ConstExpr::Name` in specialize path |
| CG-3 (I-045) | `test_mangling_consistency_after_substitution` — same array mangled name before and after substitution |
| E2-CLOSURE-1 | `e2_references_nll.rs` 27/27 + `--lib ownership` 1681/1681 |
| E2-CLOSURE-2 | `e2_c3_borrow_ends_then_move` passes (borrow ended before move) |
| E4-CLOSURE-1 | `match_checker::tests` 19/19 |
| CG-4 (I-046) | `test_array_sizes_differentiate_type_ids` + `test_array_dynamic_vs_fixed_different_type_ids` |
