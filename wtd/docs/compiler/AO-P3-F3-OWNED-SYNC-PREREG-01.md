# AO-P3-F3-OWNED-SYNC-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before any production code change for this slice, before
adding the F3 controls and mutation manifest).
**Slice:** P3 / F3 — ownership-based data-race-free synchronization: an
ownership-token mutable cell whose value is reachable only through an
exclusive owned guard token.
**Date:** 2026-12-26.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements against the existing
`target\debug\shahin.exe` (and the current tree at HEAD `370b7ae2`) before any
production-code change for this slice. Both routes (Legacy default and Arena
`--arena`) were measured.

### Baseline defects (pre-fix)

- **G1 — ownership guarded cell builtins do not exist:** the program
  ```text
  دالة رئيسية() -> عدد {
      متغير خ: عدد = خلية_ملكية_جديدة(5)
      رجع 0
  }
  ```
  fails to compile on both routes (exit 1, no `output.exe`). Legacy reports
  `[errorE30010] توقيع الملكية مفقود للدالة 'خليه_ملكيه_جديده': لا يوجد توقيع مسجَّل بهذا الاسم`;
  Arena reports `متغير غير معرّف: خليه_ملكيه_جديده (السطر 2، العمود 29)`.
  No `shahin_owned_cell_*` runtime symbol exists in `src/qamar/runtime.c`.
- **G2 — no ownership-guarded cell surface / no exclusive guard token:** the
  existing P3/F3 exploratory primitives (`قفل_عدد_*`, `قناة_عدد_*`) are raw
  `مؤشر` handles with manual discipline and no owner/guard token; raw memory
  can be mutated through `مؤشر_من` without any guard. There is no runtime API
  where every value read/write requires an exclusive owned guard token that
  is fail-closed after unlock/stale generation.
- **Measured working baseline:** loops, `إذا`/`وإلا`, `وقت_نوم`, existing
  mutex/channel, and F2 `خيط_شغّل`/`خيط_انتظر` compile and run on both routes.
- **Measured pre-existing route constraint (not introduced by F3):** a worker
  closure that calls a top-level helper function
  (`|ص: عدد| { اطبع_عدد(مساعدة(ص)) }`) works on Legacy (prints `42`) but is
  rejected by Arena's `خيط_شغّل` capture check as a captured identifier.
  F3 does not change that contract; F3 controls use straight-line worker
  closures with local variables and builtin calls only (no helper calls, no
  `إذا`/`بينما` inside the worker closure).

## 1. Contract (frozen)

### 1.1 Builtin surface and result values

Nine compiler builtins are added on both routes; every parameter and return
type is `عدد`, and every parameter ownership entry is `Copy` (tokens are
numeric opaque identities copied into workers; exclusivity is enforced by
runtime guard/generation ownership, not by a linear type):

- `خلية_ملكية_جديدة(قيمة: عدد) -> عدد`
  - allocates one owned mutable cell holding `قيمة`;
  - returns a positive opaque cell token on success, or `0` on failure
    (table exhaustion).
- `خلية_ملكية_اقفل(مقبض: عدد) -> عدد`
  - blocking exclusive guard acquisition on the active cell identified by
    `مقبض`;
  - returns a positive opaque guard token when the guard is owned, or `0`
    if `مقبض` is invalid/stale/released (including when a waiting call
    observes the cell released).
- `خلية_ملكية_اقفل_محاولة(مقبض: عدد) -> عدد`
  - non-blocking exclusive guard attempt; returns a positive guard token if
    the cell is valid and currently unlocked, otherwise `0` (invalid, stale,
    or busy).
- `خلية_ملكية_اقرأ(حارس: عدد) -> عدد`
  - returns the stored value if `حارس` is a valid active guard for its
    cell; otherwise returns `0` (fail-closed).
- `خلية_ملكية_اكتب(حارس: عدد, قيمة: عدد) -> عدد`
  - stores `قيمة` and returns `1` if `حارس` is a valid active guard;
    otherwise changes nothing and returns `0`.
- `خلية_ملكية_أضف(حارس: عدد, دلتا: عدد) -> عدد`
  - adds `دلتا` to the stored value atomically under the guard's exclusive
    ownership and returns `1` if `حارس` is valid; otherwise returns `0`.
- `خلية_ملكية_افتح(حارس: عدد) -> عدد`
  - releases guard ownership: returns `1` and invalidates the guard token
    and unlocks its cell if `حارس` is valid; returns `0` for invalid, stale,
    or already-opened guard tokens.
- `خلية_ملكية_حرر(مقبض: عدد) -> عدد`
  - releases cell ownership: returns `1` and invalidates the cell token if
    the cell is active and currently unlocked; returns `0` if invalid/stale
    or if a guard is still outstanding (a locked cell cannot be released).
- `خلية_ملكية_صالحة(مقبض: عدد) -> عدد`
  - returns `1` if `مقبض` is an active cell token, else `0`.

Call arity is exact for each builtin (1 for new/lock/try-lock/read/unlock/
release/valid; 2 for write/add). Wrong arity or non-numeric arguments are
rejected fail-closed by semantic analysis on both routes (non-zero exit, no
executable).

### 1.2 Ownership tokens and data-race freedom

- **Cell table:** bounded fixed table of 1024 slots. Each slot has an active
  flag, a monotonic nonzero generation, a stored `int64_t value`, and a
  `locked` flag. A cell token is an opaque positive integer derived from the
  slot index and generation; stale, zero, negative, malformed, freed, or
  reused-slot tokens fail closed.
- **Guard table:** bounded fixed table of 1024 slots with active flag and
  monotonic nonzero generation. A guard token is an opaque positive integer
  derived from the guard slot index and generation and is bound to the cell
  slot index and cell generation it was acquired for. Acquiring a guard on a
  cell sets `locked`; only one active guard can exist per cell. Unlocking
  invalidates the guard slot generation/token and clears `locked`. Stale or
  already-opened guard tokens fail closed.
- **Exclusive ownership discipline:** there is no builtin in this surface
  that reads or mutates a cell value without a valid guard; `اكتب`/`أضف`
  require the guard token; `اقرأ` requires the guard token. A cell cannot be
  released while locked, and a guard cannot be used after it is opened or
  after its cell is released. This makes the guarded cell surface
  data-race-free: every access is serialized by the guard ownership and
  every generation/stale violation is rejected fail-closed.
- **Serialization:** one runtime synchronization lock (Windows `SRWLOCK`
  exclusive / POSIX `pthread_mutex_t`, like the existing net/thread tables)
  protects cell and guard tables plus cell values for the duration of each
  operation. The blocking `اقفل` waits without holding the runtime lock
  (yield/retry loop), re-checking token validity on every iteration so a
  released/waited cell fails closed.
- **No raw pointer exposure:** the new surface never accepts or returns a
  `مؤشر`; handles are numeric tokens validated on every call. Existing
  `قفل_عدد_*`, `قناة_عدد_*`, `مؤشر_*`, TCP, and F2 thread surfaces remain
  unchanged.

### 1.3 Runtime symbols, mapping, and LLVM IR

- `src/ast_to_mir.rs::builtin_runtime_name_exact` maps the exact folded names
  to `shahin_owned_cell_new`, `shahin_owned_cell_lock`,
  `shahin_owned_cell_try_lock`, `shahin_owned_cell_read`,
  `shahin_owned_cell_write`, `shahin_owned_cell_add`,
  `shahin_owned_cell_unlock`, `shahin_owned_cell_release`,
  `shahin_owned_cell_valid`.
- `src/qamar/runtime.c` defines the matching C functions with `int64_t`
  signatures:
  `int64_t shahin_owned_cell_new(int64_t)`,
  `shahin_owned_cell_lock(int64_t)`,
  `shahin_owned_cell_try_lock(int64_t)`,
  `shahin_owned_cell_read(int64_t)`,
  `shahin_owned_cell_write(int64_t, int64_t)`,
  `shahin_owned_cell_add(int64_t, int64_t)`,
  `shahin_owned_cell_unlock(int64_t)`,
  `shahin_owned_cell_release(int64_t)`,
  `shahin_owned_cell_valid(int64_t)`.
- `src/mir_to_ir.rs` emits the matching LLVM declarations when referenced:
  `declare i64 @shahin_owned_cell_new(i64)`,
  `declare i64 @shahin_owned_cell_lock(i64)`,
  `declare i64 @shahin_owned_cell_try_lock(i64)`,
  `declare i64 @shahin_owned_cell_read(i64)`,
  `declare i64 @shahin_owned_cell_write(i64, i64)`,
  `declare i64 @shahin_owned_cell_add(i64, i64)`,
  `declare i64 @shahin_owned_cell_unlock(i64)`,
  `declare i64 @shahin_owned_cell_release(i64)`,
  `declare i64 @shahin_owned_cell_valid(i64)`.
- All arguments/returns are LLVM `i64`; no pointer/global-string arguments
  are used for the cell API.

### 1.4 Registry / semantic wiring

- `src/builtin_registry.rs` registers all nine names in
  `builtin_ownership_signatures` with `ParamOwnership::Copy` parameters and
  in `builtin_return_type_name` as `"number"`, and includes the names in the
  exact-arity list (`POST_B31_EXACT_ARITY_NAMES`) so both routes enforce
  exact arity from the single registry.
- No parser syntax is added; all names are normal builtin identifiers with
  existing `lexer_fold_name` behavior.

## 2. Planned controls (frozen; ≥10; Legacy + Arena; debug + release)

The dedicated control file will be `tests/p3_f3_owned_sync_controls.rs`.
Every control runs its program on both routes (default Legacy and `--arena`)
and is executed in both debug and release cargo profiles. Compile-and-run
controls invoke the built `shahin` binary in a unique temp directory, check
exit status/stdout/stderr and the generated IR where relevant, and execute the
produced `output.exe`.

1. `p3_f3_owned_cell_lifecycle_both_routes` — new cell with `10`, lock/read
   `10`, add `5` (read `15`), write `42` (read `42`), unlock `1`, second
   unlock `0`, stale guard write/read `0`; release while locked returns `0`,
   unlock then release returns `1`, second release `0`, stale cell lock `0`.
2. `p3_f3_owned_cell_invalid_tokens_both_routes` — zero/negative/unknown/
   malformed tokens for lock/try-lock/read/write/add/unlock/release/valid all
   return `0` with no crash on both routes.
3. `p3_f3_owned_cell_stale_guard_race_both_routes` — after a guard is opened,
   eight concurrent workers race `افتح`/`اكتب` on the same stale guard token;
   exactly one open succeeds (`1`) and all stale writes/reads are rejected
   (`0`), value unchanged; no UAF/crash.
4. `p3_f3_owned_cell_guard_exclusivity_both_routes` — eight concurrent
   workers race non-blocking `اقفل_محاولة` on one cell and then open their
   obtained guard straight-line; exactly one worker obtains a guard (its
   open returns `1`), the seven losers print `0`; afterwards the cell is
   unlocked and usable; also same-thread double try-lock returns `0`.
5. `p3_f3_owned_cell_positive_guarded_add_both_routes` — eight real threads
   each block-acquire the cell guard, call `أضف(حارس, 25000)`, and open the
   guard; all joins return `0`, all statuses `1`, and the final value read
   under a fresh guard is exactly `200000` (race-free exact sum).
6. `p3_f3_owned_cell_positive_guarded_read_write_both_routes` — eight real
   threads each block-acquire the guard, read the cell, write `read + 25000`,
   and open the guard; all joins `0`, all statuses `1`, final value exactly
   `200000` (read-modify-write under exclusive guard ownership).
7. `p3_f3_owned_cell_release_race_both_routes` — eight concurrent workers
   race `ملكية_خلية_حرر` on the same unlocked cell token; exactly one release
   returns `1` and seven return `0`; afterwards valid/read/lock/release all
   fail closed (`0`) without crash/UAF.
8. `p3_f3_owned_cell_generation_reuse_both_routes` — sequential create/release
   loop 200 cells; each release succeeds; old token from an earlier slot is
   rejected after reuse; tokens of a new cell differ; stale old guard/token
   operations return `0`; no leak-induced failure.
9. `p3_f3_owned_cell_table_exhaustion_bounded_both_routes` — allocate cells
   until exhaustion: exactly `1024` positive tokens are produced, the next
   `خلية_ملكية_جديدة` returns `0`; releasing one previously captured cell
   then allows one new allocation, which again returns `0` on the next
   attempt; both routes.
10. `p3_f3_owned_cell_ir_and_runtime_contract_both_routes` — compile-only IR
    assertions on both routes: exact declarations for all nine
    `shahin_owned_cell_*` symbols with `i64` signatures, call sites with only
    `i64` operands, and no string-global arguments for cell calls.
11. `p3_f3_owned_cell_invalid_call_shapes_both_routes` — table of wrong arity
    (missing/extra arguments for new/lock/read/write/add/unlock/release) and
    non-numeric arguments (`نص`) for the cell builtins; every case fails
    semantic analysis on both routes (non-zero exit, no `output.exe`).
12. `p3_f3_existing_sync_net_thread_surface_unaffected_both_routes` — existing
    mutex, bounded channel, `خيط_اختبار_تزامن`, F2 spawn/join, and loopback
    TCP round-trip still compile and produce expected outputs on both routes
    after the F3 changes; plus a basic owned-cell value check.

## 3. Planned mutation gate (frozen; ≥3; all killed + byte-identical restore)

Catalog will be added under
`tools/mutations/p3-f3-owned-sync-2026-12-26.json`; each mutation is one
exact `find`→`replace` pair in one production file, killed by named F3
controls, and restored byte-identically (SHA-256 before == after). Planned
mutations:

1. `p3f3-release-keeps-cell-active` — `src/qamar/runtime.c`: cell release
   does not clear the active flag (cell stays valid/unfreed); kills controls
   1/7/8 (second release/stale access would succeed).
2. `p3f3-unlock-keeps-guard-active` — `src/qamar/runtime.c`: guard unlock
   does not invalidate the guard slot; kills control 1/3 (stale guard remains
   usable and double unlock succeeds).
3. `p3f3-try-lock-ignores-busy` — `src/qamar/runtime.c`: non-blocking guard
   acquisition ignores the cell locked flag and grants a second concurrent
   guard; kills control 4 (more than one worker obtains a guard).
4. `p3f3-add-uses-assign` — `src/qamar/runtime.c`: guarded add assigns
   `value = delta` instead of adding; kills control 5/6 (final value not
   `200000`).
5. `p3f3-release-allows-locked-cell` — `src/qamar/runtime.c`: cell release
   ignores the outstanding guard/locked flag; kills control 1 (release while
   locked returns `1` instead of `0`).
6. `p3f3-runtime-name-map-dropped` — `src/ast_to_mir.rs`: remove the
   `خلية_ملكية_جديدة` runtime-name mapping; kills control 1 (compile/link
   fails closed instead of producing the working cell).

## 4. Full-chain and closure rules

- After the F3 controls pass in debug and release and the mutation gate is
  killed/restored, run the complete debug and release test chains with no
  concurrent cargo; judge from `test result:` lines and record counts,
  failures, and ignored tests exactly. Sensitive tests listed in the S4
  closure (`ao_g2_diag_diff_10_rows`, `m5_diagnostic_surface_baseline`,
  `stdlib_unsupported_boundary`, `stdlib_authority_axis`,
  `ownership_signature_axis`, `e10_collection_contracts`,
  `p2_s1_collections_controls`, `p2_s2_text_controls`,
  `p2_s3_files_os_controls`, `p2_s4_json_pkg_controls`) must remain green
  (the pre-existing `m5_diagnostic_surface_baseline` gap remains declared and
  is not relaxed or hidden).
- Closure documents: `docs/compiler/RESULTS_P3_F3_OWNED_SYNC.md` and
  `MILESTONE_P3_F3.md`, status/plan/TODO updates, then snapshot the tree with
  `diff_count=0`, then commit/push the slice update under explicit
  authorization with explicit paths only.
- No threshold is relaxed for any failure; a measured gap is either fixed or
  recorded as a declared boundary with its measurement.

## 5. Declared boundaries (frozen, measured; not relaxed)

- **Runtime-enforced token ownership only:** F3 adds one ownership-guarded
  runtime cell surface; it does not introduce affine/linear types into the
  language, does not make `عدد` non-Copy, and does not prevent programs from
  creating raw `مؤشر` aliases or data races through the pre-existing raw
  pointer/mutex/channel surface. Those remain manual-discipline exploratory
  surfaces and their behavior is unchanged.
- **No lock-free/atomics/condition primitives:** the guarded cell exposes
  blocking acquire, non-blocking try-acquire, read/write/add under guard, open
  guard, release cell, and validity check. There is no CAS, fetch-add
  without guard, timeout, detach/cancel, fairness/priority, condition
  variable, rwlock, poison-on-panic, or thread-ownership ownership transfer
  primitive.
- **Bounded tables:** 1024 cells and 1024 guard slots; exhaustion returns `0`
  from create/lock; stale/double operations return `0`/`1` exactly as
  specified. Valid tokens are opaque numeric identities; callers may not
  depend on token layout.
- **Blocking acquire behavior:** `اقفل` spin-yields until it owns the guard
  or observes the cell invalid/released; it is not reentrant (blocking on a
  cell already held by the same execution context can wait indefinitely;
  non-blocking `اقفل_محاولة` fails closed with `0`), and no timeout/fairness
  guarantee is claimed.
- **Worker closure shape constraint:** F2's fail-closed worker shape remains
  unchanged; Arena rejects closure bodies that reference top-level helper
  identifiers (measured baseline difference), so F3 controls use straight-line
  worker closures with local variables and builtin calls only.
- **Platform/boundaries:** runtime measured on Windows (`SRWLOCK`/`Sleep(0)`
  branch); POSIX `pthread_mutex_t`/yield branch is implemented but Linux is
  unverified/not measured. Existing `m5_diagnostic_surface_baseline` gap
  (34/8 vs 56/30 from `e60c0afa`) remains open and unchanged. `CAUTION —
  OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains; F3 is not P3/P5 closure.
