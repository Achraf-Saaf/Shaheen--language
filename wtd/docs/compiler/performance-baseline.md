# Performance Baseline — Shahin Compiler

> I8.7.1 / I8.7.4: Frozen performance snapshot for regression detection.
> Baseline date: 2026-07-31
> Measured on: Windows 11 Pro, rustc 1.96.0 (ac68faa20 2026-05-25), debug profile
> These numbers are frozen. Any increase beyond threshold = CI failure (see Thresholds).

---

## Build Metrics

| Metric | Value | Notes |
|--------|-------|-------|
| Clean build (cargo clean + build) | 40.9 s | First compile after cache wipe |
| Incremental build (lib only) | 0.19 s | No source changes |
| Build target | `shahin` lib, debug + debuginfo | `lld-link.exe` via MSVC target |
| Toolchain | rustc 1.96.0 | Custom RUSTFLAGS with CRT stubs required |

## Test Metrics

| Metric | Value |
|--------|-------|
| Total tests | 881 |
| Passed | 876 |
| Ignored | 5 (all `test_future_*` in semantic_arena) |
| Failed | 0 |
| Test execution time | 1.27 s (lib unit tests) |
| Total wall time | ~1.6 s (compile + run) |

## Compiler Source Metrics

| Metric | Value |
|--------|-------|
| Source files (top-level `src/*.rs`) | 94 |
| Source lines (top-level, excl. lib.rs) | 75,585 |
| Compiler warnings (lib) | 13 |
| Compiler warnings (lib test) | 22 |
| CompilerStats counters (debug builds) | 8 active |

## CompilerStats Instrumentation (I8.7.2)

Counters tracked on `ArenaToMir`, active only in `#[cfg(debug_assertions)]` builds:

| Counter | Meaning |
|---------|---------|
| `instances_created` | Monomorphized instances materialized in Phase 3 |
| `queue_pushes` | Instantiation requests pushed to the work queue |
| `queue_pops` | Requests processed from the queue (Phase 5) |
| `cache_hits` | `instantiation_cache` lookup succeeded (dedup) |
| `cache_misses` | First-time instantiation (no cache entry) |
| `max_queue_depth` | Peak `VecDeque` size during Phase 5 |
| `dep_graph_nodes` | Nodes in `GenericInstanceGraph` (finalize) |
| `dep_graph_edges` | Edges in `GenericInstanceGraph` (finalize) |

`finalize_stats()` returns an immutable snapshot after Phase 5 completes.

## Regression Thresholds (I8.7.4)

CI fails when any threshold is crossed relative to this baseline:

| Metric | Baseline | Threshold | Rationale |
|--------|----------|-----------|-----------|
| Clean build time | 40.9 s | +20% (≤ 49 s) | Slow builds hide inefficiency |
| Test execution time | 1.27 s | +50% (≤ 1.9 s) | Noise-tolerant, order-of-magnitude guard |
| Test pass count | 876 | Must not decrease | Zero-regression policy |
| Total tests | 881 | Must not decrease | New features add tests |
| Cache hit ratio | (computed at runtime) | Must not drop below 0.5 | I8.4 dedup must stay effective |
| `instances_created` | (per-program) | No duplicate instances for identical keys | I8.4 invariant |
| Warnings (lib) | 13 | Must not increase | Warning hygiene |
| Warnings (lib test) | 22 | Must not increase | Warning hygiene |

### Cache Hit Ratio

Defined as `cache_hits / (cache_hits + cache_misses)` over a full compile.
Measured via `finalize_stats()`. A ratio below 0.5 for any program with
≥ 2 generic calls to the same signature indicates the cache dedup regressed.

### Duplicate Instance Guard

The `instantiation_cache` key must map 1:1 to a single instance. If any program
compiles with `instances_created` exceeding the number of unique cache keys,
that is an I8.4 regression regardless of other thresholds.

## Update Policy

1. Re-measure after each milestone that touches `arena_to_mir.rs`, `semantic.rs`, or the parser hot paths.
2. Only update the baseline with a new dated entry in `history/`; never rewrite frozen numbers.
3. A threshold breach is a P1 bug — file it before continuing the milestone.
4. The 5 ignored `test_future_*` tests are expected; they cover planned features.
