# SH-AUDIT-DROP-IDEMPOTENCY-EVIDENCE-REISSUE-01

Status: DELIVERED. Read-only with respect to source, tests and contracts.
No git mutation was performed. No source/test/contract file was edited.

Purpose: re-issue and durably persist the post-fix behavioural evidence for the
F-PMF3 remediation (R-full + Fix A + Fix B in `src/drop_elaboration.rs`), so the
closure decision is no longer blocked on non-durable captures.

Supersedes blocker #1 of `SH-AUDIT-DROP-IDEMPOTENCY-CLOSURE-01.md`
("post-fix behavioural evidence not durably retained").

---

## 0. Authorization and constraints

- Owner authorized the "Evidence Re-Issue" step only.
- In scope: run the retained/rebuilt compiler binary on the 18 fixtures
  (OPT and NOOPT), run `cargo test --lib` and
  `cargo test --test cli_drop_loss_injection`, persist every capture under
  `A:\opencode_tmp\pmf3\` (durable), and write this report.
- Out of scope: any source/test/contract edit, any git mutation, any new fix,
  and any additional toggling of `Accept`/`Reject`/`Unavailable` semantics.
  None was performed.

---

## 1. Build and provenance

| Item | Value |
|---|---|
| Worktree HEAD | `df1efa21163294ed85ada81906b8ae34d5020691` |
| Build recipe | `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2`, `SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`, `PATH` prepends `C:\msys64\mingw64\bin`, workdir `A:\wtd\wtd` |
| `cargo build` | incremental no-op, "Finished ... in 0.32s" |
| Binary | `A:\opencode_tmp\shahin_t2\debug\shahin.exe` |
| Binary SHA256 | `64D705E574BA037025F977479269A75AC9861AA986E6B5977A57DE8449DD77E8` |

The 0.32s no-op build proves the retained binary is built from the current
working-tree source (no source edit occurred after the last build), so the
captures below describe the current source, not a stale artifact.

Source hashes (uncommitted working tree; SHA256 first 16 nibbles):

| File | SHA256[:16] |
|---|---|
| `src/drop_elaboration.rs` | `C8E2D8B6D90A5538` |
| `src/ast_to_mir.rs` | `FA260B53C082BAC6` |
| `src/nll.rs` | `30C8B5FD29D7E34B` |
| `src/borrow_check.rs` | `AA94F238F0E6DA3C` |

Reproducer:

```
cmd /c "cd /d A:\wtd\wtd && <exe> <fixture.sha> --dump-gate-report --dump-gate-records > out 2>&1"
set SHAHIN_NO_MIR_OPT=1   (NOOPT run)
```

Acceptance fixtures exit non-zero because of the dummy-LLVM codegen failure;
the signal is the `[GATE-REPORT] verdict=` line, not the exit code. `Accept` and
`Unavailable` semantics, the `Unavailable` cap, verdict precedence, and gate
obligation/diagnostic formats were not touched.

---

## 2. Post-fix matrix (durable)

Source of truth: `A:\opencode_tmp\pmf3\reissue_summary.txt` plus the raw
`reissue_{OPT,NOOPT}_<fixture>.{out,err}` captures.

Columns: fixture | OPT verdict | NOOPT verdict | drop_sites_checked | drop_records | move_records

| Fixture | OPT | NOOPT | drop_sites_checked | drop_records | move_records |
|---|---|---|---|---|---|
| read_fld_str | Accept | Accept | 1 | 1 | 1 |
| read_fld_num | Accept | Accept | 0 | 0 | 0 |
| read_fld_twice | FRONT-E40001 | FRONT-E40001 | - | - | - |
| read_two_fields | Accept | Accept | 2 | 2 | 2 |
| read_fld_then_whole | FRONT-E40001 | FRONT-E40001 | - | - | - |
| whole_move | Accept | Accept | 1 | 1 | 1 |
| ret_fld_str | Accept | Accept | 0 | 2 | 1 |
| structfield_ident | Reject | Reject | 2 | 2 | 0 |
| structfield_fld | Reject | Reject | 2 | 2 | 0 |
| arg_fld_str | Reject | Reject | 2 | 1 | 0 |
| read_fld_reinit_dest | Accept | Accept | 2 | 2 | 1 |
| read_fld_copy2 | Accept | Accept | 1 | 1 | 1 |
| ret_fld_multi | Accept | Accept | 0 | 2 | 1 |
| partial_then_scope_exit | Accept | Accept | 2 | 2 | 1 |
| partial_then_bare_return | Accept | Accept | 2 | 6 | 1 |
| read_fld_reinit_whole | Reject | Reject | 3 | 3 | 2 |
| read_after_whole | FRONT-E30003 | FRONT-E30003 | - | - | - |
| ident_move_after_reinit | Accept | Accept | 4 | 4 | 1 |

Notes on metric interpretation (no discrepancy):

- `drop_records` counts every `MirDropRecord`, including sites that were later
  legitimately retired as `Unreachable` (`stmt=18446744073709551615`) and are
  surfaced as `[OGA-DROP-RETIRED]`. `drop_sites_checked` is the audit-relevant
  live 1:1-schedule count and equals `OGA-DROP`'s "N drop site(s) verified".
  The two differ only where retired duplicates exist (e.g. `ret_fld_str`,
  `partial_then_bare_return`), which is expected and reconciled.
- `FRONT-E40001` (read_fld_twice, read_fld_then_whole) and `FRONT-E30003`
  (read_after_whole) are front-end rejections that preempt the gate: no
  `[GATE-REPORT]` is emitted; the diagnostic is on stdout. This matches the
  shipping-pipeline design (front-end nll/polonius errors preempt the gate).

### 2.1 The remediation target

`partial_then_scope_exit` (OPT), durable in
`A:\opencode_tmp\pmf3\reissue_OPT_partial_then_scope_exit.err`:

```
[GATE-REPORT] verdict=Accept
OGA-DROP  ...864... 2 drop site(s) verified
OGA-DBLFREE ... 3 destruction site(s) verified
[GATE-REC] fn=Some("w_foo") locals=2 blocks=1 drop_records=2 move_records=1
[GATE-REC-DROP] place=Local { local: 1, projection: [] } block=4 stmt=6
[GATE-REC-DROP] place=Local { local: 0, projection: [Field(1)] } block=4 stmt=6
[GATE-REC-MOVE] place=Local { local: 0, projection: [Field(0)] } block=3 stmt=3
```

The residual partially-moved field drop is now present (`2 drop site(s)`
verified, `drop_records=2`). This is the exact repair claimed in
`AO-F-PMF3-REMEDIATION-01.md` section 4.3, now proven from a durable capture.

`partial_then_bare_return` (OPT) is likewise `Accept` with
`drop_sites_checked=2` (durable), matching report section 4.5.

---

## 3. Pre -> post delta (no regression)

Pre-fix captures are durable under `A:\opencode_tmp\pmf3\m_{OPT,NOOPT}_*.txt`
and `z2_{OPT,NOOPT}_*.txt`.

| Fixture | PRE verdict | POST verdict | PRE dsc | POST dsc | delta |
|---|---|---|---|---|---|
| read_fld_str | Accept | Accept | 1 | 1 | same |
| read_fld_num | Accept | Accept | 0 | 0 | same |
| read_fld_twice | FRONT-E40001 | FRONT-E40001 | - | - | same |
| read_two_fields | Accept | Accept | 2 | 2 | same |
| read_fld_then_whole | FRONT-E40001 | FRONT-E40001 | - | - | same |
| whole_move | Accept | Accept | 1 | 1 | same |
| ret_fld_str | Accept | Accept | 0 | 0 | same |
| structfield_ident | Reject | Reject | 2 | 2 | same |
| structfield_fld | Reject | Reject | 2 | 2 | same |
| arg_fld_str | Reject | Reject | 2 | 2 | same |
| read_fld_reinit_dest | Accept | Accept | 2 | 2 | same |
| read_fld_copy2 | Accept | Accept | 1 | 1 | same |
| ret_fld_multi | Accept | Accept | 0 | 0 | same |
| partial_then_scope_exit | Accept | Accept | 1 | 2 | dsc 1 -> 2 |
| partial_then_bare_return | Accept | Accept | 1 | 2 | dsc 1 -> 2 |
| read_fld_reinit_whole | Reject | Reject | 3 | 3 | same |
| read_after_whole | FRONT-E30003 | FRONT-E30003 | - | - | same |
| ident_move_after_reinit | Accept | Accept | 4 | 4 | same |

Conclusion: **no verdict changed**. The only behavioural change anywhere in the
18-fixture corpus is the drop-site count on the two target Accept cases
`partial_then_scope_exit` and `partial_then_bare_return` (1 -> 2), i.e. the
leaked residual drop is now emitted. This corroborates report section 4.5
("No verdict changed ... from a leaking schedule to a correct one").

---

## 4. OPT vs NOOPT parity

For all 18 fixtures the OPT and NOOPT verdicts are identical, and the
normalized record signature (block ids normalized) is identical for all 18.
Optimization does not perturb the schedule observable at the gate. This
matches the pre-fix finding (OPT == NOOPT byte-identical) and extends it to the
post-fix build.

---

## 5. Library tests

`A:\opencode_tmp\pmf3\reissue_libtest.txt`:

```
test result: FAILED. 1761 passed; 28 failed; 7 ignored; 0 measured; 0 filtered out; finished in 4.67s
```

Failing-module tally (distinct test names):

| Module | Count |
|---|---|
| ownership_gate::tests | 25 |
| lexer_audit | 2 |
| arena_to_mir | 1 |
| **total** | **28** |

This is exactly the pre-existing 28-failure set at `df1efa2`; the count and
membership are unchanged. Non-evidence: the loose substring "drop_elaboration"
appears in some panic text, but **zero** tests in `drop_elaboration::tests`
fail (verified by module-prefix test). The 28 are not "fixed" here and must not
be.

---

## 6. `cli_drop_loss_injection` (P2, still open)

> UPDATE: resolved. P2 is a **new** miscompile (not pre-existing), root-caused in
> `SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01.md` and fixed in
> `SH-AUDIT-DROP-IDEMPOTENCY-P2-LICM-FIX-01.md` (LICM back-edge domination
> filter). `cli_drop_loss_injection` is now 2/2. The capture below is the
> pre-fix record.

`A:\opencode_tmp\pmf3\reissue_injection.txt`:

- `cli_intra_block_...` : ok
- `cli_whole_block_drop_loss_is_unavailable_and_reported` : FAILED at its
  **baseline** assertion (line 57, `CASE_BRANCH`), not at a candidate assertion.
- The baseline run emits `[GATE-REPORT] verdict=Reject` with
  `[GATE-DIAG] [DBLFREE-R3] drop of place Local { local: 1, projection: [] }
  executes on storage the CFG proves was never initialized on this path
  (never-initialized destruction, R3)`, preceded by front-end warnings
  `Local 1 read before being assigned at b4:0`.

So the pre-existing baseline `CASE_BRANCH` program is now a false-Reject: the
test asserts the *baseline* must Accept. This is a candidate false-rejection in
`CASE_BRANCH` (P2) and remains unresolved. Whether it is a known pre-existing
condition or a new one is still to be decided; the runtime capture is now
durable.

---

## 7. Defect 2 fingerprint (P1, still open, unchanged)

The false-Move fingerprint of `read_fld_reinit_whole` is **byte-identical** pre
and post:

```
PRE  (z2_OPT_read_fld_reinit_whole.txt):
  ... false_move=1 ... move_false_move=2 ... drop_sites_checked=3 ...
POST (reissue_OPT_read_fld_reinit_whole.err):
  ... false_move=1 ... move_false_move=2 ... drop_sites_checked=3 ...
```

Diagnostics (post, durable):

```
[OGA-UAM-FALSE-MOVE]  Operand::Move(Local { local: 0, projection: [Field(0)] }) at block 0 stmt 7 has NO matching carrier move record
[OGA-MOVE-FALSE-MOVE] Operand::Move(Local { local: 0, projection: [Field(0)] }) at block 0 stmt 7 has NO carrier move record
[OGA-MOVE-FALSE-MOVE] move record (block 0 stmt 8 place Local { local: 0, projection: [Field(0)] }) has NO serving Operand::Move ... (orphan)
[GATE-REC-MOVE] place=Local { local: 0, projection: [Field(0)] } block=0 stmt=3 fact=Some(FactId(0))
[GATE-REC-MOVE] place=Local { local: 0, projection: [Field(0)] } block=0 stmt=8 fact=Some(FactId(1))
```

The serving operand sits at stmt 7 while the move record kept its
lowering-time location stmt 8 (off by one). Fix A/Fix B did **not** touch this
path. Defect 2 is confirmed still open and uninfluenced by the
drop-idempotency fix. It belongs to the move-record/location pipeline ("1B"),
not to the drop contract, and needs separate authorization.

---

## 8. Evidence durability inventory

All captures persisted under `A:\opencode_tmp\pmf3\` (durable, 289 files):

| Group | Files | Meaning |
|---|---|---|
| `reissue_OPT_*.{out,err}`, `reissue_NOOPT_*.{out,err}` | 72 | post-fix, per-fixture, split streams |
| `reissue_summary.txt` | 1 | post-fix consolidated matrix |
| `reissue_libtest.txt` | 1 | `cargo test --lib` |
| `reissue_injection.txt` | 1 | `cargo test --test cli_drop_loss_injection` |
| `m_{OPT,NOOPT}_*.txt` | 30 | pre-fix per-fixture combined captures |
| `z2_{OPT,NOOPT}_*.txt` | 4 | pre-fix gate reports for read_fld_reinit_whole / read_after_whole |
| `L_*.out` | 2 | pre-fix full stdio for the last fixtures |
| `*.sha` | 18 | fixtures |
| `libtest.txt`, `libtest2.txt`, `rec_*.txt`, misc | rest | earlier durable captures |

The former temp-only captures (`C:\Users\user\AppData\Local\Temp\ptse_*`, `m_*`,
`fin_*`, `opt_*`, `noopt_*`, `g_*`, `libtest_fixA/final`, `it_droploss*`,
`drop_elaboration.fixA-B.rs`) are gone; their content is now superseded by the
durable copies above.

---

## 9. Residual evidence gaps (explicit, not silently dropped)

1. **`insert_automatic_drops` before/after instruction listing.** Requested to
   pin the Defect-2 off-by-one mechanism at the instruction level. NOT
   obtainable without instrumentation: `nll::insert_automatic_drops` is a
   direct call at `src/ast_to_mir.rs:592`, not a pass-manager pass, and the
   `--dump-before`/`--dump-after` facility (`src/main.rs:841,849`,
   `src/pass_manager/`) targets pass-manager passes only. Producing the listing
   would require a source edit, which is outside this package's constraints.
   Defect 2 remains pinned instead by the durable gate diagnostics in section 7.
   This is an evidence-completeness gap, not a semantic uncertainty.
2. **Pre-fix gate report for `ident_move_after_reinit`.** No standalone pre-fix
   `[GATE-REPORT]` capture was located (the `L_*.out` file is full stdio without
   the gate line); the post-fix `Accept` with `drop_sites_checked=4` is durable.
   Immaterial: the report already lists this case as Accept(4) pre and post, and
   the post capture confirms it.

---

## 10. Closure re-assessment

Blocker #1 of `SH-AUDIT-DROP-IDEMPOTENCY-CLOSURE-01` (post-fix evidence
durability) is now RESOLVED.

Split the closure into two levels:

- **Level 1 - the fix is correct and proven.** CLOSED.
  The target defect (a non-Copy field consumed, then scope exit / bare return,
  must still drop the residual partial move) is proven fixed with durable
  evidence: `partial_then_scope_exit` 1 -> 2 and `partial_then_bare_return`
  1 -> 2 drop sites, both `Accept`; no verdict changed anywhere; OPT == NOOPT;
  no new library-test failure; `drop_elaboration::tests` clean.
- **Level 2 - section 12.1 fully satisfied.** STILL OPEN at issue time; both
  sub-items have since closed (see the per-item UPDATEs below). Owner decisions
  were required for:
  - H/I (StructField host, option 3) - unmet; needs authorization of option 3
    or a formal section 12.1 amendment.
    > UPDATE (CLOSED): option 3 authorized, implemented and verified, and the one
    > gate test realigned. See
    > `AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md`.
  - C/E boundary - currently carried by front-end `E40001` (polonius), not the
    gate `OGA-UAM`; needs a ratified boundary decision, not a unilateral call.
    > UPDATE (CLOSED): ratified as **NOT A DEFECT**. This is the intended
    > boundary (B1-B4): place-level use-after-move is owned by the front-end
    > borrow_check / Polonius layer, which runs before the gate. See
    > `AO-F-PMF3-CE-BOUNDARY-DETERMINATION-01.md`.

---

## 11. Non-claims

- This report does not prove Defect 2 fixed; it proves Defect 2 is unchanged.
- It does not prove H/I; section 12.1 is not fully satisfied.
- It does not resolve the C/E carrier boundary. (Since closed: ratified
  NOT A DEFECT; see `AO-F-PMF3-CE-BOUNDARY-DETERMINATION-01.md`.)
- It does not resolve the `cli_drop_loss_injection` baseline (P2); P2 was
  resolved later (see SH-AUDIT-DROP-IDEMPOTENCY-P2-LICM-FIX-01.md).
- It re-runs no previously closed package (Stage 1A, C1-*, WP-H*, WP-PMF,
  WP-ARENA-CARRIER-ADJUDICATION-01).

Ranked open items (unchanged order): P1 Defect 2 -> P2 injection baseline ->
P3 H/I option-3 decision -> then deferred packages WP-D.2 / WP-ARENA U-1..U-5 /
R-C1 / WP-I I5 / O-B+1 / O-B+2.

> UPDATE (later): P1, P2, P3 H/I are closed; the C/E boundary is closed as
> NOT A DEFECT; WP-ARENA U-1..U-5 is closed in disposition (U-2(a): arena stays
> experimental; no R-1/R-2). WP-D.2 is now DONE (the healthy partial-move verdict
> cells are pinned by `tests/cli_partial_move_verdict_cells.rs`; see
> `AO-OWNERSHIP-PROGRAM-01-WP-D2-VERDICT-CELLS-DETERMINATION-01.md`).
> Remaining open: R-C1, WP-I I5, O-B+1/O-B+2.
>
> UPDATE (latest): the owner rulings D-1..D-4 close R-C1 (acknowledged), WP-I I5
> (contract amended: `--force` never overrides the gate), O-B+1 (acknowledged)
> and O-B+2 (decided: stop reporting discarded work) - see
> `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`. The only remaining open item
> is the optional diagnostics-quality follow-up.
