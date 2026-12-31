# SH-AO-B6-EVIDENCE-01 — تقرير إغلاق تحسين رصد بوابة Arena

**Date:** 2026-10-25
**Authority:** SH-AO-B6 contract (Implement → Evidence → Closure Review → STOP)
**Change surface:** exactly `src/main.rs` (one insertion in the arena gate block) + one new test file `tests/b6_arena_gate_report.rs`. Nothing else touched; all pre-existing user changes and untracked files preserved; **no Git mutation.**

---

## A. Preflight

- HEAD at session start: `df1efa21163294ed85ada81906b8ae34d5020691` (unchanged at close — no commits).
- `git status --short` (relevant rows): `M src/main.rs` (this change), `?? tests/b6_arena_gate_report.rs` (this change). All other `M`/`??` rows pre-date this session and are untouched.
- Files changed: `src/main.rs` (only the `if use_arena` gate block) and `tests/b6_arena_gate_report.rs` (new). `src/semantic/mod.rs`, `src/semantic_arena.rs`, `src/semantic/diagnostics.rs` modifications are pre-existing user work, not from this contract.
- No Git stage/commit/reset/clean/stash performed at any point.

## B. Implementation (minimal diff)

One insertion between `gate.evaluate(&mir_functions)` and the existing `match report.verdict` in the arena gate block (`main.rs`, previously lines 1894-1895):

```rust
let gate = OwnershipForward::new(input);
let report = gate.evaluate(&mir_functions);
// SH-AO-B6: mirror the default path's --dump-gate-report/--dump-gate-records
// emission (main.rs:2472-2523) onto the arena path. Same schema, same
// tag lines, same content source (`report`), emitted here — after the
// actual gate decision — so an arena Accept is observable and never
// inferred from reaching a later stage. Pure observability: the verdict
// handling below is byte-identical to before.
if dump_gate_report { /* [GATE-REPORT] verdict=…, [GATE-OBL] rows, [GATE-DIAG]/[GATE-INFO] diagnostics, [GATE-STATS] — identical format strings to the default path */ }
if dump_gate_records { /* [GATE-REC-SRC], [GATE-REC], [GATE-BLK], [GATE-REC-DROP], [GATE-REC-MOVE] — identical to default */ }
match report.verdict { … }   // ← unchanged
```

**Why emitted only after the real gate decision:** the insertion sits immediately after `gate.evaluate(&mir_functions)` returns and before the verdict `match`. The printed `verdict` IS `report.verdict` — the same value that drives Accept (no-op), Reject (banner + exit 1), Unavailable (banner + exit 2). It cannot print an outcome that was not decided; a program that dies before the gate (e.g. MIR validation) can never print a report because the block is never reached — verified by test (b) evidence §C.

**Schema consistency:** the format strings are copied verbatim from the default-path block (`main.rs:2472-2523`), including the `OGA-DROP-RETIRED` → `[GATE-INFO]` (vs `[GATE-DIAG]`) tag rule. No second interpretation of gate results exists — same `OwnershipForward::evaluate` report, same fields, same rendering.

**Behavior with flag absent:** both new emissions are gated on `if dump_gate_report` / `if dump_gate_records`; the `match` and everything after is untouched. Test `b6_arena_without_flag_keeps_previous_behavior` proves `--arena` without the flag prints no `[GATE-REPORT]`.

## C. Tests

New file `tests/b6_arena_gate_report.rs` (3 tests, ASCII-only via `\u{}` escapes, real-binary CLI harness with `TEMP` sandbox-safe override):

| Test | Asserts | Result |
|---|---|---|
| `b6_arena_dump_gate_report_accept_prints_explicit_report` | `--arena --dump-gate-report` prints `[GATE-REPORT] verdict=Accept` + `[GATE-OBL]` rows + `[GATE-STATS]`; no REJECT banner | ✅ pass |
| `b6_arena_report_agrees_with_driver_outcome` | (a) a source that dies BEFORE the gate (arena `mir_validate` use-after-move) prints **no** gate report — proving non-speculative emission; (b) a source that REACHES the gate prints the report and printed verdict ↔ driver outcome agree (Accept⇒no banner; Reject⇒banner+exit 1; Unavailable⇒exit 2) | ✅ pass |
| `b6_arena_without_flag_keeps_previous_behavior` | `--arena` without the flag prints no `[GATE-REPORT]` | ✅ pass |

Commands and exit codes:

```
cargo test --test b6_arena_gate_report   → exit 0, "test result: ok. 3 passed; 0 failed"
```

(Replicable via the documented `setup_env.ps1` + `TEMP=A:\wtd\test-tmp` environment; a temp runner script was used and deleted after use.)

**Oracle check (per contract §C.3):** the test pins printed-verdict ↔ driver-outcome agreement. LLVM reachability is not used as an oracle anywhere in the test file. Additionally, evidence in §D re-derives the verdict from the printed report alone.

## D. Behavioral comparison (fixtures from SH-COMP-ARENA-BEHAVIOR-01)

Re-ran all three fixtures, both carriers, post-B6, with `--dump-gate-report --dump-gate-records`. Raw logs + exit codes preserved under `A:\wtd\test-tmp\b6-compare\`.

### Layer-by-layer separation (per contract §D.4)

| Fixture | Semantic analysis | Lowering / MIR validation | **Gate decision (now explicit on arena)** | LLVM/backend |
|---|---|---|---|---|
| `mc_param_move` default | ok | ok | **Accept** (7/7 obligations) | ✅ full pipeline, "اكتمل التحليل بنجاح", exit 0 |
| `mc_param_move` `--arena` | ok | ok | **Accept** — `[GATE-REPORT] verdict=Accept` printed, 7/7 obligations Satisfied | ❌ `llc` error: `use of undefined value '@foo'` (arena-IR backend defect; **pre-existing, unrelated to B6** — no product semantics touched) |
| `b23_probe_field_borrow` default | **❌ semantic REJECT (E40001)** — gate never reached, no gate report | — | — | — |
| `b23_probe_field_borrow` `--arena` | ok | ok | **Reject** — printed explicitly: `verdict=Reject`, `OGA-PROV borrow evidence gap: 1` (the projected-borrow `fact: None` row, B-1, now **observably fail-closed**), driver exit 1 | not reached |
| `b23_probe_move` default | ok | ok | Accept (not re-examined deeper — the later backend failure is the known D-2) | ❌ llc bitcast type error (D-2, unchanged) |
| `b23_probe_move` `--arena` | ok | **❌ lowering REJECT** (`نقل من حقل/عنصر مسقط غير مدعوم`, B-2) | not reached — **no gate report printed** (correct: gate not reached) | not reached |

### Accept-path parity (mc_param_move)

The arena `[GATE-OBL]` rows are **field-identical** to the default rows for 6 of 7 obligations; the single delta is `drop_sites_checked=3`/`drop_gap=0` (arena) vs `2`/`0` (default) — the first **behavioral quantification of B-3** (arena schedules one more drop site, consistent with its uncommitted drop schedule). This is now measurable *because* of B6; the delta itself is pre-existing behavior, not caused by this change.

### What changed vs the pre-B6 session

| Pre-B6 (SH-COMP §3) | Post-B6 |
|---|---|
| arena Accept inferred from `4c` reachability | **printed explicitly** `[GATE-REPORT] verdict=Accept` |
| arena field_borrow Accept (unobservable) | **printed explicitly** `verdict=Reject` (OGA-PROV gap) — correcting the earlier inference |
| arena drop delta invisible | quantified: `drop_sites_checked` 3 vs 2 |

**Correction to the prior report (honesty note):** SH-COMP-ARENA-BEHAVIOR-01 §3 inferred "field_borrow arena = Accept-equivalent" from stage reachability. With the report now visible, the actual arena verdict for that fixture is **Reject (OGA-PROV evidence gap)**. The prior inference was wrong because the oracle was reachability — precisely what B6 was contracted to fix. No product behavior changed; only the *observability* that made the wrong inference possible.

### Environment limitations

None blocked any check this session (the B-5 TEMP/link workaround from SH-COMP §1 was reused). One backend defect (arena `@foo` undefined at `llc`) is **pre-existing** and excluded from this contract (it is a codegen issue, not gate observability); it is classified **Unavailable for further gate-side analysis beyond Accept** — the gate itself accepted, the backend did not. It should be a separate owner-approved item.

## Acceptance criteria — status

| Criterion | Status |
|---|---|
| Arena emits an explicit gate report when requested | ✅ (test 1 + `mc_param_move` fixture) |
| Report reflects the actual gate decision, including rejection | ✅ (`field_borrow` arena → printed `Reject` + banner + exit 1; `b23_probe_move` → no report, gate not reached) |
| Default path remains behaviorally unchanged | ✅ default fixture outputs byte-identical semantics (Accept + 7 obligations; semantic reject on field_borrow unchanged) — only evidence: default logs unchanged vs SH-COMP run |
| No ownership/lowering semantics change | ✅ single insertion is `eprintln!`-only, inside `if` flags, before the unchanged `match` |
| Regression evidence + minimal diff supplied | ✅ (§B, §C) |

## Exclusions honored

D-1 (E40001), D-2 (backend), B-2/B-3/B-4 redesign — none investigated, none fixed, none claimed fixed.

## Files changed (exact)

1. `src/main.rs` — one block insertion (~45 lines) in the `use_arena` gate section, between `gate.evaluate()` and `match report.verdict`.
2. `tests/b6_arena_gate_report.rs` — new file, 3 tests.

Temp artifacts (`temp_b6_build.ps1`, `temp_b6_compare.ps1`, `b6_reject_probe.sha`) deleted after use. Raw comparison logs remain at `A:\wtd\test-tmp\b6-compare\` (outside the repo).

**STOP.** No follow-on fixes or commits.
