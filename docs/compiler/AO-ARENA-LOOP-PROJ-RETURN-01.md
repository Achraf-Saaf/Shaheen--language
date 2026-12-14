# AO-ARENA-LOOP-PROJ-RETURN-01 — Projected owner return through loop scope

Status: **CLOSED FOR THE TESTED FIELD-PROJECTION CASE**; broader projection classes remain open.
Date: 2026-11-03
Branch: `milestone/i9.3`
Base: `9f904cee`

## 1. Finding

The existing test `projected_owner_return_remains_fail_closed` encoded an obsolete expectation. The current implementation already contains a projected-escape plan in `ArenaToMir::siblings_around_escape`, used by both `drop_scope_locals` and `drop_all_active_locals`. On the current compiler, the original loop-return fixture is accepted by both Legacy and Arena with zero drop and double-free violations.

The old test was therefore changed from asserting rejection to asserting the intended safe behavior. No compiler source change was needed in this slice.

## 2. Stronger regression case

The revised test uses a struct with **two owned string fields**:
- `س` is returned from a loop-body local aggregate.
- `ص` is a sibling owner and must be dropped.
- The caller performs 4,000 additional calls to the same allocator-using function before observing the first returned value.

The test requires:
- `[GATE-REPORT] verdict=Accept`
- `drop_violation=0`
- `dblfree_violation=0`
- at least five checked drop sites, pinning the sibling cleanup path
- when the host linker is available, the resulting executable must print exactly `escape` after allocator churn.

## 3. Evidence

Manual local CLI execution, both Legacy and `--arena`:
- Compile exit: 0
- Gate verdict: Accept
- Drop violation: 0
- Double-free violation: 0
- Runtime exit: 0
- Runtime output: `escape`

Observed gate counters for the 4,000-call fixture:
- Legacy: `drop_sites_checked=2`, `dblfree_sites_checked=4`
- Arena: `drop_sites_checked=5`, `dblfree_sites_checked=7`

The generated Arena LLVM IR was inspected: it releases the temporary field-access copy and temporary aggregate fields, releases the non-escaping sibling field, and returns the escaping field pointer. The caller later releases the returned owner after use. The runtime output remained correct after 4,000 allocator-churn calls.

Automated verification:
- `cargo test --test arena_loop_scope_drop --target x86_64-pc-windows-gnu`
- **12 passed / 0 failed / 0 ignored**
- Added `nested_projected_owner_return_remains_fail_closed_on_both_paths`: the current Arena converter rejects a depth-2 field move explicitly, and Legacy rejects it with `OGA-UAM-FALSE-COPY`; neither path emits an executable.

## 4. Scope and exclusions

This closes only the tested single-level struct-field projection through a loop-body return. Nested multi-level projection is currently **unsupported and explicitly rejected** by Arena (depth-2 nested field move) and Legacy (false-copy provenance); the negative regression test pins that fail-closed boundary. It does not prove all projection forms:
- dynamic index or slice projections,
- enum downcasts,
- dereference/reference projections,
- panic/unwind cleanup and all early-exit combinations.

The current planner intentionally returns `None` when it cannot establish a safe sibling plan; those cases must remain fail-closed and receive dedicated tests before acceptance.

A separate CLI discrepancy was observed: `--stop-after mir` was not honored by the Arena path in the direct probe, which continued into LLVM generation. Track this independently; it is not evidence against the drop schedule above.

Overall project status remains: **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**.
