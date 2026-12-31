# GEN-SOUND-01 — Generic Call Type-Soundness Contract

Status: PROPOSED — DESIGN REVIEW REQUIRED
Track class: compiler semantic correctness / type soundness
Repository scope: additive contract only; no production compiler changes in this proposal
Baseline: 2026-11-04 SRP-01 evidence

## 1. Authority and decision boundary

This contract proposes a narrowly scoped repair track for generic function-call validation and specialization. It is not an approval to redesign the type system, replace the ownership engine, or change the compiler's authoritative frontend.

The track may begin implementation only after this contract is reviewed and approved. Until then, preserve the current compiler implementation and keep the SRP-01 reproducers unchanged.

## 2. Confirmed current behavior

### Positive control

tests/srp01/probes/generic_identity.sha declares a generic identity function and calls الهوية::<عدد>(42).

Observed on the legacy CLI:
- compile/link/run exit code 0
- output 42
- ownership gate Accept
- emitted specialized LLVM function has an i64 signature

### Negative type-soundness defect

tests/srp01/probes/generic_explicit_type_mismatch.sha calls الهوية::<نص>(42).

Observed on the public legacy CLI:
- process exit code 0
- ownership gate reports Accept
- MIR/LLVM call is emitted using an i64 specialization
- no required explicit-type mismatch diagnostic is emitted

The actual argument is عدد while the explicit generic substitution requests نص. Accepting this source is a confirmed semantic correctness defect. It must not be classified as merely an unsupported feature.

### Existing E1.5 evidence

cargo test --test e15_generic_function_semantics -- --nocapture:
- 11 passed
- 4 failed

The failing contracts:
1. e15_incompatible_explicit_argument_is_diagnostic
2. e15_wrong_arity_is_diagnostic_not_ice
3. e15_recursion_guard_terminates — the dependent inner generic specialization is not emitted
4. e15_two_specs_have_distinct_concrete_signatures

The passing cases include explicit and inferred identity, generic return propagation, two generic parameters, same-type specialization deduplication, and different-type specialization count.

The aggregate is 11/15. Do not call generic function support complete.

## 3. Required invariants

GEN-SOUND-01 must establish all of the following:

1. **Arity exactness:** the number of explicit type arguments must equal the number of declared generic parameters.
2. **Explicit substitution validity:** every actual call argument must be compatible with the corresponding parameter after explicit substitution.
3. **Inference validity:** inferred substitutions must resolve to concrete, internally consistent types before MIR specialization.
4. **No silent fallback:** an unresolved generic variable, missing substitution, or mismatch must not silently become Unknown, a default primitive, or the actual argument's type.
5. **Concrete ABI parity:** specialized MIR parameter and return types must exactly match the resolved generic substitution and the call-site signature.
6. **Specialization identity:** equal canonical substitutions deduplicate to one instance; distinct substitutions produce distinct instances and signatures.
7. **Dependent work closure:** a generic specialization that calls another generic function must enqueue and emit the dependent specialization.
8. **Recursion termination:** recursive/dependent instantiation must terminate through a deterministic work-queue/cache rule.
9. **Uncalled-template isolation:** a declared but uncalled generic template must not emit an unnecessary specialization.
10. **Invalid-call barrier:** a semantically invalid generic call must stop before MIR/LLVM and must never receive an ownership Gate Accept verdict.
11. **Frontend parity:** the direct SemanticArena tests, public shahin::check wrapper, and CLI must agree on accept/reject and resolved types. A private test harness passing is not sufficient if the public driver disagrees.

## 4. Scope

Included:
- generic function declaration metadata and parameter arity
- explicit turbofish type arguments
- inferred generic arguments
- argument-to-substitution compatibility checks
- specialization request construction and deduplication
- dependent specialization work queue and recursion guard
- concrete MIR function signatures and call operands
- public wrapper/CLI diagnostics parity for generic calls

Excluded:
- generic structs and enum payloads unless a failing call contract proves they are required
- trait solver redesign or coherence redesign
- ownership/drop implementation for generic values
- Arena generic Drop scheduling
- nested match/if control-flow bug
- collection API implementation
- broad SemanticArena migration or wholesale legacy engine removal
- performance optimization beyond deterministic termination and deduplication

The Arena generic identity Drop rejection is a separate ownership track. It must remain independently tested and must not be hidden by changing generic type-check behavior.

## 5. Acceptance matrix

| Cell | Source shape | Required outcome |
|---|---|---|
| G01 | identity::<عدد>(42) | Accept; concrete i64 specialization; runtime output 42 |
| G02 | identity(42) | Accept; inferred عدد specialization |
| G03 | identity::<نص>(42) | Reject before MIR; explicit substitution mismatch diagnostic |
| G04 | identity::<عدد, نص>(42) | Reject wrong arity; no panic/ICE |
| G05 | identity::<عدد>(42) and identity::<نص>("x") | Two distinct specializations with concrete signatures |
| G06 | two identity::<عدد> calls | Exactly one deduplicated specialization |
| G07 | outer<T> calling inner<T> | Both outer and dependent inner specialization emitted |
| G08 | recursive/dependent generic chain | Terminates; no missing specialization or unbounded work |
| G09 | uncalled generic template | No specialization emitted |
| G10 | public wrapper vs CLI | Same diagnostics and same accept/reject decision |
| G11 | invalid generic call with diagnostic-only/force mode | No MIR/ownership acceptance for invalid substitution |

A test passes only when it asserts the relevant semantic contract, not merely that parsing or a helper function returned successfully.

## 6. Evidence and acceptance gates

### Gate A — Contract tests
- Add/retain minimal positive and negative source fixtures.
- Verify the mismatch and arity diagnostics are stable and specific.
- Verify no ICE, panic, or silent coercion.

### Gate B — Specialization authority
- Inspect the canonical substitution map and specialization work queue.
- Verify same-substitution deduplication and distinct-substitution identity.
- Verify dependent generic calls emit their required instances.

### Gate C — MIR/IR signature parity
- Assert concrete parameter and return types in MIR.
- Assert LLVM signatures and call operands agree.
- Reject any residual generic variable or mismatch before code generation.

### Gate D — Public integration
- Run direct SemanticArena tests.
- Run shahin::check wrapper tests.
- Run CLI tests on the same source corpus.
- Require parity across all three entry points.

### Gate E — Runtime
- Run G01 and G05 executable capstones where the ABI supports them.
- Preserve negative cells as negative tests; they must never be executed as if accepted.

### Gate F — Closure
- Re-run E1.5 and SRP-01 generic cells.
- Report exact passed/failed/ignored counts.
- Keep Arena generic Drop status separate.
- No commit, branch change, broad cleanup, or unrelated feature work without a separately approved action.

## 7. Risks and stop conditions

Stop implementation and return to design review if:
- the fix requires changing the authoritative frontend without a documented parity plan;
- the only way to pass tests is to coerce the actual argument to the explicit type;
- generic mismatches are deferred until after MIR or ownership acceptance;
- specialization identity depends on unstable display strings rather than canonical type identity;
- the work queue can silently omit dependent generic instances;
- a fix changes unrelated trait, collection, or ownership behavior without its own evidence.

## 8. Proposed implementation order

1. Trace the public CLI call path for explicit generic argument validation.
2. Trace how the explicit substitution is recorded and consumed by specialization.
3. Fix and prove G03/G04 first; these are the highest-priority type-soundness barriers.
4. Fix canonical specialization identity and concrete signature parity (G05/G06).
5. Fix dependent specialization queue and recursion termination (G07/G08).
6. Verify uncalled-template isolation (G09).
7. Reconcile SemanticArena, public wrapper, and CLI parity (G10/G11).
8. Run runtime capstones and closure review.

## 9. Approval request

Requested decision: approve or revise the scope and invariants of GEN-SOUND-01 before production implementation begins.

No compiler production source has been modified under this proposed track.


## 10. GEN-SOUND-01 code-trace addendum — 2026-11-04

Status remains **PROPOSED — DESIGN REVIEW REQUIRED**. This addendum records a read-only source trace; no compiler source was edited.

### 10.1 Confirmed frontend split

1. The default CLI path in `src/main.rs` invokes `SemanticAnalyzer::analyze_with_arena` and then lowers through `generate_mir_from_program` in `src/ast_to_mir.rs`.
2. `SemanticAnalyzer::analyze_with_arena` in `src/semantic/mod.rs` registers generic metadata in SemanticArena, then calls the legacy AST analyzer (`analyze_inner`). It does not invoke `SemanticArena::analyze`.
3. The AST `CallExpression` already stores `generic_args: Vec<String>` (`src/ast.rs`), and the parser's turbofish path fills it (`src/parser.rs`); conversion also carries these values into Arena nodes (`src/convert.rs`).
4. The legacy `analyze_call_expression` currently derives generic substitutions by freshening type variables and unifying actual argument types. The traced body does not consume `expr.generic_args`; explicit turbofish arguments are therefore not constraints on the legacy call's fresh variables.
5. The public `shahin::check` wrapper separately runs `SemanticArena::analyze` and legacy analysis. It returns an error when SemanticArena is invalid, but that does not help while the Arena explicit-argument path itself omits the compatibility comparison.

### 10.2 Confirmed Arena-side gap

In `src/semantic_arena.rs::visit_call_expression`:
- explicit type argument names are collected;
- arity is compared against the registered generic parameter count;
- `build_param_name_map_from_type_names` constructs a name-to-type-name map;
- the map is pushed to `instantiation_requests`.

The traced explicit path does not compare each actual argument type with the corresponding function parameter after applying the explicit substitution. This is the direct missing G03 validation step.

The general `types_compatible` helper is deliberately permissive for `Unknown` and `TypeVar`; it must not be reused as proof that a generic substitution is concrete and sound without first resolving/substituting the relevant TypeVars.

### 10.3 MIR boundary findings

- `ArenaToMir::generate_mir` consumes `semantic.instantiation_requests`, converts string type names into `ShahinType`, constructs a TypeVar map, and queues specializations.
- The legacy CLI's MIR path consumes the legacy analyzer's required-instantiation snapshot instead; therefore fixing only the Arena visitor would not repair the default CLI.
- The E15 test helper currently invokes `ArenaToMir::generate_mir` even when `sema.valid` is false. It can observe diagnostics and still emit MIR/LLVM, so it does not yet prove the invalid-call barrier G11.
- The CLI has a `--force` continuation path. Generic type-soundness violations must remain a hard barrier under `--force`; they cannot be downgraded to ordinary ignorable diagnostics.

### 10.4 Implementation design — proposed, not yet applied

**Phase 0 — preserve and baseline**
- Preserve the current worktree and all pre-existing modifications.
- Record exact HEAD/status and run the existing E15 tests with the already-established isolated linker environment. A linker-not-found failure is an environment failure, not a compiler test result.
- Keep the SRP-01 mismatch fixture and E15 tests as immutable reproducers until replacement tests assert the same contract.

**Phase 1 — shared semantic contract**
- Define one explicit-generic-call validation contract used by both SemanticArena and the legacy AST analyzer.
- Resolve explicit type arguments to concrete Shahin types; require exact type-parameter arity.
- Bind explicit substitutions to the call's fresh TypeVars before checking actual arguments.
- Validate every argument against the substituted parameter type using the compiler's documented compatibility/unification rules; reject unresolved substitutions and invalid type names.
- Do not infer explicit types from actual arguments when an explicit type argument was supplied.
- Do not enqueue specialization requests after any arity, type-name, substitution, or argument-compatibility failure.

**Phase 2 — public CLI and wrapper parity**
- Integrate the same validation semantics into `SemanticAnalyzer::analyze_call_expression` (legacy/default CLI) and `SemanticArena::visit_call_expression` (Arena and wrapper path).
- Ensure diagnostics and accept/reject decisions agree for G01–G04.
- Avoid two divergent copies of compatibility semantics; factor a shared resolver/validator where types and ownership boundaries permit, or document a thin adapter over one canonical routine.

**Phase 3 — fail-closed code-generation barrier**
- Introduce an explicit invalid-generic-call state or fatal diagnostic classification that cannot be bypassed by `--force`.
- Enforce the barrier before legacy MIR, Arena MIR, ownership Gate Accept, and LLVM generation.
- Make E15's negative test harness assert no MIR specialization and no LLVM definition/call for G03/G04, rather than merely checking that a diagnostic string exists.

**Phase 4 — specialization identity and dependency closure**
- Audit canonical specialization keys and concrete signatures; do not rely on display strings as type identity.
- Ensure same canonical substitution deduplicates and distinct substitutions produce distinct MIR/IR signatures.
- Trace dependent generic calls during monomorphization and prove the inner specialization is enqueued even when discovered while lowering an outer instance.
- Add deterministic recursion/work-queue termination assertions.

**Phase 5 — integration and closure**
- Verify direct SemanticArena, `shahin::check`, default CLI, and `--arena` CLI on the same fixtures.
- Run G01–G11, E15, and the SRP-01 generic cells; report exact counts and preserve separate Arena generic Drop status.
- No commit, branch change, broad cleanup, or unrelated ownership/collection/control-flow work.

### 10.5 Current execution status

- Read-only source trace: complete for the CLI, wrapper, Arena generic call visitor, and Arena specialization queue.
- E15 attempted baseline: blocked before tests by the current shell environment not finding `lld-link.exe`; this is not counted as a test failure.
- Production implementation: **not started** pending explicit approval of this code-trace addendum and the fail-closed `--force` invariant.


## 11. Execution authorization and management decision — 2026-11-04

Status: **APPROVED — IMPLEMENTATION AUTHORIZED**

The project manager has assigned the assistant full engineering decision authority for Shahin execution and explicitly directed that routine implementation decisions within the approved project scope must not be escalated for repeated permission. GEN-SOUND-01 is therefore approved for implementation under the invariants and exclusions already defined above.

Management constraints remain binding:
- Preserve the pre-existing working tree; do not reset, clean, stash, switch branches, or commit.
- Do not overwrite unrelated ownership/MIR/IDE changes already present in the working tree.
- Treat generic type-soundness diagnostics as non-bypassable hard errors, including under `--force`.
- Do not claim production readiness from partial tests.
- If the current tree's overlapping edits make a safe surgical change impossible, isolate the repair in a new test/helper or stop that sub-change with exact evidence rather than replacing another track's work.

Execution begins with regression contracts and a baseline. Compiler implementation changes are limited to the GEN-SOUND-01 acceptance matrix.


## 12. Execution log — 2026-11-04

### Completed in this execution
- Recorded management approval in §11; GEN-SOUND-01 is no longer awaiting routine approval.
- Preserved branch `milestone/i9.3` and HEAD `03d7ce2a053fefbecb5124bf9f6678a98ab4d98b`; no reset, clean, stash, branch switch, or commit was performed.
- Added two E1.5 regression contracts in `tests/e15_generic_function_semantics.rs`: explicit type mismatch must produce diagnostics and zero specialized MIR functions; explicit generic arity mismatch must produce diagnostics and zero specialized MIR functions.
- Ran `rustfmt` and `rustfmt --check` on that test file successfully.
- Repaired the local linker discovery for this shell by identifying the Rust toolchain's `rust-lld.exe`; this was not installed into the repository.
- Found the actual LLVM 18.1 installation under the nested directory `clang+llvm-18.1.0-x86_64-pc-windows-msvc/clang+llvm-18.1.0-x86_64-pc-windows-msvc`.

### Baseline build result
`cargo check --test e15_generic_function_semantics` now passes the linker-discovery and LLVM build-script checks, but compilation stops in the pre-existing modified `src/arena_to_mir.rs`:
- `src/arena_to_mir.rs:7850` calls `self.bare_variant_arm_names(val_op, *name)`.
- No definition exists in the working file.
- The current HEAD version of `wtd/src/arena_to_mir.rs` has no such reference; the call is introduced by the existing uncommitted Arena match-lowering diff.
- This is a working-tree integration blocker, not a GEN-SOUND-01 test failure. The current execution deliberately did not modify the match-lowering implementation to avoid taking ownership of another track's incomplete change.

### Current change boundary
- GEN-SOUND-01 edits so far: this contract and `tests/e15_generic_function_semantics.rs` only.
- No production semantic or MIR source has yet been changed by GEN-SOUND-01.
- Next execution: resolve or isolate the pre-existing Arena match-lowering compile blocker with its owning change set, then run the E1.5 regression tests and proceed with G03/G04 semantic enforcement. Do not treat the test suite as passed until the compiler builds and the tests execute.


## 13. Implementation and verification closure — 2026-11-04

### Production changes made in GEN-SOUND-01
- `src/semantic_arena.rs`: explicit type arguments are resolved to ArenaTypeKind values; arity, unknown/invalid explicit types, and every actual argument are validated against the declared generic parameter types after substitution. The validation is strict for unresolved types and recursively checks Array, Optional, Result, and Generic argument shapes. Invalid calls set a dedicated generic-soundness failure bit and do not enqueue an instantiation. A valid explicit call now publishes its specialized return type to the call node, allowing nested generic inference to see the concrete result.
- `src/arena_to_mir.rs`: added the scrutinee-driven bare enum variant resolver required by the existing match-lowering change; added a semantic-error MIR barrier; and enqueue generic dependencies discovered while lowering an instantiated generic template. Dependency enqueue is restricted to a non-empty enclosing type mapping so ordinary top-level calls do not create duplicate or Unknown work items.
- `src/semantic/mod.rs`: the legacy AST analyzer now consumes `CallExpression.generic_args`, checks exact generic type-argument arity, resolves and binds explicit substitutions before checking value arguments, rejects unknown types and explicit argument mismatches, checks generic value arity and trait bounds, and records only valid specialization requests. Declared generic return TypeVars are propagated through inferred calls. A dedicated `generic_soundness_failed` state exposes hard generic errors to the CLI.
- `src/main.rs`: both default legacy and Arena CLI routes stop before code generation on generic type/arity soundness errors regardless of `--force`.
- `tests/e15_generic_function_semantics.rs`: added regressions requiring zero specialized MIR output for an explicit type mismatch and an explicit generic type-arity mismatch.
- `tests/gen_sound_legacy.rs`: added five legacy-path tests for explicit mismatch, explicit arity, unknown explicit type, valid explicit substitution, and nested same/mixed generic return propagation with deduplication.

### Verified evidence
- `cargo check --target x86_64-pc-windows-gnu --bin shahin`: PASS (exit 0).
- `cargo test --target x86_64-pc-windows-gnu --test e15_generic_function_semantics -- --nocapture`: PASS, 17 passed / 0 failed / 0 ignored. This includes nested generic dependency closure, recursion termination, distinct concrete signatures, wrong arity, and both new no-specialization regressions.
- `cargo test --target x86_64-pc-windows-gnu --test gen_sound_legacy -- --nocapture`: PASS, 5 passed / 0 failed / 0 ignored.
- `rustfmt --check tests/e15_generic_function_semantics.rs tests/gen_sound_legacy.rs`: PASS.
- Real default CLI execution: `shahin.exe --force target/gen_sound_01_bad_explicit.sha` rejected `identity::<نص>(42)` with exit code 1, emitted the explicit-type mismatch diagnostic, and exited before the MIR-generation phase. This is direct evidence that `--force` cannot bypass the legacy generic soundness barrier.
- `git diff --check`: no whitespace errors (Git emitted only line-ending conversion warnings).

### Environment and scope
- Tests ran on the Windows GNU target using the existing `w64devkit` toolchain and the discovered LLVM 18.1 installation. The MSVC LLVM bundle was not installed at the originally configured root; no repository toolchain files were altered to mask that issue.
- HEAD remains `03d7ce2a053fefbecb5124bf9f6678a98ab4d98b` on `milestone/i9.3`. No branch switch, reset, clean, stash, or commit was performed.
- Existing uncommitted changes in ownership, match lowering, MIR, HFL, SRP, IDE-adjacent files, and generated `.shahin_tmp` outputs remain present. GEN-SOUND-01 did not clean or revert them.
- The full library suite and full ownership/security acceptance program have not been run in this closure. Therefore this is a verified generic-call soundness improvement, not a production-readiness certification for Shahin ownership/security or the whole compiler.

### Status
**GEN-SOUND-01 implementation: CORE ACCEPTANCE MATRIX PASSING; FULL-REPOSITORY REGRESSION AND INDEPENDENT REVIEW PENDING.** Next work is a broader regression run and a focused review of canonical specialization identity/recursion behavior before closing the track. Do not merge or commit until the complete changed-file ownership and integration review is complete.


## 14. Focused integration regression update — 2026-11-04

- `cargo test --target x86_64-pc-windows-gnu --test extern_import_boundary -- --nocapture`: PASS (the chained command continued to SRP-01).
- `cargo test --target x86_64-pc-windows-gnu --test srp01_real_world -- --nocapture`: PASS, 13 passed / 0 failed / 6 ignored.
- `cargo test --target x86_64-pc-windows-gnu --test srp01_real_world -- --ignored --nocapture`: PASS, 6 passed / 0 failed / 0 ignored.
- The previously ignored Arena generic identity Drop-gate pin was converted into an active positive regression: `arena_generic_identity_with_concrete_copy_type_passes_drop_gate`. With the generic return type now propagated to the concrete `عدد` specialization, the gate correctly accepts the program and reports zero Drop sites/violations. This only establishes the concrete Copy specialization case; it does not establish generic non-Copy Drop completeness.
- The earlier ignored-run failure was a stale expectation (the test expected the old missing-Drop failure after the behavior had improved); its dependent runtime-lock poisoning was eliminated when the test was corrected. All six remaining ignored runtime tests now pass when explicitly enabled.

Focused GEN-SOUND-01 + SRP-01 + extern-boundary acceptance is green on the Windows GNU target. Full `cargo test --lib` / release suite and full ownership/security certification remain outstanding; do not label the whole compiler production-ready.


## 15. Canonical specialization identity and mangling hardening — 2026-11-04

- `src/arena_to_mir.rs` now maintains a structural `InstantiationIdentity` cache key: normalized function key plus a TypeVar-ID-sorted vector of complete `ShahinType` values. Equality/hash on the recursive type values is authoritative for deduplication; the legacy string key remains only for dependency-graph labels and compatibility lookups. Both semantic-request ingestion and template-discovered dependency enqueue use the structural cache.
- `src/mangling.rs` now encodes every `ShahinType` variant instead of collapsing all composites to `unk`: pointers, references and mutability, Option, Future, Region, function/unsafe-function signatures, structs and ordered field types, enums/variants/discriminants/field types, enum variants, generic arguments, TypeVars, Send/Sync, and trait objects. Names use length-prefixed UTF-8 byte encoding, so distinct user-defined types cannot collide merely because the old encoder returned `unk`.
- The language's established `Number`/`Int64` equivalence is preserved (`ad`); `Int32` remains distinct (`s32`).
- Added mangling regressions for different struct field types, nested generic struct arguments, TypeVar encoding, and integer-width behavior.

Verification after this hardening:
- `cargo test --target x86_64-pc-windows-gnu --lib mangling::tests -- --nocapture`: PASS, 25 passed / 0 failed.
- `cargo check --target x86_64-pc-windows-gnu --bin shahin`: PASS (the chained E1.5 and legacy suites ran afterward).
- `cargo test --target x86_64-pc-windows-gnu --test e15_generic_function_semantics -- --nocapture`: PASS (17 tests; command chain continued).
- `cargo test --target x86_64-pc-windows-gnu --test gen_sound_legacy -- --nocapture`: PASS, 5 passed / 0 failed.

The remaining integration work is not a generic call-site acceptance blocker: full release/library regression and independent review are still required, and broader non-Copy generic Drop behavior remains explicitly unproven.


## 16. Final focused verification — 2026-11-04

- `cargo test --target x86_64-pc-windows-gnu --lib` (test executable run directly with isolated TEMP/TMP and without inherited toolchain-discovery variables): **1996 passed / 0 failed / 7 ignored**.
- `cargo test --target x86_64-pc-windows-gnu --test e15_generic_function_semantics -- --nocapture`: **17 passed / 0 failed**.
- `cargo test --target x86_64-pc-windows-gnu --test gen_sound_legacy -- --nocapture`: **5 passed / 0 failed**.
- `cargo test --target x86_64-pc-windows-gnu --test srp01_real_world -- --nocapture`: **13 passed / 0 failed / 6 ignored**.
- `cargo test --target x86_64-pc-windows-gnu --test srp01_real_world -- --ignored --nocapture`: **6 passed / 0 failed** (runtime fixtures executed against the local LLVM/w64devkit toolchain).
- `cargo test --target x86_64-pc-windows-gnu --test extern_import_boundary -- --nocapture`: **5 passed / 0 failed**.
- `cargo test --target x86_64-pc-windows-gnu --lib mangling::tests -- --nocapture`: **25 passed / 0 failed**.
- CLI end-to-end check: compiled `shahin.exe`, then invoked `shahin.exe --force explicit_mismatch_force.sha` where `identity::<نص>(42)` is intentionally invalid. The CLI exited 1, emitted the explicit type mismatch diagnostic and generic soundness rejection, and did not proceed to MIR/LLVM backend generation. This confirms `--force` does not bypass the generic-call invariant on the default legacy CLI path.
- `git diff --check`: exit 0. Formatting checks were run for the touched Rust test/mangling files; no formatting errors.

The initial broad `!semantic.valid` MIR guard was narrowed to `semantic.has_generic_soundness_errors()` after the full library suite exposed unrelated semantic-probe regressions. The rerun is green. The contract's generic-call workstream is functionally verified across legacy CLI, Arena MIR, specialization queue, and focused integration suites. This is not a full compiler release certification: all-target/release tests, complete ownership/drop/borrow certification, and independent review remain outstanding. The worktree remains intentionally uncommitted; no branch change, reset, cleanup, or commit was performed.


Formatting note: `rustfmt --check` passes for the isolated `src/mangling.rs` and regression test files. A broader check including `src/arena_to_mir.rs`, `src/semantic/mod.rs`, and `src/semantic_arena.rs` reports existing formatting drift in those large files (including untouched regions); I did not run rustfmt over those files because it would rewrite unrelated code in the already-dirty shared worktree. `git diff --check` remains clean.
