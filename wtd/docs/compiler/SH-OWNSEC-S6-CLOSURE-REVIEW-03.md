# SH-OWNSEC-S6 CLOSURE REVIEW 03 (READ-ONLY AUDIT)

**Audit ID:** AO-SH-OWNSEC-S6-CLOSURE-REVIEW-03
**Subject:** `docs/compiler/SH-OWNSEC-S6-PROJECTION-GUARD-01.md` (Option A — conservative rejection of projected moves)
**Reviewer:** Big Pickle (AI Auditor, READ-ONLY)
**Date:** Sat Oct 10 2026
**Repo toplevel:** `A:/wtd` • **CWD (context):** `A:/wtd/wtd` • **Branch:** `milestone/i9.3`
**Policy:** ABSOLUTELY READ-ONLY. No build, no test execution, no source/test/contract/evidence modification; no stage/commit/reset/clean/restore/stash/branch switch. The only file created is this artifact.

---

## 1) Preservation and baseline (measured this review)

| Item | Measured value |
|---|---|
| Branch | `milestone/i9.3` |
| HEAD | `7642a685245effb5ac69594dc9ac4ac165b52bfe` |
| `git status --porcelain` entries | **216** |
| staged entries | **0** |
| `git stash list` | 2 — `stash@{0}` WIP on `milestone/i9.3` (`bb9308a`), `stash@{1}` WIP on `milestone/i9.3` (`e4be3a5`) |
| Repo toplevel / git-dir | `A:/wtd` / `A:/wtd/.git` |

The report under review states HEAD `7642a685…`, 216 porcelain, 0 staged, 2 stashes. **This matches the measured state exactly.**

Task-relevant working-tree entries observed:

| Entry | State |
|---|---|
| `wtd/src/arena_to_mir.rs` | ` M` (modified) |
| `wtd/src/ownership_gate.rs` | `??` (untracked) |
| `wtd/docs/compiler/SH-OWNSEC-S6-PROJECTION-GUARD-01.md` | `??` (new) |
| `wtd/src/main.rs` | ` M` (pre-existing dirty; see §3) |
| `wtd/src/ast_to_mir.rs` | ` M` (pre-existing dirty; guard string count = 0) |
| `wtd/src/mir_to_ir.rs` | ` M` (pre-existing dirty) |
| `wtd/src/semantic_arena.rs` | clean (no porcelain entry, empty diff) |

### 1.1 External HEAD transitions — reconciled

`git log` and `git reflog` agree with the report's claim of two external commits landing during the operation:

```
7642a685  HEAD@{2026-10-10 17:52:47 +0100}  D2 (AO-07-R1): … semantic_arena::result_type_for_operator …
9f5fd3b   HEAD@{2026-10-10 17:46:24 +0100}  D2 verification closed …
7d0ac19   HEAD@{2026-09-07 01:31:40 +0100}  fix(compiler): preserve C-style for loops in canonical pipeline
```

- Order and titles match `7d0ac19 → 9f5fd3b → 7642a68`.
- The transitions are committed by external work (D2/AO-07), not this task.
- Preserved evidence timestamps are **after** the external commits: `build2.txt` = 2026-10-10 18:50, `full_after2.txt` ≈ 18:44, `regress_final.txt` = 18:51, `pg_check2/` = 18:50. So the post-change test runs were performed at HEAD `7642a68`, consistent with the report.
- The reflog in the task window contains **no** `reset`, `rebase`, `checkout`, or `stash` entry — only the two external `commit` entries. The report's "no destructive Git operation" claim is consistent with reflog.

**Finding:** preservation and history reconciliation are **VERIFIED**.

---

## 2) A. Projection guard — source verification

All line references below are the **actual current** working-tree lines.

### 2.1 Guard location and shape

`wtd/src/arena_to_mir.rs`:

```
1018  fn consuming_transfer(
1020      &mut self,
1022      arena: &Arena<Node>,          // new parameter
1028      source_node: NodeId,
1040  if let Operand::Copy(ty, ref place) = op {
1042      if let Some(fact) = semantic.move_fact_for_node(source_node) {
1061          let source_is_projected = match arena.get(source_node) {
1062              Node::FieldAccess { object, .. } => match arena.get(*object) {
1063                  Node::Identifier { name, .. } =>
1064                      self.semantic().lookup_type_id_by_name(&self.sym_str(*name)).is_none(),
1066                  _ => true,
1067              },
1068              Node::IndexExpression { .. } => true,
1069              _ => false,
1070          };
1072          if source_is_projected || !place.projection().is_empty() {
1073              self.lower_errors.push(format!(
1074                  "خطأ: نقل من حقل/عنصر مسقط (projection move) غير مدعوم في نموذج الملكية الحالي (العقدة {})",
1075                  source_node.0));
1077              return op;                       // no Move, no MirMoveRecord
1078          }
1080          mir.add_move_record(MirMoveRecord { place: (*place).clone(), ty, … fact: Some(fact) });
1094          return Operand::Move(ty, (*place).clone());
```

Verified against the report's §4 code block (behaviorally identical).

### 2.2 Checklist

| Requirement | Result | Evidence |
|---|---|---|
| Detection uses `source_node` (projected AST source), not the materialized temp operand | **PASS** | `arena.get(source_node)` at 1061–1070; `FieldAccess`/`IndexExpression` shapes |
| Guard applies only when a relevant move fact exists | **PASS** | `source_is_projected` computed only inside `if let Some(fact) = semantic.move_fact_for_node(source_node)` (1042) |
| Rejection returns without `Operand::Move` or `MirMoveRecord` | **VERIFIED** | `return op;` at 1077 precedes `add_move_record`/`Operand::Move` at 1080–1094 |
| `Type::Variant`/enum construction excluded | **VERIFIED** | Mirrors lowering's own discriminator: `lookup_type_id_by_name(&obj_str)` at `arena_to_mir.rs:5279` (enum-ctor branch at 5285). Guard treats a type-named object identifier as non-projected (1063–1064) |
| Copy-typed fields not over-rejected | **VERIFIED** | No move fact is recorded for Copy-typed projections, so the guard block is never entered (test `copy_typed_projection_read_control_is_accepted` + driver `struct_copy_field`) |
| Whole-local moves not over-rejected | **VERIFIED** | Source is Identifier/literal ⇒ `source_is_projected = false` and empty projection ⇒ flip path 1080–1094 (test `whole_local_move_control_is_accepted`) |
| All six call sites pass `arena` + correct source | **VERIFIED** | 4188 (`*value`, Let), 4236 (`*v`, Return, terminal=true), 4558 (`*value`, Const), 5239 (`src`, StructLiteral field), 6653 (`right`, Assign Identifier RHS), 6763 (`right`, Assign field-store RHS) |

**Note (minor):** the report's call-site line numbers (`4177, 4225, 4547, 5228, 6642, 6752`) are each off by ~11 lines from the current file; the guard itself is at 1018 with the rejection at 1061–1078 (the report says "1018–1085"). The code is correct; only the citations are stale.

**Finding (A):** the guard is implemented as described and the detection/precedence logic is sound. **VERIFIED.**

---

## 3) B. Hard rejection — production control flow

### 3.1 Producer → drain → caller

1. **Producer.** `arena_to_mir.rs:1073` pushes into `self.lower_errors` (field declared at 285, initialized at 424). Grep confirms the only **new** producer is the guard; the pre-existing producers are 4799/4822 (unsupported operator).
2. **Drain.** `ArenaToMir::generate_mir` returns `(Vec<MirFunction>, Vec<String>)` and ends with:
   ```
   2270  // AO-POST-AUDIT-02 Slice 2: surface lowering diagnostics … instead of dropping them.
   2273  errors.extend(self.lower_errors.drain(..));
   2277  (functions, errors)
   ```
   (The report cites 2243; the actual line is **2273** — stale by 30.)
3. **Caller.** `main.rs` (arena path, gated by `--arena` at 1281):
   ```
   1433  let (arena_mir_functions, arena_mir_errors) = arena_to_mir.generate_mir(&arena, &sema, root);
   …1471  let mut mir_functions = arena_mir_functions;
   1473  let mir_errors = arena_mir_errors;
   1477  if !mir_errors.is_empty() {
   1481      println!("❌ أخطاء في MIR:");
   1483      for e in &mir_errors { println!("  - {}", e); }
   1489      std::process::exit(1);
   1491  }
   ```

### 3.2 "Before executable production" boundary

Within the arena block the fatal exit at **1489** precedes every subsequent step relevant to executable production:

| Subsequent step | Line |
|---|---|
| `mir_validator::validate_all_mir` (MIR validation) | 1501 |
| multi-level MIR verification (`--verify`) | 1557 |
| `generate_ir_from_mir` (MIR → LLVM IR, "4c️⃣") | 1823–1827 |
| `compile_to_exe(&ir_code, "output.exe", true)` (link/emit) | 1885–1893 |
| `run_exe("output.exe")` | 1909 |

**Verified:** the exit is **unconditional** — it is not wrapped in `if !use_force`. `use_force` gates only semantic diagnostics (1351), MIR validation (1539), and multi-level verification (1573). A `--force` run still reaches the same unconditional `std::process::exit(1)` at 1489.

### 3.3 Is this a pre-existing gate or a new one?

`git show HEAD:wtd/src/main.rs` **already contains** the same fatal block at HEAD (`let mir_errors = arena_mir_errors;` / `if !mir_errors.is_empty() {` / `std::process::exit(1);`). The working-tree `main.rs` diff for this region is exclusively an **indentation shift** (the arena path was wrapped in `if use_arena { … }` as pre-existing milestone work); the gate's presence, condition, and exit are unchanged. **The task did not add or alter the gate.**

### 3.4 Reconciliation with the earlier investigation

- The earlier projection diagnosis (`SH-OWNSEC-S6-PROJECTION-DIAGNOSIS-01.md`, §10 Option A) proposed changing `semantic_arena`/`collect_move_facts_at` so projected sources stop producing move facts — i.e. a *silent Copy* outcome — and noted the test expecting R2 would have to be revisited. It did **not** examine or leverage the pre-existing `main.rs` fatal `mir_errors` channel.
- **What actually changed:** nothing in `main.rs`. The implementation adds a **new producer** of a fatal lowering error (`lower_errors.push`) inside `consuming_transfer`. The prior "no mandatory rejection gate" reading is explained by that investigation's focus on the semantic/carrier channel; the gate through which this rejection becomes fatal pre-existed at HEAD.

### 3.5 Alternate production entry paths

- **Non-arena (default) pipeline.** Without `--arena`, `main.rs` takes the legacy branch ("old path", 1969+) and lowers via `generate_mir_from_program` (2079, `ast_to_mir`). Grep confirms `ast_to_mir.rs` contains **0** occurrences of the projection diagnostic; the legacy pipeline has **no** equivalent guard. This is outside the AO's declared scope ("the current Arena MIR/drop model" / `--arena` path) but should be stated as a boundary, not implied as covered.
- **`--compare`** (905) runs `regression_harness::compare_pipelines` and prints a report; it does **not** emit an executable. Not a production bypass.
- Other `generate_mir` callers are tests/`fuzzer`/`bin/debug_e16` — not production executable entry points.

**Finding (B):** the rejection is real, fatal, and `--force`-non-bypassable on the arena path; `std::process::exit(1)` at `main.rs:1489` precedes all validation/IR/codegen/link/run steps. **VERIFIED.**

---

## 4) C. Behavioral evidence (logs only; no re-run)

### 4.1 Driver artifacts (preserved under `C:\Users\user\AppData\Local\Temp\opencode\`)

| Fixture | exit | `output.exe` | projection diagnostics | Source of proof |
|---|---|---|---|---|
| `proj_move` (`pg_check2/proj_move`) | (1, inferred) | **absent** | **2** (`run.log:374`, `run.log:416`; `diag.txt`) | recorded artifacts |
| `whole_move` (`pg_check2/whole_move`) | — | **present** | **0** | recorded artifacts |
| `enum_unit` (`pg_edge`) | — | **present** | **0** | recorded artifacts |
| `enum_tuple` (`pg_edge`) | — | **present** | **0** | recorded artifacts |
| `struct_copy_field` (`pg_edge`) | — | **present** | **0** | recorded artifacts |

The `proj_move` diagnostic text (from `pg_check2\proj_move\diag.txt`, Arabic garbled only by console encoding) is the guard string with "(projection move) … (العقدة 8)" — i.e. the guard fired for node 8. `output.exe` is confirmed absent via `Test-Path` = False for `proj_move`, True for all accepted controls. **The exit code 1 itself is inferred** from the unconditional fatal branch (1489) plus the absent executable; `run_pg.py` printed it but its stdout was not persisted.

### 4.2 Test evidence (independently recomputed from preserved logs)

- `full_after2.txt`: `test result: FAILED. 1665 passed; 28 failed; 7 ignored`.
- Post-change failure set extracted from `full_after2.txt` (`... FAILED` lines) = **28** names; compared against retained baseline `docs/compiler/SH-OWNSEC-S6-EVIDENCE/lib_failures_s6.txt` (**29** names):
  - **NEW (after − baseline): (none)**
  - **FIXED (baseline − after): only `ownership_gate::tests::dblfree_projection_move_then_root_drop_is_r2_no_exemption`**

  This reproduces the report's §8 "NEW: [] / FIXED: [target test]" claim exactly.
- `regress_final.txt`: `partial_move` 15/0; `sh_ownsec_01_adversarial` 33/3; `sh_soundness_audit` 3/0.
- `own_ints.txt`: `ownership_borrow` 5/0; `ownership_gate_e2e_halt` 0/4.
- `own_ints2.txt`: `ownership_gate_e2e_halt` 0/4; `ownership_memory_safety` 28/0; `ownership_move` 3/0; `ownership_tests` 8/0; `test_golden_ownership` 11/0; `test_ownership_regression` **6 passed / 0 failed / 7 ignored**.

All 7 projection-guard tests (`full_after2.txt`) report `ok`:
`dblfree_projection_move_then_root_drop_is_r2_no_exemption`, `projection_move_then_use_remaining_field_is_rejected`, `projection_move_then_reinit_field_is_rejected`, `projection_move_nested_is_rejected`, `whole_local_move_control_is_accepted`, `enum_variant_construction_control_is_accepted`, `copy_typed_projection_read_control_is_accepted`. The 6 new names are absent from the baseline failure list (genuinely new), consistent with 1700 − 1694 = 6 new tests.

The test additions live inside `#[cfg(test)] mod tests` (`ownership_gate.rs:3337`), including `golden_drive_ex` (3377), `assert_projection_move_rejected` (5547) and the tests (5567–5657) — i.e. **test-only** code.

### 4.3 `ownership_gate_e2e_halt` 0/4 — adjudicated with evidence

The report (§8.1) calls these pre-existing/unrelated. This review found:

- **Source proof of unrelatedness.** `tests/ownership_gate_e2e_halt.rs:38–48` invokes the driver **without `--arena`**:
  `Command::new(bin()).arg(fixture(name))`. `main.rs:1281` gates the entire arena pipeline behind `if use_arena`; without the flag the driver uses the legacy `generate_mir_from_program` path. The guard lives only in `arena_to_mir::consuming_transfer`, so it is never reached. Grep of both e2e_halt logs (`own_ints.txt`, `own_ints2.txt`, and `sh_audit_probe\base_ownership_gate_e2e_halt.txt`) shows **0** "projection move" occurrences.
- **Failure direction is incompatible with the guard.** The observed failures are panics asserting *expected rejection* (`status.code() == Some(1)`) but receiving `Some(0)` (e.g. `reject_field_borrow_halts_1_before_backend` line 54, `unavailable_exit_2_…` line 113), plus missing `ACCEPT`/backend marker (lines 70, 85) for `b23_probe_field_borrow.sha` / `simple_test.sha`. The fixtures are **borrow** probes (`&ن.حقل`, `&x`), and the failure is an unexpected *acceptance* — a reject-only guard cannot produce this.
- **Baseline evidence exists and the report's claim is inaccurate.** `sh_audit_probe\base_ownership_gate_e2e_halt.txt` (2026-10-09 22:14, pre-task) records `test result: FAILED. 1 passed; 3 failed` with failures `accept_borrow_continues_into_backend`, `reject_field_borrow_halts_1_before_backend`, `accept_simple_program_continues_into_backend`. So **3 of 4 were already failing**, and the 4th (`unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures`) **transitioned pass→fail between 2026-10-09 and 2026-10-10**. The report's statement "no baseline run for them exists to diff against" is **factually wrong**, and it does not disclose this single transition.

**Classification:** the e2e_halt failures are **not attributable to the projection guard** (proven: non-arena path, guard inert, failure direction), but the report misstates the baseline and omits the 4th test's transition. The most plausible cause is external/accumulated milestone change (the two external D2 commits landed 17:46–17:52 on 2026-10-10), but a read-only pass cannot fully prove the cause of the 4th transition.

### 4.4 Evidence classification summary

| Claim | Classification |
|---|---|
| Guard rejects projected moves; detection on source node | **Source-inspection proof** |
| Rejection precedes all codegen (`main.rs:1489`) | **Source-inspection proof** |
| Guard pre-existed at HEAD; `main.rs` not changed by task | **Source-inspection proof** (`git show HEAD`) |
| `proj_move`: diagnostic present, `output.exe` absent | **Recorded artifacts** |
| `whole_move`/`enum_*`/`struct_copy_field`: exe present, 0 diagnostics | **Recorded artifacts** |
| lib 1665/28/7 and failure diff (NEW=[], FIXED=[target]) | **Recorded output, independently recomputed** |
| Target test before/after (failing in baseline → passing) | **Recorded output + baseline list** |
| `proj_move` exit code = 1 | **Inferred** (fatal branch + absent exe); printed but not persisted |
| e2e_halt unrelated to guard | **Recorded output + source proof** |
| e2e_halt "pre-existing" (all 4) | **Claim contradicted**: baseline shows 3 failing / 1 passing |
| `test_ownership_regression` = 11/0 | **Claim contradicted**: log shows 6 passed / 7 ignored |

---

## 5) D. Scope and regression review

- **A1 frozen / D1–D2 preserved.** Read-only observation only: the task's changed-file footprint is `arena_to_mir.rs` + (test-only) `ownership_gate.rs` + the new report. The two external commits are AO-07/D2 work (titles state "D1 CLOSED; S1/A1 independent"); no A1 artifact is touched by the task. No destructive Git operation appears in the reflog; 2 pre-existing stashes and all 11 worktree deletions are preserved.
- **No unrelated refactor.** `consuming_transfer`'s signature gained `&mut self` + `arena`; exactly 6 call sites updated (all already holding `arena`). `ast_to_mir.rs` is untouched in the guard sense (0 diagnostic strings); `semantic_arena.rs` diff is empty.
- **Regression comparison is evidence-based.** The 28-failure post set was recomputed from the recorded log and diffed against the retained 29-name baseline; the only delta is the target test, now passing. No new failures.
- **Boundary caveat (should be stated, not implied):** the guard is confined to the `--arena` pipeline. The default legacy pipeline (and `--compare`) neither carries nor enforces the projection guard. This is consistent with the AO's scope but is not called out explicitly in the report.

---

## 6) Unresolved risks / report-quality defects (non-blocking to the safety property)

| ID | Defect | Impact |
|---|---|---|
| R1 | Stale line citations in the report: drain cited 2243 (actual **2273**); call sites `4177/4225/4547/5228/6642/6752` (actual **4188/4236/4558/5239/6653/6763**); guard cited "1018–1085" (actual 1018 / reject 1061–1078). | Cosmetic/verifiability |
| R2 | §8 table reports `--test test_ownership_regression` = **11/0**; the preserved log shows **6 passed / 7 ignored**. | Factual test-count error |
| R3 | §8.1 asserts "no baseline run for them exists"; a baseline log **does** exist (`base_ownership_gate_e2e_halt.txt`, 2026-10-09, 1/3), and the 4th test transition is undisclosed. | Evidence-quality defect; conclusion (unrelated to guard) still holds |
| R4 | The legacy non-arena pipeline lacks the guard; report does not state this scope boundary explicitly. | Scope clarity |
| R5 | `proj_move` exit code 1 is inferred, not preserved as captured stdout. | Minor evidence gap |

None of R1–R5 undermines the core safety property verified in §2–§3.

---

## 7) Acceptance-criteria results

| Criterion (from AO) | Result | Basis |
|---|---|---|
| Reject unsupported projected moves before executable generation | **PASS** | §2, §3 |
| Use the existing diagnostic mechanism | **PASS** | `lower_errors` → `generate_mir` errors (`arena_to_mir.rs:2273`), no new enforcement path |
| Never silently treat a projected move as Copy | **PASS** | guard pushes fatal error and returns; `main.rs:1489` exits before codegen |
| Rejection not bypassable by `--force`/fallback/omission | **PASS** | §3.2 (unconditional exit), §3.5 |
| Preserve whole-local moves and valid non-projected cases | **PASS** | `whole_local_move_control`, `enum_variant_construction_control`, `copy_typed_projection_read_control`, driver controls |
| Focused regression coverage (verdict + no executable) | **PASS** | 7 `ok` tests + driver `output.exe` absence |
| Boundaries (no projection elaboration; no `MirMoveRecord` state machine; no `ast_to_mir`/Scope 1/2/`--force` change) | **PASS** | §5 |
| No new regressions vs evidence-based baseline | **PASS** | §4.2 (NEW = ∅) |
| Report accuracy | **PARTIAL** | R1–R3 |

---

## 8) Final verdict

The projection guard is present, correctly scoped, and correctly ordered relative to code generation. The production path `consuming_transfer` → `lower_errors` → `generate_mir` → `main.rs` is established by source inspection, and the fatal boundary (`main.rs:1489`) is unconditional and precedes every validation, IR, codegen, link, and run step; `--force` does not bypass it. The gate through which rejection becomes fatal is **pre-existing at HEAD**; the implementation contributes only a new error producer, so no new enforcement path was invented. Behavioral evidence is consistent (rejected fixture has no `output.exe`; accepted controls produce it; failure diff NEW = ∅, FIXED = target test), and the projection guard tests pass. The `ownership_gate_e2e_halt` 0/4 failures are **not** caused by this guard (non-arena path, inert guard, incompatible failure direction), though the report's §8.1 rationale is inaccurate.

The report contains non-material factual defects (R1–R3) that should be corrected, but they do not invalidate the verified safety property or the evidence-based regression result.

**SCOPE 6 CLOSED — VERIFIED**
