# SH-UNIFICATION-01 — Duplicate Responsibility Register
## Initial audit findings (2026-11-04)

**Purpose:** Identify where more than one implementation or authority currently answers the same compiler question.

| Responsibility | Implementations / channels observed | Evidence | Risk / disposition |
|---|---|---|---|
| Semantic analysis | `SemanticAnalyzer::analyze_inner`; `SemanticArena::analyze` | `semantic/mod.rs:3462-3574`; `semantic_arena.rs:1870-1910` | Two semantic engines. Select one authority only after parity and gap analysis. |
| Default semantic entry | `analyze_with_arena` hybrid wrapper | `semantic/mod.rs:3462-3565` | Name implies Arena canonical path, but actual AST walk is legacy `analyze_inner`. Rename/deprecate only after migration contract. |
| Type/declaration storage | Legacy analyzer state + Arena registries/metadata | `main.rs:2084-2100`, `2151-2177`; `semantic/mod.rs:3467-3550` | Split ownership of semantic facts; define canonical database and adapters. |
| Generic metadata / specialization | Legacy generic analysis + Arena generic registries and ArenaToMir specialization | `semantic/mod.rs:3530-3535`; `arena_to_mir.rs`; `main.rs:1391-1395` | Potentially divergent inference/substitution/specialization behavior; build contract tests. |
| AST-to-MIR lowering | `ast_to_mir::generate_mir_from_program`; `ArenaToMir::generate_mir` | `ast_to_mir.rs:10403`; `arena_to_mir.rs:1730`; `main.rs:2209-2216`; `main.rs:1391-1395` | Two MIR producers are confirmed. This is a primary unification target. |
| Move/borrow fact production | Legacy analyzer + Arena materializers; Arena analyzer native move facts | `main.rs:2195-2201`; `semantic_arena.rs:1885-1890` | Different source facts feed two lowerers; prove fact parity before consolidating. |
| Ownership checking | `OwnershipPass` on Arena AST; legacy semantic ownership diagnostics / MIR ownership gates; LSP Arena OwnershipPass | `main.rs:1326-1358`; `lsp/lint.rs:175-202`; `main.rs:2230-2257` | Need separate ownership authority map; do not assume a shared type map means one checker. |
| NLL / Drop | Shared modules `nll` and `drop_elaboration`, invoked from legacy AstToMir and separately in Arena CLI | `ast_to_mir.rs:1033-1139`; `main.rs:1449-1499` | Same module code may receive different MIR and semantic facts. Verify exact order, idempotence and observable output. |
| Diagnostics | Arena diagnostics + legacy diagnostics + LSP dedupe/adapters | `lib.rs:425-452`; `lsp/lint.rs:120-173` | Different diagnostic sources, precedence and matching heuristics can change acceptance and IDE output. |
| LSP symbols | Arena semantic symbol/type facts + lexical fallback | `lsp/symbols.rs:577-623,680-735` | Not same route as CLI default; keep tooling as adapter to one semantic DB. |
| Backend | Shared MIR/IR/LLVM modules appear downstream of both routes | CLI branch code and module structure | Exact commonality and backend call graph remain to be verified. |

## Comparator limitations

The existing `--compare` harness is useful but not a complete equivalence oracle:
- It runs old and Arena pipelines (`regression_harness.rs:601-604`).
- It compares parser errors, AST/declaration counts, semantic validity/error counts and strings, MIR summary counts, and normalized LLVM IR (`607-816`).
- It does not, in the inspected comparator, compare exact type tables, generic substitutions, per-place move state, borrow regions, NLL endpoints, Drop sites/order, diagnostic spans or all ownership gate records.

**Action:** Extend parity in a separate contract-driven harness. Do not silently treat the existing comparator's green result as ownership certification.

## Immediate architectural decisions

1. Keep `--arena` opt-in until the parity corpus and production call graph are complete.
2. Do not switch default CLI to Arena merely because it has a dedicated analyzer/lowerer.
3. Treat `analyze_with_arena` as a transitional hybrid entry, not as evidence of one unified semantic core.
4. Choose a single semantic/type authority and one MIR producer after measured coverage comparison.
5. Retain Legacy temporarily as a test oracle only after its production callers are migrated.
6. Unify diagnostics around structured codes and spans, not normalized-message heuristics.
7. Do not change or delete ownership/NLL/Drop components until their consumers and data contracts are mapped.

## Audit status and next tasks

**Verified:** duplicated semantic engines, two MIR producers, hybrid default CLI, dual Library check, composite LSP diagnostics, Arena-only symbol route.

**Still open:** full public caller graph; complete ownership-gate path; backend route; IDE runtime linkage; test corpus completeness; quantitative mismatch inventory.

**No code behavior changed. No files deleted. No Git history or index operations performed.**

## Ownership pipeline refinement

The audit confirms one important nuance: `OwnershipForward` is shared by both CLI branches, but the evidence fed to it is produced differently.

- Default CLI: legacy AST-to-MIR runs automatic/escape drops, Drop elaboration, NLL/move/region validation, `borrow_check`, and Drop schedule commit (`ast_to_mir.rs:1017-1118)); outer CLI then calls `OwnershipForward` using canonical facts from `SemanticArena` (`main.rs:2443-2478)).
- Arena CLI: runs `OwnershipPass` before lowering, then `ArenaToMir`, NLL/move validation, shared Drop elaboration and schedule commit, then Arena borrow-conflict validation and `OwnershipForward` (`main.rs:1326-1358,1391-1395,1449-1511,1800-1858)).
- LSP: uses Arena `OwnershipPass` to publish diagnostics (`lsp/lint.rs:175-202)); this is not the same as the full MIR ownership/drop certification route.

Thus the correct target is one canonical ownership sequence and one fact contract. Reusing a gate implementation while feeding it facts from two different compiler routes does not satisfy unification.

## Additional MIR producer consumers

Both lowerers have consumers beyond the CLI:
- Certification invokes both lowerers in `src/certification.rs`.
- Fuzzing invokes both in `src/fuzzer.rs`.
- The regression harness invokes both intentionally to compare snapshots.
- Determinism currently invokes the Legacy lowerer.
- A debug binary invokes the Arena lowerer.

These consumers matter: migration must update certification and fuzzing so they validate the same canonical compiler rather than preserve a permanent second production route. The comparison harness may keep a test-only reference temporarily, but it must not remain a shipped semantic authority.

## Executed evidence: dual authority is observable

Public `shahin::check()` at `src/lib.rs:417-452`:
1. runs `SemanticArena::analyze`;
2. collects Arena diagnostics;
3. separately constructs and runs `SemanticAnalyzer`;
4. returns Legacy errors even if Arena analysis accepted the source.

The source comments call Arena the authority, but the implementation still permits Legacy to veto. Separately, `certification.rs:500-504` calls Legacy the current authoritative implementation. These are conflicting authority descriptions.

Test evidence:
- `e032_differential_parity`: 9/9 tests pass, but its informational catalog reports only 6/10 exact normalized-message agreements; four differences are not fatal to the suite.
- `e3_g4_f02_alias_parity`: 6 passed, 3 failed through public `check()`, including Optional alias and `عدد64` variable/return cases.
- `authority_architecture_guard` passes despite the actual Legacy analyzer still running because it only bans one obsolete exact source pattern.

This proves that the current architecture tests are not strong enough to certify a single authority, and the dual analyzer can change the observable acceptance result.

## Parity infrastructure itself is duplicated and inconsistent

Three distinct mechanisms currently report cross-pipeline parity:
- E032 semantic diagnostics corpus.
- Regression harness for AST/declaration/semantic counts, coarse MIR summaries and LLVM IR.
- Certification stage comparator with shallow MIR and structural-only runtime availability.

They use different criteria and are not wired as one mandatory authority-switch gate. The certification module itself has contradictory comments about whether Legacy is deprecated/reference-only or currently authoritative. This is an architectural governance defect: migration decisions cannot rely on a single consistent evidence contract until one parity authority and report schema are established.
