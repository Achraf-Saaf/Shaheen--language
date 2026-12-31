# AO-SH-OWNSEC-S6 CLOSURE RECONCILIATION 01 (READ-ONLY EVIDENCE RECONCILIATION)

**Audit ID:** AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01
**Subject:** provenance of the fatal gate + the undisclosed pass-to-fail transition flagged in `docs/compiler/SH-OWNSEC-S6-CLOSURE-REVIEW-03.md` (R1–R5)
**Reviewer:** Big Pickle (AI Auditor, READ-ONLY)
**Date:** Sat Oct 10 2026
**Repo toplevel:** `A:/wtd`  •  **CWD (context):** `A:/wtd/wtd`  •  **Branch:** `milestone/i9.3`
**Policy:** READ-ONLY EVIDENCE RECONCILIATION. No implementation, no build, no test execution, no source/test/contract/evidence modification; no stage/commit/reset/clean/restore/stash/branch switch. The only file created is this artifact.

---

## 0) What was and was not done

Performed (all non-mutating): `git show HEAD:<file>`, `git status`, `git stash list`, `git diff --stat`, file reads, and grep of retained logs in `C:\Users\user\AppData\Local\Temp\opencode\`.

**Not** performed: no `cargo` build, no test run, no `git commit/reset/clean/restore/checkout/stash/rebase`, no writes to any existing file. The only created artifact is this report.

---

## 1) Preservation state (measured this review)

| Item | Measured value |
|---|---|
| Branch | `milestone/i9.3` |
| HEAD | `7642a685245effb5ac69594dc9ac4ac165b52bfe` |
| `git status --porcelain` (before creating this report) | **217** (= 216 measured by `CLOSURE-REVIEW-03` + `SH-OWNSEC-S6-CLOSURE-REVIEW-03.md`) |
| staged entries | **0** |
| `git stash list` | 2 - `stash@{0}` WIP on `milestone/i9.3` (`bb9308a`), `stash@{1}` WIP on `milestone/i9.3` (`e4be3a5`) |
| Repo toplevel / CWD | `A:/wtd` / `A:/wtd/wtd` |

No existing worktree artifact was altered (see §7). The report file you are reading is the single new entry.

---

## 2) Item 1 - `main.rs` provenance reconciliation

### 2.1 HEAD vs working tree (direct comparison)

Extracted with `git show HEAD:wtd/src/main.rs` and `[System.IO.File]::ReadAllLines`:

| Aspect | `HEAD` (`7642a68`) | Working tree |
|---|---|---|
| Total lines | **883** (LF-terminated) | **2508** (CRLF: LF=2508, CR=2508) |
| `--arena` flag (`use_arena`) | **absent (0 hits)** | present at 783 (`let use_arena = raw_args...`) and 1281 (`if use_arena {`) |
| Legacy path (`generate_mir_from_program`) | **absent (0 hits)** | present (`use ast_to_mir::generate_mir_from_program;` at 119) |
| Arena pipeline | runs **unconditionally** | runs only inside `if use_arena` (1281-1930) |
| Fatal gate | present (§2.2) | present, relocated under `if use_arena` |

So between `HEAD` and the working tree the driver was restructured from *arena-always* to *arena-only-with-`--arena` + legacy fallback*. **That restructure is pre-existing uncommitted milestone work and is not part of the projection-guard change** (the guard change touches only `arena_to_mir.rs` and `ownership_gate.rs`; `main.rs` is ` M` and pre-existing dirty).

### 2.2 The fatal gate exists verbatim at HEAD - it predates the guard

`git show HEAD:wtd/src/main.rs` lines 723-751:

```rust
723  let (arena_mir_functions, arena_mir_errors) =
724      arena_to_mir.generate_mir(&arena, &sema, root);
...
743  let mir_errors = arena_mir_errors;
744
745  if !mir_errors.is_empty() {
...
751      std::process::exit(1);
752  }
```

The working-tree copy of the same block is at 1433-1489 (`mir_errors` moved at 1473, gate at 1477, `exit(1)` at 1489). The content is identical; the **only** difference is indentation (the block now sits inside `if use_arena`). `HEAD` ordering: gate (751) precedes the PassManager (796-857) and `compile_to_exe` (934). Worktree ordering: gate (1489) precedes arena PassManager (1631), verification (1549+), and codegen. In both, the exit is **before** validation/IR/codegen.

### 2.3 Which change introduced what

- **The projection diagnostic was introduced by THIS task.** `git show HEAD:wtd/src/arena_to_mir.rs` has **0** hits for `consuming_transfer`, `source_is_projected`, and `projection move`; the working tree has the guard (rejection at `arena_to_mir.rs:1072-1078`). At HEAD there is *no* `consuming_transfer` at all - the entire function is a worktree addition/modification.
- **The rejection boundary predates the guard.** The `if !mir_errors.is_empty() { ... std::process::exit(1) }` gate is present in the committed `HEAD` file (743-752). The guard therefore adds only a **new producer** into the pre-existing `lower_errors` channel; it introduces **no new rejection path**.

### 2.4 Scope of the gate (corrects a possible mis-reading)

The fatal gate is not global: it is evaluated on the **arena** branch. At HEAD the arena branch was the only branch (so the gate was always live); in the working tree the arena branch requires `--arena`. Consequently:
- On `--arena` runs the gate is live and fatal (guard rejection reaches it).
- On default/legacy runs the gate is **not reached** (the legacy path has its own diagnostics handling).

**Item 1 result:** provenance contradiction **resolved** - fatal gate at HEAD, diagnostic producer uncommitted, boundary pre-existing, guard adds no enforcement path.

---

## 3) Item 2 - the exact pass-to-fail transition

### 3.1 The test

- **Target:** `ownership_gate_e2e_halt` (`wtd/tests/ownership_gate_e2e_halt.rs`, **untracked** - `??`, not in `HEAD`).
- **Test:** `unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures`.
- **Failing assertion:** line `113`:
  ```rust
  if expecting_reject {
      assert_eq!(status.code(), Some(1), "{name} must exit 1");
  }
  ```
  Its first fixture is `b23_probe_field_borrow.sha` (`expecting_reject = true`), a `&ن.حقل` field-borrow probe.

### 3.2 Baseline vs current

| | Baseline `sh_audit_probe\base_ownership_gate_e2e_halt.txt` (2026-10-09 22:14) | Current `own_ints2.txt` (2026-10-10 18:47) |
|---|---|---|
| Target result | `1 passed; 3 failed` | `0 passed; 4 failed` |
| `unavailable_exit_2_...` | **PASS** | **FAIL** at `:113`, `left: Some(0)` / `right: Some(1)` (`own_ints2.txt:1483-1485`) |
| `reject_field_borrow_halts_1_before_backend` | FAIL at `:55` ("must print the HARD REJECT verdict", log line 906) | FAIL at `:54` (`left: Some(0)`, `own_ints2.txt:1490`, `1786-1787`) |
| `accept_borrow_continues_into_backend` | FAIL at `:70` | `FAILED` (line 70) |
| `accept_simple_program_continues_into_backend` | `FAILED` at `:85` | `FAILED` at `:85` |

Both baseline and current panics carry `left: Some(0)` for the `b23_probe_field_borrow.sha` exit assertion. So the transitioned test's failure is an **exit-code assertion**: the fixture went from **exit 1 (baseline)** to **exit 0 (current)**.

### 3.3 Mechanism of the exit-code change (the key finding)

At **baseline**, `b23_probe_field_borrow.sha`:
1. Reaches codegen - its stdout contains `define i32 @main()` and the stage-6 banner; and
2. **fails LLVM compilation** - `❌ ... LL IR compilation failed: ...llc.exe: ...\output.exe.ll:101:1: error: expected top-level entity`.
   -> driver exits **1** (backend failure, not an ownership verdict).
   Corroboration: the sibling `reject_field_borrow_halts_1_before_backend` **passed line 54 (exit==1) but failed line 55 (missing `HARD REJECT`)** - i.e. the gate never rejected; the exit 1 came from the compile failure.

At **current**, the same fixture:
1. Reaches codegen (`define i32 @main()`), and
2. **succeeds** - its block reaches the stage-6 creation banner with **0** `llc.exe` / `output.exe.ll` occurrences (was 2 each at baseline).
   -> driver exits **0**.

So the whole transition is a **backend/codegen outcome change** (IR that failed `llc` now compiles), not a change in any ownership verdict. The test's exit-1 expectation was **coincidentally** satisfied at baseline by the backend failure; it never proved enforcement.

### 3.3.1 Attribution (guard / fatal gate / worktree / unknown)

- **Not the projection guard.** `run()` invokes the driver with no `--arena` (line 38-42), the arena pipeline is behind `if use_arena` (`main.rs:1281`), and the guard diagnostic string (`projection move`) has **0** occurrences in both the baseline and current e2e_halt logs. (See §5.) A reject-only guard cannot turn an *expected-reject* assertion that receives exit 0 into a failure.
- **Not the arena fatal gate.** The test uses the legacy path (no arena banners in either log, §5.2); and the fixture *reaches codegen* in both runs, which proves no gate halt occurred.
- **Unrelated worktree / external change.** The observed mechanism (LLVM IR compile: fail -> success) is a codegen change. In the window `2026-10-09 22:14` -> `2026-10-10 18:47`, the committed history gained the two external D2/AO-07 commits (`7d0ac19 -> 9f5fd3b -> 7642a68`); the working tree also carries pre-existing uncommitted milestone changes (e.g. `mir_to_ir.rs` is ` M`). A read-only pass can **exclude** the guard and the arena gate with certainty, but **cannot pin the exact single non-guard change** that fixed the IR.

**Classification:** caused by a **non-guard backend/codegen change** (unrelated worktree/external work); exact commit not provable read-only. It is **not** attributable to the projection guard or the global fatal gate.

---

## 4) Item 3 - conflicting test summaries, reconciled precisely

Three distinct figures have been conflated. They are three different states of the same suite family:

| State | Source | passed | failed | ignored | total |
|---|---|---|---|---|---|
| Pre-S6 (audit baseline) | `sh_audit_probe\base_lib_all.txt` | **1626** | **61** | **7** | 1694 |
| Pre-guard S6 | asserted `GUARD-01` §8; failure set retained as `docs/.../SH-OWNSEC-S6-EVIDENCE/lib_failures_s6.txt` (29 names) | **1658** | **29** | **7** | 1694 |
| Post-guard | `full_after2.txt` | **1665** | **28** | **7** | 1700 |

- `1626/61/7` is the *pre-S6* baseline (also present in `ao03-tree/.../bundle/evidence/base_lib_all.txt`). It is **not** the same run as `1658/29/7`.
- `1658/29/7` is the *pre-guard* S6 state: `1658 + 29 + 7 = 1694` (same total as pre-S6, so no tests were added in the S6 pre-guard work; 32 ownership_gate tests were fixed). Its 29-name failure set is the retained `lib_failures_s6.txt`. Note: no retained full-run log literally prints `1658 passed`; the figure is arithmetically consistent with the total (1694) and with the retained 29-name list.
- `1665/28/7` is the *post-guard* state (`full_after2.txt`, recomputed this review).

**Delta pre-guard -> post-guard:** passed `+7`, failed `-1`, total `+6` = **6 new tests + 1 fixed test**.

**6 new tests** (current set minus the pre-S6 base set; computed by name-diffing the `ownership_gate::tests::` lists of `base_lib_ownership_gate.txt` vs `full_after2.txt`; 88 -> 94 tests, 0 removed):

1. `ownership_gate::tests::projection_move_nested_is_rejected`
2. `ownership_gate::tests::projection_move_then_reinit_field_is_rejected`
3. `projection_move_then_use_remaining_field_is_rejected`
4. `whole_local_move_control_is_accepted`
5. `enum_variant_construction_control_is_accepted`
6. `copy_typed_projection_read_control_is_accepted`

(All 6 are absent from the post-guard failure set - i.e. passing.)

**Target test fixed.** `ownership_gate::tests::dblfree_projection_move_then_root_drop_is_r2_no_exemption` appears in the pre-guard failure list (`lib_failures_s6.txt` line 22) and is **absent** from the post-guard 28-name failure set. It is the single FIXED name; the recomputed diff is `NEW: []`, `FIXED: [that test]`.

**Non-library failures unchanged (3):** `arena_to_mir::tests::test_i8_3_trait_bound_accepts_valid_impl`, `lexer_audit::arabic_character_tests::test_arabic_in_context`, `lexer_audit::mixed_identifier_tests::test_arabic_english_mixed`.

**`test_ownership_regression` discrepancy (report §8).** `GUARD-01` §8 lists `--test test_ownership_regression` = **11/0**. That is wrong. The target is a **separate integration suite** with **13** tests, **7** of them `#[ignore]`d (generics / reference-pattern unsupported):

- Baseline `sh_audit_probe\base_test_ownership_regression.txt`: `6 passed; 0 failed; 7 ignored`.
- Current `own_ints2.txt`: `6 passed; 0 failed; 7 ignored`.

The `11/0` value belongs to the adjacent row `--test test_golden_ownership` (11 tests, all pass). It was a transcription/duplication error, not a behaviour change: `test_ownership_regression` is byte-for-byte identical at baseline and after.

---

## 5) Item 4 - `ownership_gate_e2e_halt` does not exercise the Arena guard (re-verified)

**5.1 Driver invocation (source).** `wtd/tests/ownership_gate_e2e_halt.rs:38-48`:
```rust
let out = Command::new(bin()).arg(fixture(fixture_name)).output()...
```
No `--arena`. `main.rs:1281` gates the whole arena pipeline (and thus `arena_to_mir::consuming_transfer`) behind `if use_arena`; without the flag the legacy `generate_mir_from_program` path runs, where the guard does not exist.

**5.2 Retained-log corroboration (ASCII-anchored, both baseline and current e2e sections):**

| Marker | Baseline section | Current section |
|---|---|---|
| Arena banner `Arena (` / `Arena AST` / `Pass Manager (Arena)` | **0 / 0 / 0** | **0 / 0 / 0** |
| Guard diagnostic substring `projection move` | **0** | **0** |
| `output.exe.ll` / `llc.exe` (baseline backend failure) | 2 / 2 | 0 / 0 |
| `define i32 @main()` | 4 | 4 |

**5.3 Failure direction.** The failures assert *expected rejection* but receive `Some(0)` (unexpected acceptance) - incompatible with a reject-only guard.

The conclusion recorded by `CLOSURE-REVIEW-03` (e2e_halt failures are not caused by the Arena guard) is **supported** by the source invocation and the zero-arena-marker/zero-diagnostic logs. The only correction is to §8.1's *rationale* (see §6).

---

## 6) Residual uncertainties and documentation defects (carried forward)

- **U1 (unresolved attribution).** The exact non-guard change that made `b23_probe_field_borrow.sha`'s IR compile (baseline fail -> current success) is not identifiable read-only among the external D2 commit(s) and pre-existing uncommitted milestone work. Exclusion of the guard and the arena gate is conclusive; the specific culprit is not.
- **D1 (`GUARD-01` §8.1 is inaccurate).** It asserts "no baseline run for them exists to diff against". A baseline **does** exist: `sh_audit_probe\base_ownership_gate_e2e_halt.txt` (2026-10-09 22:14) = `1 passed; 3 failed`. It also omits the 4th test's pass->fail transition.
- **D2 (`GUARD-01` §8).** `--test test_ownership_regression` is reported `11/0`; the measured result is `6 passed / 7 ignored` (see §4). `11/0` belongs to `test_golden_ownership`.
- **D3 (stale line citations in `GUARD-01`).** `lower_errors.drain` is at `arena_to_mir.rs:2273` (§5 says 2243). Call sites are `4188 / 4236 / 4558 / 5239 / 6653 / 6763` (§4 lists `4177 / 4225 / 4547 / 5228 / 6642 / 6752`, each ~11 low). The guard reject is at 1072-1078, not 1044-1067. Code is correct; citations are stale.
- **D4 (e2e_halt suite is stale evidence).** It asserts verdict strings (`ACCEPT`, `HARD REJECT`) that the driver never prints, and its exit-1 expectations were coincidentally satisfied by a backend failure at baseline. This is a **pre-existing, out-of-Scope-6** evidence gap for enforcement E2E; it should be tracked separately.

---

## 7) Item 5 - preservation verification

- Commands used in this review were all read-only (`git show`, `git status`, `git stash list`, `git diff --stat`, file/log reads and greps). No build, no test execution, no modification of any existing file, no Git mutation.
- `git status --porcelain` = **217** before this report; the only entry added by this review is `wtd/docs/compiler/AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md` (=> 218 after).
- HEAD `7642a68...`, 0 staged, 2 stashes - all unchanged.
- The only artefact created is this report.

---

## 8) Conclusion

1. **Provenance contradiction resolved.** The fatal `mir_errors` gate exists verbatim at committed `HEAD` (`main.rs:743-752`) and **predates** the projection guard. The guard and its Arabic diagnostic are an uncommitted change to `arena_to_mir.rs` (`consuming_transfer`, reject at 1072-1078) with **0** hits at `HEAD`. The guard introduces only a new producer into the pre-existing `lower_errors` channel - no new enforcement path, no change to `main.rs`.
2. **The undisclosed pass->fail transition is identified and attributed.** It is `unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures` (`ownership_gate_e2e_halt`), failing at line 113 on `b23_probe_field_borrow.sha`. The cause is an exit-code change 1 -> 0 driven by a **backend/codegen** change (baseline: LLVM `llc` failure -> exit 1; current: compile success -> exit 0). It is **not** the projection guard and **not** the fatal gate. Exact non-guard culprit (U1) remains unpinned but is categorically external to Scope 6.
3. **Test summaries reconciled.** Pre-S6 `1626/61/7`, pre-guard `1658/29/7`, post-guard `1665/28/7`: the difference is +6 new tests (all passing) and one fixed test (`dblfree_projection_move_then_root_drop_is_r2_no_exemption`); `test_ownership_regression` is `6/0/7` (not `11/0`).
4. **`ownership_gate_e2e_halt` does not exercise the Arena guard** - supported by the no-`--arena` invocation, zero arena banners and zero `projection move` diagnostics in both baseline and current logs, and an incompatible (expected-reject/received-accept) failure direction.
5. **No worktree artefact was altered** by this review.

---

## Final verdict

**`SCOPE 6 CLOSED — RECONCILED`**

The Scope 6 projection-guard closure previously reported as `SCOPE 6 CLOSED — VERIFIED` stands. The provenance contradiction is resolved (the fatal gate predates the guard) and the pass-to-fail transition is a non-guard backend/codegen effect (not a guard or gate regression). Report defects D1-D4 are documentation/evidence-quality issues and do not change the guard's correctness or the closure.

*Stop here. No implementation, test execution, staging, commit, or other Git mutation is authorized or performed.*
