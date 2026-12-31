# SH-AUDIT-DROP-IDEMPOTENCY-CLOSURE-01 - Read-Only Closure Audit

**Package:** independent closure review of the F-PMF3 R-full remediation plus the
drop-elaboration idempotency repair documented in
`AO-F-PMF3-REMEDIATION-01.md`.

**Mode:** READ-ONLY. No source / test / contract / spec edit. No git mutation. No
executable test was run for this audit. The remediation report is treated as a
**claim to verify**, never as proof.

**Status: NOT CLOSED.** The source-level claims are VERIFIED. The post-fix
*behavioural* claims are NOT independently verifiable from durable artifacts,
because the captures that produced them were written to a host-local temp
directory that was not retained. Section 12.1 conformance is partial by design
(H/I). One package-reachable false-Reject (Defect 2) is confirmed by durable
evidence.

---

## 1. Method and inputs

Read-only inspection only:

* Source under `A:\wtd\wtd\src\` via `git diff` and `grep` (worktree at HEAD
  `df1efa2`, uncommitted).
* Durable captures in `A:\opencode_tmp\pmf3\` (all dated 02:42-03:52).
* Specification: `docs/compiler/AO-F-PMF3-SEMANTIC-ADJUDICATION-01.md`
  (Sections 1.2, 9, 10, 11, 12).
* Integration test: `tests/cli_drop_loss_injection.rs`.
* Build output (existence/timestamp only): `A:\opencode_tmp\shahin_t2\debug\`.

No compiler run, no `cargo test`, no fixture re-execution was performed.

---

## 2. Evidence inventory

### 2.1 Durable (present, inspected)

| Artifact | What it establishes |
|---|---|
| `src/drop_elaboration.rs` diff hunk `@@ -196,6 +196,21 @@` | Fix B is present in `drop_style_at` (point-aware `Open`). |
| `src/drop_elaboration.rs` diff hunk `@@ -658,18 +673,22 @@` | Fix A is present (the `Drop` arm no longer calls `mark_field_moved`). |
| `grep 'drop_style_at'` | Its only production caller is `elaborate_drops_in_mir` (L756); all other callers are `#[cfg(test)]`. Blast radius is confined. |
| `pmf3\m_OPT_*.txt` / `m_NOOPT_*.txt` (18 fixtures) | Pre-fix (R-full, before Fix A/B) verdict matrix, byte-identical between OPT and NOOPT. |
| `pmf3\y_*, z_*, q_*` (partial_then_*) | Pre-fix Accept with `drop_sites_checked=1` (the residual field drop is absent). |
| `pmf3\z2_OPT_*` / `z2_NOOPT_*` | Pre-fix `read_fld_reinit_whole` = Reject, `false_move=1`, `move_false_move=2`, `drop_sites_checked=3`; `read_after_whole` = front-end `E30003`, no gate. |
| `pmf3\L_read_fld_reinit_whole.out` | Two `MirMoveRecord`s for `Local0.[Field0]` at **statement 3** and **statement 8** (durable proof of the record/operand offset used in Defect 2). |
| `pmf3\libtest.txt`, `libtest2.txt` | Pre-fix `cargo test --lib`: `1761 passed; 28 failed; 7 ignored`. |
| `pmf3\rec_OPT.txt` == `rec_NOOPT.txt` | Pre-fix OPT/NOOPT record parity. |
| `tests/cli_drop_loss_injection.rs` L27-28, L56-64 | `CASE_BRANCH` and the `baseline must Accept` assertion. |
| `A:\opencode_tmp\shahin_t2\debug\shahin.exe` (04:21:01) | The **post-fix** binary exists; post-fix behaviour is reproducible. |

### 2.2 NOT retained (the evidence gap)

The following were produced during implementation and are **gone** (they lived
in `C:\Users\user\AppData\Local\Temp\`, which no longer holds them; the directory
now contains 0 `.txt` files):

* `ptse_base.txt`, `ptse_all.txt`, `ptse_fix.txt` - the LOWER/MID/FINAL MIR dumps
  for `partial_then_scope_exit`.
* `m_*`, `fin_*`, `opt_*`, `noopt_*`, `g_*` - the **post-fix** matrix, gate
  obligation dumps, and the OPT/NOOPT parity runs.
* `libtest_fixA.txt`, `libtest_final.txt` - the **post-fix** lib-test output.
* `it_droploss*.txt` - the `cli_drop_loss_injection` runs, including the
  baseline-revert confirmation.
* `drop_elaboration.fixA-B.rs` - the temporary backup.

**Consequence:** every "After (Fix A + Fix B)" numeric claim in the report
(Section 4.2-4.6) is currently supported only by the report text and the
implementation transcript, not by a durable artifact. Per the audit directive
("do not treat the report alone as independent proof") those claims are
classified UNVERIFIED below.

---

## 3. Claim-by-claim verification

Verdict key: **VERIFIED** (proved here from durable/static evidence),
**CORROBORATED** (durable evidence consistent with the claim, but not conclusive
alone), **UNVERIFIED** (no durable evidence retained), **DEVIATION** (claim is
true but the requirement is not met as written), **FALSE** (contradicted).

| # | Claim (report) | Verdict | Basis |
|---|---|---|---|
| 1 | Fix A: the `Drop` arm of `collect_init_states` no longer infers a field move | **VERIFIED** | Diff hunk removes the `for proj ... mark_field_moved` loop. Field-moved state still comes from `Assign`/`MoveData` (independent of the Drop arm). |
| 2 | Fix B: `drop_style_at` is point-aware; `Uninit` per-point state => `Dead`, else `Open` | **VERIFIED** | Diff hunk present; `point_states` consulted before returning `Open`. |
| 3 | Blast radius confined to drop elaboration | **VERIFIED** | `drop_style_at` production caller is L756 only. |
| 4 | Pre-fix leak in `partial_then_scope_exit` (residual drop silently lost, gate blind) | **CORROBORATED** | Durable `m_OPT/m_NOOPT/y_/z_` show Accept with `drop_sites_checked=1` and `OGA-DROP "1 drop site(s)"`. |
| 5 | Pre-fix leak also in `partial_then_bare_return` | **CORROBORATED** | Durable `m_OPT/m_NOOPT_partial_then_bare_return` = Accept, `drop_sites_checked=1`. |
| 6 | Pre-fix OPT/NOOPT parity (verdicts identical) | **VERIFIED** | `m_OPT_*` == `m_NOOPT_*` byte-identical for every captured fixture; `rec_OPT.txt` == `rec_NOOPT.txt`. |
| 7 | Pre-fix matrix verdicts match the report's "Before" column | **VERIFIED** | Durable captures reproduce A/B/D/F/G/K/M Accept; H/I/J Reject; C/E no-gate `E40001`; L `E30003`; `read_fld_reinit_whole` Reject; `ident_move_after_reinit` Accept. |
| 8 | Post-fix `partial_then_scope_exit` => `drop_records=2` (residual now dropped) | **UNVERIFIED** | No durable post-fix capture. Reproducible from the retained binary, but not retained as evidence. |
| 9 | Post-fix matrix verdicts unchanged | **UNVERIFIED** (source argument only) | No durable post-fix capture. Static argument: the change only affects the drop schedule, and front-end decisions precede it, so verdicts *can* only move if a drop-schedule change flips a gate obligation - which is exactly Defect 2 and not otherwise demonstrated. |
| 10 | Post-fix drop counts in Section 4.5 | **UNVERIFIED** | Post-fix gate reports not retained. |
| 11 | Post-fix OPT/NOOPT parity | **UNVERIFIED** | Post-fix `opt_*`/`noopt_*` not retained. |
| 12 | Post-fix `cargo test --lib` = 1761/28/7 | **PARTIAL** | The *pre-fix* counts are durable (`libtest.txt`/`libtest2.txt` = 1761/28/7). The *post-fix* counts are not retained. The claim is plausible (the change adds no test) but not proved here. |
| 13 | `cli_drop_loss_injection` baseline Reject is pre-existing | **REFUTED** (see SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01.md; fixed in SH-AUDIT-DROP-IDEMPOTENCY-P2-LICM-FIX-01.md) | The test's `baseline must Accept` assertion is durable (L57-60); the report claims it fails with `DBLFREE-R3`. The runtime failure and the "reverted-Fix rebuild reproduces it" step are not retained. |
| 14 | Defect 2: false-Move / orphan record after whole-struct re-init | **VERIFIED (existence + mechanism)** | Durable `z2_*` (Reject, `false_move=1`) and `L_read_fld_reinit_whole.out` (records at stmt 3 and stmt 8). The offset is visible. |
| 15 | C/E reject via front-end `E40001`, not the gate | **VERIFIED** | Durable `m_OPT_read_fld_twice` / `m_OPT_read_fld_then_whole` contain `[errorE40001] ... use after move` with **no** `[GATE-REPORT]`. |
| 16 | L rejects via front-end `E30003` | **VERIFIED** | Durable `z2_OPT_read_after_whole` contains `[errorE30003] ... (Moved Value)`, no gate report. |
| 17 | H/I remain Reject (false-Copy) | **VERIFIED** | Durable `m_OPT_structfield_ident` / `m_OPT_structfield_fld` = Reject, `false_copy=1`. |
| 18 | No Accept/Reject/Unavailable, cap, precedence, or format change | **VERIFIED (source)** | The two hunks touch only the drop-style decision; no obligation/diagnostic string was edited. |

---

## 4. Separations

### 4.1 Proven (durable)

* Fix A and Fix B exist, are minimal, and are confined to the drop-elaboration
  decision.
* The pre-fix residual-field leak is real: `partial_then_scope_exit` and
  `partial_then_bare_return` Accept with **one** drop site (the temp), the
  residual field drop absent, and the gate reports `OGA-DROP Satisfied`. This is
  precisely the "consistency is not exhaustiveness" failure the report
  describes.
* Pre-fix OPT/NOOPT parity and the pre-fix matrix match the report's "Before"
  column.
* C/E are front-end `E40001` rejects; L is front-end `E30003`.
* Defect 2 exists, with a durable statement-index mismatch.

### 4.2 Not independently verified (evidence lost)

* All post-fix numbers: the `drop_records=2` repair, the unchanged post-fix
  matrix, post-fix OPT/NOOPT parity, post-fix drop counts, post-fix lib counts.
* The baseline-revert confirmation for `cli_drop_loss_injection`.

These are *reproducible* (the post-fix binary is retained) but were not
*persisted*. This is an evidence-durability defect in the process, not evidence
that the claims are false.

### 4.3 Pre-existing failures (out of scope, must not be "fixed")

* The 28 lib-test failures at `df1efa2` (25 `ownership_gate::tests::*`,
  2 `lexer_audit::*`, 1 `arena_to_mir::tests::*`).
* `tests/cli_drop_loss_injection.rs::cli_whole_block_drop_loss_is_unavailable_and_reported`
  - fails at its own `baseline must Accept` assertion (candidate false-Reject).

### 4.4 Open ownership obligations / acceptance gaps

* **Section 12.1 is only partially met.** Met: A, D, G, K, M (Accept), B/F
  (no regression), L (E30003). Not met / deviating:
  * C, E: Reject is genuine, but the rejecting authority is the front-end
    `E40001`, **not** the gate `OGA-UAM` required by Section 12.1(1). Substance
    is met; authority differs. Pre-existing pipeline ordering.
  * H, I: **unchanged**; Section 12.1(1) requires them to change. This needs the
    `StructField` host (option 3), which was not authorized.
* **Section 12.6** (move/drop record coordinates in sync through
  `optimize_mir_maintaining_records`) is *violated in spirit* by Defect 2, which
  is a coordinate-synchronization defect - though it arises earlier (in
  `insert_automatic_drops`), not in the optimizer.

---

## 5. Closure determination

**NOT CLOSED.** Two independent reasons:

1. **Behavioural evidence is not durable.** The report's "After" claims rest on
   captures that no longer exist. Under the directive that the report is not
   proof, the package cannot be closed on the current artifacts.
2. **The package's own acceptance surface is not clean.** Section 12.1 is
   unmet for H/I (unmet, decision-gated) and deviates for C/E; and a valid
   program (`read_fld_reinit_whole`) is now falsely Rejected because R-full
   emitted a fact-carrying projected move at a site where a drop is later
   removed.

> UPDATE (sub-item only): the C/E deviation is ratified as intended (NOT A
> DEFECT, boundary B1-B4; see `AO-F-PMF3-CE-BOUNDARY-DETERMINATION-01.md`), and
> the H/I gap was closed by option 3 (see
> `AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md`). The package's own
> NOT-CLOSED status above (evidence durability) is unchanged by this note.

The *source repair itself* (Fix A + Fix B) is sound and well-scoped; the closure
deficiency is in evidence and in the surrounding acceptance gaps, not in the
repair's logic.

---

## 6. Priority of the three remaining adjacent items

Ranking is by (i) whether the item makes this package falsely reject a valid
program, (ii) severity/observability, (iii) dependency and localizability, each
justified by durable evidence.

### P1 - Defect 2: record/location off-by-one (`read_fld_reinit_whole`)

* **Evidence:** durable `z2_OPT/z2_NOOPT` = Reject, `false_move=1`,
  `move_false_move=2`; durable `L_read_fld_reinit_whole.out` shows the two
  `Local0.[Field0]` move records at statements **3** and **8** while the
  false-Move operand is at statement **7**. The mismatch is proven, not
  inferred.
* **Why first:** it is a **false-Reject of a valid program** and it is **newly
  reachable by this very package** (R-full is what produces the fact-carrying
  projected move at these sites). A package that newly rejects a valid program
  cannot be closed before this is resolved or explicitly accepted.
* **Dependency:** the move-record-location pipeline. Independent of the drop
  contract and of the other two items.
* **Acceptance criteria:** `read_fld_reinit_whole` Accepts (or a *proved*
  genuine Reject); `ident_move_after_reinit` unchanged; all other matrix verdicts
  unchanged; move/drop record coordinates in sync (Section 12.6); shown with and
  without `SHAHIN_NO_MIR_OPT`; no new false-Accept.

### P2 - `cli_drop_loss_injection` baseline false-Reject (`CASE_BRANCH`)

> UPDATE: resolved and **REFUTED**. P2 is a **new** miscompile in the uncommitted
> WP-H+ LICM (`loop_optimization_reporting_indexed`), not a pre-existing
> condition: a lower-numbered forward edge that does not dominate is misread as
> a loop, relocating the then-path initialisation. See
> `SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01.md`. The domination filter fix
> plus a regression test is recorded in
> `SH-AUDIT-DROP-IDEMPOTENCY-P2-LICM-FIX-01.md`; `cli_drop_loss_injection` is now
> 2/2 and `CASE_BRANCH` Accepts. The bullets below are the pre-fix audit record.

* **Evidence:** durable test source asserts `baseline must Accept` (L57-60) on
  `CASE_BRANCH`; the report claims the baseline Rejects with `DBLFREE-R3`
  ("never-initialized destruction"). The runtime failure is not retained.
* **Why second:** also a **false-Reject candidate** and it **blocks the
  integration test suite** (`cargo test` cannot pass). It is, however, strictly
  **pre-existing** and independent of this package.
* **Dependency:** field-scope drop placement relative to the `if` CFG. None on
  P1.
* **Acceptance criteria:** the test's baseline Accepts; the injected path still
  yields `verdict=Unavailable` + `OGA-DROP-RECORD-GAP` + exit 2; the sibling
  `cli_intra_block_...` case unchanged; the whole test file passes.

### P3 - H/I: `StructField` host (option 3)

* **Evidence:** durable `m_OPT_structfield_ident` / `m_OPT_structfield_fld` =
  Reject with `false_copy=1`; Section 12.1(1) requires them to change.
* **Why third:** it is the **only item that is decision-gated** rather than a
  defect: the `StructField` host was explicitly **not authorized**, and the
  adjudication (Section 9) places it at the boundary. It is a completeness gap
  against Section 12.1, not a regression. It should be resolved by an owner
  decision (authorize option 3, or formally amend Section 12.1) rather than by
  silent deferral.
* **Dependency:** an owner authorization for option 3; reuses the same
  projection-move machinery as R-full.
* **Acceptance criteria:** `structfield_ident` and `structfield_fld` produce the
  Section 12.1-consistent verdict (H Accept; I per contract); B/F no regression;
  `OGA-PROV`/`OGA-BORROW`/`OGA-NLL` unaffected; record coordinates in sync.

---

## 7. Required evidence re-issue (to enable closure)

Before closure is re-assessed, the following must be reproduced **and persisted
durably** (for example under `A:\opencode_tmp\pmf3\`, not a host-local temp
directory). The post-fix binary already exists
(`A:\opencode_tmp\shahin_t2\debug\shahin.exe`, 04:21:01), so this is bounded:

1. `partial_then_scope_exit` and `partial_then_bare_return` with
   `--dump-gate-report --dump-gate-records` => expect `drop_records=2` with the
   residual `Local0.[Field<idx>]` drop present.
2. The full 18-fixture matrix, **with and without** `SHAHIN_NO_MIR_OPT`, with
   `--dump-gate-records`, to re-prove "verdicts unchanged" and OPT/NOOPT parity.
3. `cargo test --lib` => expect 1761/28/7.
4. `cargo test --test cli_drop_loss_injection` => capture both the baseline
   Reject and the (existing) pass/fail split.
5. The `insert_automatic_drops` removal that produces Defect 2, captured as a
   before/after instruction listing, to pin the off-by-one.

---

## 8. Non-claims

* This audit changed no source, test, contract, spec, or gate policy, and made
  no git mutation.
* It did not re-run the compiler or the test suite.
* It does not assert the post-fix behavioural claims are false; it asserts they
  are currently unproven from durable artifacts.
* It does not adjudicate the `--arena` path or the call-argument host (case J).
