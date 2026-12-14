# Risk Map — Shahin Compiler

> Phase F1.7: Risk assessment for code removal during F1 Legacy Cleanup.
> Each risk item: Probability × Severity = Risk Score (1-25).

---

## Probability Scale

| P | Meaning |
|---|---------|
| 1 | Highly unlikely (theoretical only) |
| 2 | Unlikely (no evidence it could happen) |
| 3 | Possible (has happened before, rare conditions) |
| 4 | Likely (has happened, moderate probability) |
| 5 | Certain (will happen, well-documented) |

## Severity Scale

| S | Meaning |
|---|---------|
| 1 | Negligible (cosmetic, no user impact) |
| 2 | Minor (non-functional impact) |
| 3 | Moderate (compiler produces wrong code or ICE) |
| 4 | Major (critical functionality broken, no workaround) |
| 5 | Catastrophic (data loss, corruption, security) |

Risk Score = P × S (icon key: 🟢 1-4, 🟡 5-9, 🟠 10-14, 🔴 15-25)

---

## Risk 1: Dead Code Reanimation
Removing ostensibly dead code that is actually reached via dynamic dispatch, FFI, or runtime codegen.

| Item | P | S | Score | Mitigation |
|------|---|---|-------|------------|
| LEG-019 (`identifier()`) | 1 | 3 | 3 🟢 | No callers in any pipeline; safe to delete |
| LEG-024 (`track_rvalue_last_uses`) | 1 | 4 | 4 🟢 | Dead field, no readers |
| LEG-031 (`Worker.id`) | 1 | 3 | 3 🟢 | Unused field in dead struct |

**Conclusion:** Low risk. All dead items verified by `dead_code` lint or grep zero-callers.

---

## Risk 2: Icebox Meltdown
Replacing `panic!`/`unwrap!` with structured errors accidentally introduces new bugs or swallows critical errors.

| Item | P | S | Score | Mitigation |
|------|---|---|-------|------------|
| ICE-001 `convert.rs` stmt | 3 | 4 | 12 🟠 | Replace with `internal_error!()` + return; existing behavior (panic) is already zero-information |
| ICE-002 `convert.rs` expr | 3 | 4 | 12 🟠 | Same as ICE-001 |
| ICE-003 `normalizer.rs` stmt | 3 | 4 | 12 🟠 | Same pattern |
| ICE-004 `normalizer.rs` expr | 3 | 4 | 12 🟠 | Same pattern |
| ICE-011-026 block unwraps | 2 | 3 | 6 🟡 | Block IDs are created immediately before unwrap; only fails on catastrophic internal inconsistency |

**Conclusion:** Medium-low risk. The panic-replacement strategy preserves the same fatal behavior but with better diagnostics. Net improvement.

---

## Risk 3: Old Pipeline Removal (E4-Dependent)
Removing `ast_to_mir` (old) and `semantic.rs` before Arena becomes default breaks the compiler.

| Item | P | S | Score | Mitigation |
|------|---|---|-------|------------|
| LEG-001 old `ast_to_mir` | 4 | 5 | 20 🔴 | DO NOT REMOVE until Arena pipeline fully replaces it (E4 milestone). Currently both pipelines run. |
| LEG-003 old `semantic.rs` | 4 | 5 | 20 🔴 | Same as LEG-001. Arena `semantic_arena.rs` must pass all tests first. |

**Conclusion:** Critical risk. These removals are explicitly gated behind E4. DO NOT ATTEMPT during F1.

---

## Risk 4: Encoded File Corruption (F1.1)
Converting 61 Windows-1256 corrupted files back to UTF-8 introduces wrong encodings or data loss.

| Item | P | S | Score | Mitigation |
|------|---|---|-------|------------|
| Bulk re-encoding | 3 | 3 | 9 🟡 | Use `iconv` or Python `codecs` with byte-level comparison. Keep backup branch. |
| Partial re-encode (missing char) | 2 | 4 | 8 🟡 | Validate: each file's non-? bytes must match original. Use git diff. |

**Conclusion:** Medium risk. Mitigated by: (a) backup branch, (b) byte-level validation, (c) git diff review per file.

---

## Risk 5: Removal Without Consensus
Deleting code that another team member or downstream user depends on (forks, vendored copies).

| Item | P | S | Score | Mitigation |
|------|---|---|-------|------------|
| All removals | 1 | 4 | 4 🟢 | Only one developer/maintainer; no forks known. All dependency data captured in LEGACY_REGISTRY.md and DEPENDENCY_GRAPH.md |

**Conclusion:** Low risk. Sole maintainer with full overview.

---

## Risk 6: Test Suite Regression After Cleanup
Removing a legacy component causes tests that were subtly depending on it to fail.

| Item | P | S | Score | Mitigation |
|------|---|---|-------|------------|
| Dead code removal | 1 | 4 | 4 🟢 | Dead-by-definition: no callers → no test coverage |
| ICE replacement | 2 | 3 | 6 🟡 | ICE sites currently panic; replacing with `internal_error!()` preserves the failure mode with better reporting |
| Old pipeline removal | 5 | 5 | 25 🔴 | Gated behind E4. Run full test suite after removal: 689 tests must still pass. |

**Conclusion:** Low risk for T0-T2 removals (dead code + ICE). Critical risk for T5 (old pipeline) — gated behind E4.

---

## Risk 7: Linker / Toolchain Regression
Removing `crt_stub` code or changing build configuration breaks the build.

| Item | P | S | Score | Mitigation |
|------|---|---|-------|------------|
| `round_stub.s` removal | 1 | 5 | 5 🟡 | Keep until LLVM/msvc toolchain is upgraded. Verify first: does `round` exist in newer LLVM? |
| Rustflags changes | 2 | 4 | 8 🟡 | Each rustflag change verified by `cargo check --lib` = 0 warnings |

**Conclusion:** Low-medium risk. Linker stubs are minimal and stable.

---

## Overall Risk Summary

| Risk | Score | Verdict |
|------|-------|---------|
| Dead Code Reanimation | 3-4 🟢 | Go ahead, delete safely |
| Icebox Meltdown | 6-12 🟡🟠 | Proceed with `internal_error!()` pattern |
| Old Pipeline Removal (E4) | 20 🔴 | BLOCKED — do not attempt |
| File Encoding (F1.1) | 8-9 🟡 | Proceed with backup branch |
| Removal Consensus | 4 🟢 | Safe (sole maintainer) |
| Test Regression | 4-6 🟢🟡 | Dead code → safe; ICE → safe; pipeline → blocked |
| Linker Regression | 5-8 🟡 | Verify before removing stubs |

## F1 Go/No-Go Decision

| Activity | Go? | Condition |
|----------|-----|-----------|
| Delete `semantic.rs.bak` | ✅ GO | T0, zero risk |
| Delete dead code (Tier 1) | ✅ GO | 48 items, all verified dead |
| Replace ICE panics (Tier 2) | ✅ GO | 21 sites, clear replacement pattern |
| Remove F1.1 wrapper (Tier 3) | ⚠️ CAUTION | 3 items, verify no test depends on `errors()` |
| Remove experimental fields (Tier 4) | ❌ NO | Keep until Generics feature |
| Remove old pipelines (Tier 5) | ❌ NO | Keep until E4 completed |
