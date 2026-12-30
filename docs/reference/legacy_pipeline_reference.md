# Legacy Pipeline Reference

Status: HISTORICAL REFERENCE — created before the legacy pipeline is removed.

## Purpose

This document records how the legacy (old) compiler pipeline worked, where it was
used, why it is being removed, and what must be true before removal. It is the
archival record for engineers who later work on a codebase that no longer contains
the legacy path. It is intentionally written to be **accurate about capability
gaps**, not flattering.

Last commit containing the full legacy pipeline: **93effd6**
(`I11 Phase 4.4B.1: Restrict InstantiationTarget legacy variants to tests only`).

## What the legacy pipeline is

The legacy pipeline is the original, pre-Arena compilation path. It is the
predecessor of the Arena pipeline (arena AST + `SemanticArena`) and uses:

- `crate::ast` (old AST, owned node tree) and the old `SemanticAnalyzer`.
- `crate::ast_to_mir::generate_mir_from_program` for AST → MIR lowering.
- The shared `crate::mir_to_ir` for MIR → LLVM IR.

The Arena pipeline uses `crate::convert::convert_program` (arena AST),
`SemanticArena` (5-phase analysis), an ownership pass, then
`crate::arena_to_mir::ArenaToMir` for AST → MIR, converging on the same MIR/IR
back-end.

## Where the legacy pipeline is used (as of removal planning)

The legacy pipeline is **not** a side path used only for certification. It is the
current authoritative implementation:

| Use | Location |
|-----|----------|
| Default binary compile path | `src/main.rs` (`use_arena` opt-in via `--arena`; default is legacy) |
| `crate::check` diagnostics | `src/lib.rs` `check()` — legacy `SemanticAnalyzer` is authoritative; arena errors are advisory ("still under development") |
| Cross-pipeline certification | `src/certification.rs` `run_old_pipeline`, `certify_source` |
| Level 7 reproducible check | `certification_engine.rs` `check_reproducible` (old pipeline twice) |
| Most unit/integration tests | exercises legacy AST/semantic/MIR paths |

## How it works (stage flow)

1. `Lexer` → tokens.
2. `Parser` → old AST (`crate::ast`).
3. `normalizer::normalize_program` → normalized AST.
4. `SemanticAnalyzer` → semantic annotations (symbols, types, borrows, NLL).
5. `ast_to_mir::generate_mir_from_program` → MIR, then `mir_validator`.
6. `mir_to_ir::generate_ir_from_mir` → LLVM IR (canonicalized).
7. `clang`/`lld` via `compile_to_exe` → `output.exe`, executed via `run_exe`.

The Arena pipeline replaces steps 2–5 with arena structures and the 5-phase
`SemanticArena`, then converges at step 6.

## Measured capability gap (evidence, 2026-08-06)

Probe `tests/scratch_arena.rs` ran both pipelines in-process on
`compiler/combined_self_host.sha` (512 MB stack threads):

| Pipeline | semantic_valid | llvm_ir | mir_errors | semantic_errors |
|----------|----------------|---------|-----------|-----------------|
| legacy   | true           | none    | 1         | 0               |
| arena    | false          | none    | 1         | **449**         |

Findings:

- The **arena pipeline cannot yet compile the self-host source in-process**:
  449 semantic errors. This is the hard blocker for making Arena the sole path.
- The legacy pipeline passes semantic analysis on the same source but still
  produces no in-process IR (the in-process helper path cannot lower the giant
  file either).
- The **shipped binary** compiles `combined_self_host.sha` successfully and
  deterministically: two independent runs produce a byte-identical `output.exe`
  (SHA-256 `B8164EDC…`, measured twice, ~8 s each). The binary's real flow
  therefore differs from both helper runners, and is the authoritative artifact.

## Known differences vs Arena (from differential certification)

- `certify_source` (E1, Cross-Pipeline Certification) compares old vs arena
  across Parser → Semantic → MIR → LLVM → Runtime on generated programs.
- Differential fuzzing reports divergence on random generated programs; arena
  additionally performs an ownership pass and type propagation that legacy
  predates.
- Legacy supports the older language surface; Arena is the target language
  surface going forward.
- Diagnostic output differs: `crate::check` reports legacy errors first and
  arena errors only as advisory until arena reaches parity.

## Why removal is planned

1. **Single-pipeline simplicity** (project requirement): two coexisting paths
   double the parser/semantic/MIR surface and the certification/audit scope.
2. Legacy is **frozen**: `KNOWN_DEBT.md` and the transitional plan mark old-path
   code as maintenance-only.
3. Level 7 differential certification currently depends on old-vs-arena
   agreement, which cannot hold until arena reaches parity. After removal the
   differential gate becomes the deterministic-bootstrap gate (byte-identical
   self-host artifact across independent runs), which already passes.

## Migration phases

- [x] **Phase 0 — Freeze**: legacy marked deprecated (Compatibility Mode); no new
  features; maintenance-only. (Code comments + this document.)
- [ ] **Phase 1 — Parity**: close arena's 449 semantic-error gap on
  `compiler/combined_self_host.sha` (in-process arena compile must succeed).
- [ ] **Phase 2 — Flip default**: binary defaults to arena; `--legacy` remains an
  escape hatch. `crate::check` reports arena diagnostics authoritatively.
- [ ] **Phase 3 — Arena-only certification**: fast + release + full certification
  cycles pass with arena as the only pipeline.
- [ ] **Phase 4 — Remove**: delete legacy AST/semantic/`ast_to_mir` paths and
  `run_old_pipeline`; this document becomes the archive. Level 7 differential
  gates rely on determinism + cross-platform attestation.

## Certification implications after removal

- `check_llvm` (release): currently requires both old and arena IR; becomes
  arena-only.
- `check_reproducible`: old-pipeline double-run; becomes arena double-run.
- `check_differential` (full): old-vs-arena on random programs; retired (no
  second implementation).
- `check_differential_bootstrap` (full): already binary-artifact determinism —
  unaffected by removal.
- `crate::check` and the default binary path move to arena in Phase 2.

## Related documents

- `compiler/TRANSITIONAL_MIGRATION_PLAN.md` — transitional adapter migration
  (in-code adapters, distinct from the pipeline removal described here).
- `DETERMINISTIC_BUILD_PROOF.md` — determinism guarantees; the
  deterministic-bootstrap gate verifies the build-level claim.
- `compiler/INVARIANTS.md`, `docs/compiler/INVARIANT_REGISTRY.md` — invariants
  that the replacement pipeline must keep satisfying.
