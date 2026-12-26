# AO-P3-F2-OS-THREADS-NET-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before any production code change for this slice, before
adding the F2 controls and mutation manifest).
**Slice:** P3 / F2 — OS abstraction: real threads and networking backlog,
landing a small HTTP server under concurrent load.
**Date:** 2026-12-26.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements against the existing
`target\debug\shahin.exe` (and the current tree at HEAD `5b9ed5c3`) before any
production-code change for this slice. Both routes (Legacy default and Arena
`--arena`) were measured where applicable.

### Baseline defects (pre-fix)

- **G1 — `خيط_شغّل` is not implemented or registered:** a program containing
  `متغير خ: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص) }, 7)` fails to compile on
  both routes (exit 1, no `output.exe`). Legacy reports
  `[errorE30010] توقيع الملكية مفقود للدالة 'خيط_شغّل': لا يوجد توقيع مسجَّل بهذا الاسم`;
  Arena reports `متغير غير معرّف: خيط_شغّل`. No runtime `shahin_thread_spawn`
  symbol exists in `src/qamar/runtime.c`.
- **G2 — `خيط_انتظر` is not implemented or registered:** a program containing
  `متغير ن: عدد = خيط_انتظر(0)` fails to compile on both routes (exit 1, no
  `output.exe`): Legacy reports `[errorE30010] توقيع الملكية مفقود للدالة 'خيط_انتظر'`,
  Arena reports `متغير غير معرّف: خيط_انتظر`. No runtime `shahin_thread_join`
  symbol exists in `src/qamar/runtime.c`.
- **G3 — listen backlog is hard-coded to 16:** `src/qamar/runtime.c`
  `shahin_tcp_listen` calls `listen(s, 16)`. Measured dynamically on this
  Windows host with a Shahin listener on a free loopback port, sleeping 4 s
  without accepting, while 32 client threads attempted blocking
  `connect()` concurrently: three independent trials all measured
  **16/32 connected, 16/32 refused with WSAECONNREFUSED (10061)**. The
  pending-connection capacity is therefore exactly 16; a 32-connection burst
  fails on half the connections.
- **Measured working baseline:** zero-capture single-parameter closures (`|ص: عدد| { ... }`)
  compile and run on both routes when called directly through a local closure
  binding (`|ص: عدد| { رجع ص + 1 }` returns 8 for argument 7), including
  straight-line local variables and builtin calls. Existing TCP, mutex,
  channel, and `خيط_اختبار_تزامن` surfaces compile and run.
- **Measured existing boundaries (pre-existing, not introduced by F2):**
  Legacy closures with captures fail at MIR capture verification while Arena
  accepts them; Legacy closures containing `إذا`/`بينما` currently report
  `E30001` on closure locals while Arena accepts them. F2 does not silently
  widen or hide these pre-existing route differences; worker closures that
  capture outer locals are rejected fail-closed on both routes by the new
  contract, and F2 controls use straight-line zero-capture worker bodies.

## 1. Contract (frozen)

### 1.1 Builtin surface and result values

Two compiler builtins are added on both routes:

- `خيط_شغّل(دالة_خيط, معامل: عدد) -> عدد`
  - starts one real OS thread that invokes the worker closure with `معامل`;
  - returns a positive opaque thread handle on success, or `0` on failure
    (e.g., thread creation failure);
  - the handle is a number token; the worker is invoked exactly once with
    exactly the supplied numeric argument.
- `خيط_انتظر(مقبض: عدد) -> عدد`
  - blocks until the thread identified by `مقبض` terminates, releases its
    resources, and returns `0` on a successful join;
  - returns `-1` for an invalid, zero, negative, unknown, or already-joined
    handle; a second join of the same handle must return `-1` without
    touching freed memory (fail-closed, no UAF/double join).

The workers are real OS threads: `CreateThread` on `_WIN32`, `pthread_create`
on POSIX, joined with `WaitForSingleObject`/`CloseHandle` or `pthread_join`.
Thread handle state is stored in a bounded table with generation tokens, like
the existing socket handle table, so stale/double joins fail closed.

### 1.2 Accepted worker closure shape (fail-closed)

`خيط_شغّل` accepts only a direct `ClosureLiteral` expression as its first
argument:

```text
خيط_شغّل(|ص| { ... }, معامل)
خيط_شغّل(|ص: عدد| { ... }, معامل)
```

- The closure must have exactly **one** parameter.
- The parameter annotation must be omitted (defaulting to numeric) or exactly
  `عدد`.
- The closure must have **zero captures** (it may not reference enclosing
  locals).
- The second argument must be numeric (`عدد`).
- The closure must be written directly at the call site as a closure literal;
  passing a closure stored in a variable/identifier, a non-closure value, a
  closure with any other arity or a non-`عدد` parameter type, a capturing
  closure (including `نقل` capture), or a non-numeric second argument is
  rejected fail-closed by semantic analysis on both routes (non-zero exit, no
  executable).
- Call arity is exact: exactly 2 arguments for `خيط_شغّل`, exactly 1 for
  `خيط_انتظر`; wrong arity is rejected on both routes.
- Semantic validation and the builtin ownership-signature tables are updated
  together (registry, arity, return type, runtime name mapping) so Legacy and
  Arena agree.
- The worker's return value is ignored by the thread boundary (a worker may
  return `عدد` or void); its parameter receives the supplied numeric argument.

### 1.3 LLVM IR and ABI

- The closure is lowered as a module function (existing closure lowering;
  function symbol `w_closure_N` / Arena `closure_N` sanitized at IR boundary).
- At a `shahin_thread_spawn` call, the first argument is emitted as the
  function pointer of that closure (`i8* @w_closure_N` / equivalent opaque
  pointer), **not** as a string literal global.
- The module emits declarations when referenced:
  `declare i64 @shahin_thread_spawn(i8*, i64)` and
  `declare i64 @shahin_thread_join(i64)`.
- The runtime trampoline calls the worker through the function pointer with
  the stored `int64_t` argument; return values are ignored.
- Existing runtime symbols and call conventions for TCP, mutex, channel, and
  `خيط_اختبار_تزامن` remain unchanged.

### 1.4 TCP listen backlog

- `shahin_tcp_listen` raises its listen backlog from the measured baseline
  `16` to `128`, keeping loopback bind, port validation, `SO_REUSEADDR`, and
  tokenized handle behavior unchanged.
- With the fix, a burst of 32 concurrent pending connections to a listener
  that has not yet accepted must connect **32/32** on both routes (measured
  baseline was 16/32 in three trials), and a small HTTP server must serve 32
  concurrent clients using real worker threads.

### 1.5 Real HTTP server under load (exit gate)

The F2 exit gate is measured on both routes (Legacy and Arena) in both debug
and release: a small Shahin HTTP/1.1 loopback server creates a listener,
accepts 32 connections, starts one `خيط_شغّل` worker per connection, and each
worker performs a request receive, a valid HTTP response send, and socket
close. In parallel, 32 client threads connect concurrently and send
`GET /hello HTTP/1.1`; every client must connect and receive
`HTTP/1.1 200 OK` with body `HELLO`, every worker join must return `0`, and
the server must exit `0` with its completion marker and zero errors. The
server program waits briefly after publishing its port before accepting so
that all 32 pending connects exercise the backlog headroom as well as the
threaded handlers.

## 2. Planned controls (frozen, ≥10; Legacy + Arena; debug + release)

The dedicated control file will be
`tests/p3_f2_os_threads_net_controls.rs`. Every control runs its program on
both routes (default Legacy and `--arena`) and is executed in both debug and
release cargo profiles. Compile-and-run controls invoke the built `shahin`
binary in a unique temp directory, check exit status/stdout/stderr and the
generated IR where relevant, and execute the produced `output.exe`.

1. `p3_f2_thread_spawn_join_executes_worker_both_routes` — spawn one
   zero-capture one-parameter worker with a numeric argument; the worker
   prints a computed value; join returns `0`; the worker output is present and
   the executable exits `0` on both routes; IR contains the spawn/join
   declarations and a function-pointer closure argument.
2. `p3_f2_thread_spawn_join_handle_validation_both_routes` — `خيط_انتظر(0)`,
   `خيط_انتظر(-1)`, an unknown positive handle, and a second join of an
   already-joined valid handle each return `-1`; the first join of that valid
   handle returns `0`; no crash/UAF on both routes.
3. `p3_f2_thread_spawn_rejects_capturing_closure_both_routes` — direct closure
   workers that reference an outer local (borrow and `نقل`/move capture
   variants) are rejected fail-closed on both routes (non-zero exit, no
   `output.exe`, capture diagnostic).
4. `p3_f2_thread_spawn_rejects_invalid_closure_and_call_shapes_both_routes` —
   table: closure stored in a local variable passed as `خيط_شغّل(د, 5)`; a
   zero-parameter closure; two-parameter closure; three-parameter closure;
   non-numeric parameter annotation (`|ص: نص|`); non-numeric second argument;
   non-closure first argument; and wrong call arity (0/1/3 args to
   `خيط_شغّل`, 0/2 args to `خيط_انتظر`). Every case fails on both routes with
   non-zero exit and no `output.exe`.
5. `p3_f2_thread_spawn_accepts_omitted_numeric_param_both_routes` — workers
   written with omitted parameter type (`|ص|`) and with explicit `|ص: عدد|`
   both spawn, receive the argument, and join `0` on both routes.
6. `p3_f2_thread_spawn_real_multithread_mutex_counter_both_routes` — eight
   worker closures started through `خيط_شغّل`, each converting its numeric
   argument via `مؤشر_من` and incrementing a shared `قفل_عدد` mutex 25,000
   times; all joins return `0` and the final counter is exactly `200000` on
   both routes (real concurrent OS execution through the new path).
7. `p3_f2_thread_spawn_sequential_slot_reuse_both_routes` — spawn/join 300
   sequential workers through `خيط_شغّل`, each incrementing a shared mutex;
   all joins return `0`, counter is exactly `300`, and handle slots are reused
   without leaking or accepting a double join; both routes.
8. `p3_f2_http_server_under_load_32_clients_both_routes` — the frozen exit
   gate in §1.5: 32 concurrent client threads against a threaded Shahin HTTP
   server; all 32 receive `HTTP/1.1 200 OK` and body `HELLO`, all server joins
   return `0`, server exits `0` with zero errors; both routes.
9. `p3_f2_tcp_backlog_headroom_32_pending_both_routes` — direct regression of
   G3: a Shahin listener publishes its port and sleeps 2 s without accepting;
   32 concurrent client connects all succeed (32/32; measured pre-fix baseline
   was 16/32 with WSAECONNREFUSED for the rest); both routes.
10. `p3_f2_thread_spawn_ir_contract_both_routes` — compile-only IR assertions
    on both routes: exact `declare i64 @shahin_thread_spawn(i8*, i64)` and
    `declare i64 @shahin_thread_join(i64)` lines, a worker function definition,
    a call to `@shahin_thread_spawn` whose first argument is the closure
    function symbol pointer (`@w_closure_`), never a string-global pointer
    for the closure name.
11. `p3_f2_thread_spawn_argument_isolation_both_routes` — spawn eight worker
    threads with distinct numeric arguments (10..17) concurrently, each prints
    `arg * 2`; join all eight and assert all eight expected values (`20`..`34`)
    appear exactly once, proving per-thread argument storage on both routes.
12. `p3_f2_existing_net_sync_surface_unaffected_both_routes` — existing
    loopback TCP round-trip/stale-close behavior, mutex set/add/get, bounded
    channel, and `خيط_اختبار_تزامن` still compile and produce the expected
    marker outputs on both routes after the F2 changes.

## 3. Planned mutation gate (frozen, ≥3; all killed + byte-identical restore)

Catalog will be added under
`tools/mutations/p3-f2-os-threads-net-2026-12-26.json`; each mutation is one
exact `find`→`replace` pair in one production file, killed by named F2
controls, and restored byte-identically (SHA-256 before == after). Planned
mutations:

1. `p3f2-backlog-16` — `src/qamar/runtime.c`: revert `listen(s, 128)` to
   `listen(s, 16)`; kills controls 8/9 (connect burst drops below 32).
2. `p3f2-thread-trampoline-drops-arg` — `src/qamar/runtime.c`: trampoline
   invokes the worker with `0` instead of the stored per-thread argument; kills
   controls 1/6/12 (worker output/counter/arguments wrong).
3. `p3f2-join-invalid-handle-returns-zero` — `src/qamar/runtime.c`: invalid
   handle early return changes `-1` to `0`; kills control 2.
4. `p3f2-spawn-accepts-capturing-closure` — `src/semantic_arena.rs`: remove
   the Arena capture rejection for `خيط_شغّل`; kills control 3 (Arena accepts
   instead of fail-closed).
5. `p3f2-spawn-not-function-pointer` — `src/mir_to_ir.rs`: disable the
   special spawn first-argument function-pointer emission so the closure name
   falls through as a string global; kills controls 1/10 (worker not invoked /
   IR contract fails).
6. `p3f2-spawn-legacy-shape-check-dropped` — `src/semantic/mod.rs`: skip the
   Legacy closure-shape/arity validation for `خيط_شغّل`; kills control 4 on
   the Legacy route.

## 4. Full-chain and closure rules

- After the F2 controls pass in debug and release and the mutation gate is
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
- Closure documents: `docs/compiler/RESULTS_P3_F2_OS_THREADS_NET.md` and
  `MILESTONE_P3_F2.md`, status/plan/TODO updates, then snapshot the tree with
  `diff_count=0`, then commit/push the slice update under the user's
  authorization.
- No threshold is relaxed for any failure; a measured gap is either fixed or
  recorded as a declared boundary with its measurement.

## 5. Declared boundaries (frozen, measured; not relaxed)

- **Worker shape only:** `خيط_شغّل` supports one numeric argument and a
  direct zero-capture one-parameter closure. Captures, closures stored in
  variables/fields/arrays, multiple/zero parameters, non-numeric parameters
  and arguments, and non-closure function values are rejected fail-closed; no
  closure environment/capture passing is added by F2.
- **No thread result protocol/detach/cancel:** worker return values are
  ignored; threads must be joined through `خيط_انتظر`; there is no detach,
  thread-local storage, priority, cancellation, condition variable, or rwlock
  API in this slice. A never-joined thread's handle/resources may remain until
  process exit. Mutex/channel behavior remains the existing P3/F3 surface.
- **Bounded thread table:** thread handles use a fixed-size generation-tagged
  table (like sockets); exhaustion returns `0` from `خيط_شغّل` (fail-closed),
  and stale/double joins return `-1`.
- **Backlog value:** `listen(s, 128)` is a fixed bounded headroom satisfying
  the 32-connection exit gate on the measured host; it is not an unbounded
  queue and OS-specific SYN/accept limits may still apply beyond it.
- **Pre-existing route differences untouched:** Legacy closure capture/control
  flow limitations noted in §0 remain pre-existing; F2 rejects capturing
  workers on both routes fail-closed and controls use straight-line worker
  bodies so no new divergence is hidden.
- **Security status:** `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`
  remains; this slice is P3/F2 only, not P3/P5 closure.
