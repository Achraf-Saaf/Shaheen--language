# AO-B1A-COPY-FIELD-READ-MOVE-MARK-CLOSURE-01 -- verification report

**Date:** 2026-10-22.
**Scope paper:** `AO-B1A-COPY-FIELD-READ-MOVE-MARK-SCOPE-01.md` (approved
2026-10-20).
**Target file:** `src/drop_elaboration.rs` (only file changed by B1a).
**Status:** **CLOSED -- MEASURED, EXECUTION UNVERIFIED** (owner ruling
`AO-B1A-OWNER-CLOSURE-01.md`, 2026-10-22). The measurement record in sections
1-12 is unchanged from the report as first delivered. Section 13 is the closure
annex: it records the five closure conditions, where each one is evidenced, and
the exact scope of what the evidence does and does not establish. Nothing in
this document claims runtime verification.

Everything below is measured, not asserted. Command lines, hashes and artefact
paths are given so any number can be re-derived.

---

## 1. What exactly was compared

The A side must differ from the B side by the B1a predicate *only*. The two
compiler binaries were built from the same tree with exactly one token
reverted:

```
A:  if let Operand::Copy(_, base_place) = object   (pre-B1a)
B:  if let Operand::Move(_, base_place) = object   (post-B1a)
```

| item | value |
|---|---|
| B source (current tree) | 99,303 bytes, CRLF 2,237, lone LF 0, BOM no, non-ASCII bytes 259 |
| B sha256 | `c257d0697feb4846809a8c80977cbec451f090ed499fe69485ce86d508ca5fa0` |
| A source (token reverted) | sha256 `eaa9cde1b14a416251b5db2e33a3366ea53c3cc1318e8d5ecf60523915196d5d` |
| byte difference footprint | 3 byte positions (`M`/`C`, `v`/`p`, `e`/`y`), same length |
| A binary | 10,028,544 bytes, sha256 `F2FB8EBEDCADF324DFB5C546A96BEE035C4363E1DE3CA39D42987CCDFCDCEC19` |
| B binary | 10,028,544 bytes, sha256 `121171C28113E574041495AAEA991D576EC2BD610F5675206688A4CC4B3F0F21` |
| build command | `powershell -File A:\Temp\sh_build.ps1 -Cmd "cargo build"` -> exit 0, twice |

Comments and `#[cfg(test)]` code do not enter the compiler binary, so the A
side is a faithful pre-B1a binary. The source tree was restored to B after
each A build and re-hashed (`matches_backup True`).

---

## 2. V1 -- unit level

`cargo test --lib drop_elaboration::`  ->  **32 passed, 0 failed, 0 ignored**.

The B1a test asserts both directions of the predicate in one test
(`test_copy_field_read_does_not_mark_field_moved`, `drop_elaboration.rs:1459`):

* READ host (`Operand::Copy`): local not in `partially_moved_locals`,
  `field_init_states[(0,0)] != Uninit`, `drop_style(0) == Static`;
* CONSUME host (`Operand::Move`): local *is* partially moved,
  `field_init_states[(0,0)] == Uninit`, `drop_style(0) == Open`.

Full library suite, both binaries, same test list (1,835 tests):

| build | passed | failed | ignored | failing tests |
|---|---|---|---|---|
| A (pre-B1a) | 1,822 | 6 | 7 | 4 x `tests::test_array_*` + the 2 B1a tests |
| B (post-B1a) | 1,824 | 4 | 7 | 4 x `tests::test_array_*` |

The set difference is exactly the two B1a tests. No other test changes state
in either direction. The 4 `test_array_*` failures are pre-existing and are
not caused by B1a (they fail identically with the pre-B1a token); see
section 9.3.

### 2.1 Premise change disclosure (required by the owner's rule)

`test_partial_reinit_from_collect_init_states` step 2 previously *encoded the
defect*: it built a `FieldAccess` whose object was `Operand::Copy` and then
asserted that the field had been moved out. Under the corrected semantics the
same intent (a real consume marks the field moved) is expressed through the
consume host:

```rust
// before: object: Operand::Copy(struct_type_id, Place::local_only(0))
// after : object: Operand::Move(struct_type_id, Place::local_only(0))
```

The assertions of that test are unchanged. The read case is now covered
explicitly and negatively by the new test. No assertion was weakened to make
a test pass; on the A build both B1a tests fail, which is the intended
differential.

---

## 3. V2 -- the pinned rows (scope paper section 3)

`--dump-gate-report` on both binaries, same working directory:

| row | file | verdict A -> B | OGA-DROP | drop_sites | dblfree_sites | drop_violation | dblfree_violation |
|---|---|---|---|---|---|---|---|
| 1 | `compiler/combined.sha` | Reject -> Reject | Failed -> Satisfied | 367 -> 434 | 407 -> 474 | 11 -> 0 | 0 -> 0 |
| 2 | `compiler/lexer_state.sha` | Reject -> Reject | Failed -> Satisfied | 10 -> 15 | 11 -> 16 | 4 -> 0 | 0 -> 0 |
| 5 | `tests/basics/test_minimal_kaf.sha` | Reject -> Accept | Failed -> Satisfied | 1 -> 2 | 1 -> 2 | 1 -> 0 | 0 -> 0 |
| 19 | `tests/features/test_struct_ownership_full.wtd` | Reject -> Accept | Failed -> Satisfied | 1 -> 2 | 2 -> 3 | 1 -> 0 | 0 -> 0 |
| 23 | `tests/fixtures/ownership_valid_struct_move.wtd` | Reject -> Accept | Failed -> Satisfied | 1 -> 2 | 2 -> 3 | 1 -> 0 | 0 -> 0 |

Rows 1 and 2 keep every other obligation unchanged (PROV / BORROW / MOVE /
UAM / NLL stay Failed or Satisfied exactly as in A); their verdict stays
`Reject`, as pinned. Rows 5, 19, 23 satisfy the pinned acceptance conditions
(`drop_sites_checked >= 2`, `dblfree_violation = 0`).

Two diagnostic-content changes on row 1, both reported for completeness:

* `GATE-INFO` lines 362 -> 382 and the retirement lines follow the new drop
  places (whole-local instead of field projection);
* the three `DBLFREE-R2` messages now name `projection: []` instead of
  `projection: [Field(n)]`. Format and counts are unchanged
  (R1 7 -> 7, R2 3 -> 3, R3 90 -> 90); only the place value in the text moved,
  because the emitted drop is now the whole local.

---

## 4. V3 -- corpus A/B, byte-level `[GATE-*]`

Every `[GATE-*]` line of both binaries compared byte-for-byte per fixture.

| quantity | value |
|---|---|
| fixtures run | 667 |
| repo fixtures | 653 (436 `.sha`, 217 `.wtd`) |
| out-of-repo probes | 14 (scratch probes in `A:\opencode_tmp\mc\probe`) |
| fixtures with no gate report | 259 |
| fixtures reaching the gate | 408 |
| harness errors | 0 |
| changed (byte-level) | 12 |
| risk flags | 0 |

Verdict distribution over the 408 reached fixtures:

| build | Accept | Reject |
|---|---|---|
| A | 382 | 26 |
| B | 388 | 20 |

The six Reject -> Accept flips are: the 3 pinned rows plus 3 scratch probes
(section 8.2). Not one repo fixture moved the other way (no Accept -> Reject
anywhere).

Risk flags are defined as: any Accept -> non-Accept, any increase of
`dblfree_violation`, `drop_gap`, `dblfree_gap`, `nll_violation`, `false_move`,
`false_copy`, `move_false_*`, `borrow_false_*`, or any increase of a
`DBLFREE-*` diagnostic count. **All zero.**

Note on the fixture count: the earlier AO-G4 record cites 665 fixtures. The
current tree holds 653 repo fixtures (the fixture set itself changed after
that record); 653 + 14 probes = 667. The difference is in the fixture set, not
in this measurement.

---

## 5. V5 -- differential counters over the whole corpus

Sums over the 408 reached fixtures:

| counter | A | B |
|---|---|---|
| borrows_checked | 46 | 46 |
| uam_checked | 66 | 66 |
| moves_classified | 66 | 66 |
| false_move / false_copy | 0 / 2 | 0 / 2 |
| move_false_move / move_false_copy | 0 / 2 | 0 / 2 |
| borrow_false_record / _promise / _identity | 10 / 0 / 0 | 10 / 0 / 0 |
| nll_checked / nll_uncovered / nll_violation | 23 / 0 / 12 | 23 / 0 / 12 |
| drop_sites_checked | 515 | 569 |
| drop_gap | 0 | 0 |
| drop_violation | 42 | 20 |
| dblfree_sites_checked | 581 | 635 |
| dblfree_gap | 0 | 0 |
| **dblfree_violation** | **97** | **97** |

The double-free counter -- the one the scope paper named as the risk to watch
-- is unchanged corpus-wide and never increases per fixture.

---

## 6. V4 -- ownership regression target

`cargo test --test test_ownership_regression` -> **6 passed, 0 failed,
7 ignored**. The pinned test
`valid_struct_move_and_field_string_move_pass_mir_nll` is not ignored and ran
green. The 7 ignored tests are the pre-existing parser gaps (reference
patterns, generics), unrelated to B1a.

---

## 7. What the emitted drops actually became

The change does not remove destruction; it moves field-level drop statements
to whole-local drop statements. Measured on the MIR dump
(`SHAHIN_DUMP_MIR_BEFORE`) of every changed non-pinned file:

`tests/reproducers/debt002_type_mismatch.sha`

```
A: 4 x Drop(Local{0, [Field(0..3)]})      B: 1 x Drop(Local{0, []})
```

`compiler/diagnostic.sha` (35 vs 71 statements)

```
A: per-field drops of Local{1,[Field(0..4)]} at each site (x2 per site)
B: one Drop(Local{1, []}) at each of the same sites
```

Same pattern on the three scratch probes: `Drop(Local{0,[Field(1)]})` becomes
`Drop(Local{0, []})` at identical statement ids, and on
`p7_read_fld_reinit_whole_owning.sha` B *adds* the drops of the local whose
field was read (the intended fix).

For `compiler/diagnostic.sha` the gate evidence is identical in A and B: same
verdict, same 9 `OGA-DROP-MISSING-DROP` diagnostic texts (compared as
multisets, 9 = 9, zero difference), same obligations, same
`dblfree_violation`. Only the two `*_sites_checked` counters differ.

---

## 8. Out-of-manifest observations (owner ruling needed)

### 8.1 Two repo rows outside the pinned manifest

| file | verdict | obligations | diagnostics | counters |
|---|---|---|---|---|
| `compiler/diagnostic.sha` | Reject -> Reject | unchanged | identical (9) | drop_sites 39 -> 19, dblfree_sites 39 -> 19 |
| `tests/reproducers/debt002_type_mismatch.sha` | Accept -> Accept | unchanged | identical | drop_sites 4 -> 1, dblfree_sites 4 -> 1 |

Mechanism: section 7. No verdict, obligation or diagnostic moved; the
`*_sites_checked` counters fall because N field-level drop statements became
one whole-local drop statement at the same site. This is the same predicate
consequence as the pinned rows, on rows the scope paper did not enumerate.

Per the scope paper's section 4 ("if any unexpected row moves, stop and
re-scope") this is reported, not silently accepted. Strictly, no *row verdict*
moved; whether a counter-only movement counts as "moves" is the owner's call.

### 8.2 Five scratch probes (not repo fixtures)

| probe | A -> B | counter/diagnostic delta |
|---|---|---|
| `p7_read_fld_reinit_whole_owning.sha` | Reject -> Accept | MISSING-DROP 1 -> 0, drop_sites 2 -> 4 |
| `p7_reinit_whole_control.sha` | Reject -> Accept | DROP-DOUBLE-DROP 1 -> 0 |
| `p8_overwrite_by_call.sha` | Reject -> Accept | DROP-DOUBLE-DROP 1 -> 0 |
| `p8_overwrite_by_move.sha` | Reject -> Reject | OGA-DROP Failed -> Satisfied, DROP-DOUBLE-DROP 1 -> 0 |
| `p8_narrow_assign_control.sha` | Accept -> Accept | `GATE-INFO` text only |

The three `DROP-DOUBLE-DROP` reports that disappear are the projection-blind
false positives already recorded in
`AO-DROP-DOUBLEDROP-REINIT-PREDICATE-READONLY-01.md`: the predicate could not
see that a whole-local re-initialisation covers the field it was tracking. With
the field no longer marked moved by a read, the re-initialisation is visible
and the false report stops. The MIR statement ids and the drop count are
identical in A and B for these probes (section 7), and `OGA-DBLFREE` stays
Satisfied with `dblfree_violation = 0` in both -- so the accept is not a
hidden double-free by the authority that checks exactly that.

These probes live outside the repository; they are evidence, not fixtures.

---

## 9. Environment and blockers

### 9.1 Build path

The earlier scratch recipe (`CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2` plus
`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`) is unusable: the dummy LLVM binaries
are 0 bytes, so linking fails. All builds here used
`A:\Temp\sh_build.ps1` (dot-sources `setup_env.ps1`, real LLVM inside the
workspace, warm default `target/`).

### 9.2 Test harness sandbox blocker (environmental, worked around)

Twelve -> eight test failures in the first full run were temp-dir creation
failures:

```
PermissionDenied, PathError { path: "A:\\Temp\\.tmpXXXXXX", Os { code: 5 } }
```

Diagnosis: the *same* test binary passes when copied out of the tree.

```
target\debug\deps\shahin-...exe            -> 8 failed (tempdir, OS error 5)
A:\opencode_tmp\shahin_test_probe.exe      -> 1 passed (same binary, same TMP)
```

Also reproduced with `--test-threads=1`, and with `TMP`/`TEMP` pointed at
`A:\opencode_tmp\tmp` and at `C:\Users\user\AppData\Local\Temp`. So it is the
execution sandbox denying directory creation to images under the repo's
`target\` directory, not a defect and not TMP-related. All suite numbers in
section 2 were taken by copying the freshly built test binary to
`A:\opencode_tmp\` and running it with the repository as working directory.

### 9.3 Pre-existing, unrelated failures

`tests::test_array_for_loop`, `test_array_full_pipeline_multi_use`,
`test_array_get_operations`, `test_array_set_get_operations` fail identically
with the pre-B1a token (verified: A run shows the same four). The assertion
message is the compiler refusing array access on resource-owning elements:

```
cannot use 'array_get' with resource-owning elements: raw read/replace does
not apply the borrow and destruction rules
```

This comes from other work in the tree, not from drop elaboration.

### 9.4 What this verification does not cover

* No program was executed. The drops are verified at MIR and gate level; the
  leak argument for the accepted rows still rests on the codegen inspection
  documented in the scope paper (`mir_to_ir.rs` deep copy) plus the gate's
  exactly-once analysis. There is no runtime leak detector yet -- that is the
  subject of the next work item.
* Accepting rows still exit non-zero after the gate (the LLVM step), so
  end-to-end compile/link/run of the three accepted rows was not exercised.

---

## 10. Change surface, re-checked

Only `src/drop_elaboration.rs` was touched:

1. `:643` predicate `Operand::Copy` -> `Operand::Move`;
2. `:635-641` the comment block that described the old premise, replaced by a
   7-line ASCII explanation of why a read is not a move;
3. `:1406-1408` the premise comment and the operand of
   `test_partial_reinit_from_collect_init_states` step 2;
4. `:1459-1528` the new `test_copy_field_read_does_not_mark_field_moved`.

Not touched: `ownership_gate.rs`, `mir_to_ir.rs`, `ast_to_mir.rs`, `mir.rs`,
`mir_optimize.rs`, `nll.rs`, `semantic_arena.rs`, `semantic/*`, `main.rs`,
`error_reporter.rs`, `diagnostic.rs`, `arena_to_mir.rs`. No gate verdict,
obligation code, obligation format, precedence or diagnostic format changed.
No Git operation was performed; the work remains uncommitted.

---

## 11. Artefacts

| artefact | path |
|---|---|
| A/B driver (corpus, byte-level) | `A:\opencode_tmp\b1a_corpus.py` |
| corpus result (JSON + log) | `A:\opencode_tmp\b1a_corpus\summary.json`, `A:\opencode_tmp\b1a_corpus.txt` |
| pinned rows, full text diff | `A:\opencode_tmp\b1a_rows.py`, `b1a_rows.txt` |
| pinned rows, compact | `A:\opencode_tmp\b1a_rows2.py`, `b1a_rows2.txt` |
| token revert/restore, hashes | `A:\opencode_tmp\b1a_prep.py` |
| MIR drop diff | `A:\opencode_tmp\b1a_one.py`, `drop_diff.py`, `mir_compact.py` |
| MIR dumps | `A:\opencode_tmp\b1a_mir\*` |
| full lib logs (A) | `A:\Temp\sh_lib_A.log` |
| test binaries used for the numbers | `A:\opencode_tmp\b1a_libtest_A.exe`, `b1a_libtest_B.exe` |

---

## 12. Verdict

B1a does what the scope paper says, on every pinned cell, with no new
double-free, no lost diagnostic, and no unrelated test movement. Two
out-of-manifest repo rows change only their drop-statement granularity, and
five scratch probes record the same granularity effect (three of them losing
known false `DROP-DOUBLE-DROP` reports).

Remaining decisions are the owner's, not the measurement's:

1. accept the two counter-only repo rows (section 8.1) and close B1a, or
   re-scope;
2. confirm that the probe movement (section 8.2) is the expected side effect;
3. commit (not done here).

Resolved by the owner on 2026-10-23: the two rows are accepted as
counter-only, the probe movement is accepted as evidence (not as a general
soundness claim), and B1a is closed under the conditions in section 13. No
commit was authorized and none was performed.

---

## 13. Closure annex (owner conditions C1-C5)

This section exists because the owner accepted the measured result while
refusing to let a successful measurement become a soundness claim. Each
condition below names the evidence, the command or artefact that reproduces
it, and the limit of what it proves.

### 13.0 Condition map

| id | condition | where evidenced | verdict |
|---|---|---|---|
| C1 | separate measured facts from analytical inferences | 13.1 | met |
| C2 | MIR comparison for the two out-of-manifest rows, proving verdict / diagnostics / obligations are unchanged | 13.2 | met, with one textual qualification (obligation `reason` strings embed the site count) |
| C3 | document the five probes individually; separate Reject -> Accept from vanished `DROP-DOUBLE-DROP` reports; do not read a vanished report as proof of no double free | 13.3 | met |
| C4 | pin A/B test results; show the four `test_array_*` failures also exist in baseline A | 13.4 | met |
| C5 | keep explicit that no-leak and no-double-free were not proven by a runtime monitor or a full program run | 13.5 | met |

Status of this document on that basis: **CLOSED -- MEASURED, EXECUTION
UNVERIFIED**. Reopening requires new evidence, not a new opinion.

### 13.1 C1 -- facts, inferences, and the scope of the hash evidence

Three distinct evidence classes appear in this report. They are not
interchangeable.

**Measured facts.** Byte-level output of a named binary on a named input, and
counts derived from that output. Everything in sections 3, 4, 5, 6 and 7 is in
this class: the `[GATE-*]` lines, the verdicts, the counters, the test
pass/fail lists, and the drop statements printed by `SHAHIN_DUMP_MIR_BEFORE`.

**Analytical inferences.** Statements about what the measured structure
*means*. The load-bearing ones are:

* "five field-level drop statements became one whole-local drop statement at
  the same site" -- this is a reading of the MIR dump, i.e. of a compiler
  representation, not of a running program;
* "the three accepted rows do not leak" -- this follows from the codegen
  inspection recorded in the scope paper plus the gate's exactly-once
  analysis. It is not an observation;
* "the vanished `DROP-DOUBLE-DROP` reports were false positives" -- this
  follows from the predicate analysis in
  `AO-DROP-DOUBLEDROP-REINIT-PREDICATE-READONLY-01.md`, not from watching a
  program run.

**Scope of the restoration hash.** `b1a_prep.py verify` reports
`matches_backup True` and the restored file's sha256 is
`c257d0697feb4846809a8c80977cbec451f090ed499fe69485ce86d508ca5fa0`. That
proves one thing: the bytes of `src/drop_elaboration.rs` after the A build are
identical to the bytes of the B backup taken before the A build. It does not
prove that any other file was unmodified, that the working tree is clean, that
the binary corresponds to the whole tree, or that the build is reproducible
from a clean checkout. The A/B isolation argument rests on a separate
measurement (the three differing byte positions and the identical file length),
not on the hash.

### 13.2 C2 -- the two out-of-manifest rows, with MIR comparison

Reproduce with:

```
python A:\opencode_tmp\mir_drops_detail.py \
    A:\opencode_tmp\b1a_mir\<name>_sha_A.mir \
    A:\opencode_tmp\b1a_mir\<name>_sha_B.mir
```

Full outputs: `A:\opencode_tmp\b1a_mir\evidence_debt002.txt` (43 lines) and
`A:\opencode_tmp\b1a_mir\evidence_diagnostic.txt` (367 lines), mirrored in
this repository as `docs/compiler/evidence/b1a/debt002_mir_drops.txt` and
`docs/compiler/evidence/b1a/diagnostic_mir_drops.txt`. Both dumps were
produced by the A and B binaries on the same source with
`SHAHIN_DUMP_MIR_BEFORE`.

#### 13.2.1 `tests/reproducers/debt002_type_mismatch.sha`

The dump holds 2 functions. Function 1 is identical in A and B (2 whole-local
drops, block 5, statements 4 and 5). Function 2 changes exactly one site:

| | block | statement | drop statements | drop records |
|---|---|---|---|---|
| A | 2 | s01..s04 | 4 x `Drop(Local{0,[Field(0..3)]})` | 4 |
| B | 2 | s01 | 1 x `Drop(Local{0,[]})` | 1 |

Same function, same block, same first statement index. No block was added or
removed. Totals for the file: drop statements 4 -> 1, drop records 4 -> 1.

Gate evidence (`--dump-gate-report`, non-INFO lines diffed):

| item | A | B |
|---|---|---|
| verdict | Accept | Accept |
| `OGA-DROP` | Satisfied | Satisfied |
| `OGA-DBLFREE` | Satisfied | Satisfied |
| diagnostics | none | none |
| `drop_sites_checked` | 4 | 1 |
| `dblfree_sites_checked` | 4 | 1 |
| `dblfree_violation` | 0 | 0 |

Qualification: the `OGA-DROP` and `OGA-DBLFREE` `reason` strings embed the
verified site count ("4 drop site(s) verified" -> "1 drop site(s) verified").
The obligation **code** and **status** are unchanged; the human-readable
`reason` text is not byte-identical because it reports the counter. This is
the only textual difference on this row. The seven-line non-INFO diff consists
of those two `reason` changes plus the `[GATE-STATS]` line.

#### 13.2.2 `compiler/diagnostic.sha`

The dump holds 14 functions. Drop statements appear in 10 of them; 4 functions
carry no drops and are identical in A and B. The change is confined to four
functions, at nine sites:

| function (MIR name) | A drops | B drops | field sites |
|---|---|---|---|
| `w_x627x636x641_x62ax634x62ex64ax635` | 7 | 3 | 1 |
| `w_x647x644_x647x646x627x643_x62ex637x627` | 15 | 3 | 3 |
| `w_x639x62fx62f_x627x62ex637x627x621_x627x644x62ax634x62ex64ax635` | 15 | 3 | 3 |
| `w_x627x637x628x639_x627x644x62ax634x62ex64ax635x627x62a` | 12 | 4 | 2 |
| six unaffected functions | 22 | 22 | 0 |
| **total** | **71** | **35** | **9** |

At each of the nine sites, the same function, same block and same first
statement index carry five field-projection drops in A and one whole-local
drop in B. Example (`w_x627x636x641_x62ax634x62ex64ax635`, block 1):

```
A  s02..s06  Drop(Local{5,[Field(0)]}) .. Drop(Local{5,[Field(4)]})
B  s02       Drop(Local{5,[]})
```

Twenty-six whole-local drops are untouched in both builds (22 in the six
unaffected functions, plus 4 inside the changed functions). Nine sites x 4
statements removed = 36 statements; 71 - 35 = 36. Drop records follow the
same numbers (71 -> 35). Consequence: the statement/record sets lose 90
entries and gain 18 (net 72), and 4 entries (2 statements + 2 records) keep
their place but shift to a lower statement index, because the collapsed block
that preceded them became shorter. Those 4 shifts are the only
`ONLY-IN-A`/`ONLY-IN-B` rows that are not part of the 5 -> 1 collapse; they
were checked by place, not by index. No block was added or removed.

Gate evidence:

| item | A | B |
|---|---|---|
| verdict | Reject | Reject |
| `OGA-DROP` | Failed | Failed |
| `OGA-DBLFREE` | Satisfied | Satisfied |
| `[GATE-DIAG]` lines | 9 | 9, byte-identical to A |
| `drop_sites_checked` | 39 | 19 |
| `dblfree_sites_checked` | 39 | 19 |
| `drop_violation` | 9 | 9 |
| `dblfree_violation` | 0 | 0 |

The 9 `OGA-DROP-MISSING-DROP` texts compare equal as multisets (9 = 9, zero
difference). As with debt002, the two obligation `reason` strings embed the
site count (39 -> 19) and therefore differ textually; codes and statuses do
not. The non-INFO gate diff is 8 lines: 2 `reason` lines, 1 `[GATE-STATS]`
line, and 2 hunks of context.

#### 13.2.3 What C2 establishes and what it does not

Establishes: on both rows, the drop-granularity change moved no verdict, no
obligation status, and no diagnostic text; the only movement is in counters
and in the counter-embedding `reason` string.

Does not establish: that the whole-local drop is *executed* the same number of
times as the field drops were, or that either build is leak-free at runtime.
Nine static sites becoming one static statement is a codegen fact; execution
counts require the observability work.

### 13.3 C3 -- the five probes, one at a time

All five are scratch files under `A:\opencode_tmp\mc\probe\`, not repository
fixtures. Gate lines below are from `b1a_A.exe` / `b1a_B.exe`; MIR counts are
drop statements (records equal statements in every case).

The probes divide into two groups that must not be merged.

**Group 1 -- verdict moved (Reject -> Accept).** Three probes.

| probe | A | B | static evidence |
|---|---|---|---|
| `p7_read_fld_reinit_whole_owning.sha` | Reject, `OGA-DROP` Failed | Accept, `OGA-DROP` Satisfied | A: `OGA-DROP-MISSING-DROP` local 0 "dropped NOWHERE and moved NOWHERE"; B: no diagnostic; drop sites 2 -> 4, drop statements 6 -> 10 |
| `p7_reinit_whole_control.sha` | Reject, `OGA-DROP` Failed | Accept, `OGA-DROP` Satisfied | A: `OGA-DROP-DOUBLE-DROP` place `Local{0,[Field(1)]}`, block 0 stmt 9, "no intervening reinit"; B: no diagnostic; drop sites 3 -> 3, drop statements 7 -> 7 |
| `p8_overwrite_by_call.sha` | Reject, `OGA-DROP` Failed | Accept, `OGA-DROP` Satisfied | A: `OGA-DROP-DOUBLE-DROP` place `Local{0,[Field(1)]}`, block 1 stmt 6; B: no diagnostic; drop sites 3 -> 3, statements 9 -> 9 |

For the first probe the B build *adds* drops (6 -> 10 statements, 2 -> 4
sites): the read no longer marks the field moved, so the local that was read
is now dropped. For the other two the statement count is unchanged: the same
number of drops, at the same places, with the whole-local place instead of a
field projection, and the projection-blind report stops.

**Group 2 -- verdict did not move.** Two probes. They are the control that
prevents "the report vanished, therefore the program is now safe" from being
read into Group 1.

| probe | A | B | static evidence |
|---|---|---|---|
| `p8_overwrite_by_move.sha` | Reject, `OGA-DROP` Failed, 3 diagnostics | Reject, `OGA-DROP` Satisfied, 2 diagnostics | the vanished diagnostic is `OGA-DROP-DOUBLE-DROP` at `Local{0,[Field(1)]}` block 0 stmt 10; the two that remain are `OGA-UAM-FALSE-COPY` and `OGA-MOVE-FALSE-COPY` (canonical move fact never carried). Drop sites 3 -> 3, statements 7 -> 7 |
| `p8_narrow_assign_control.sha` | Accept, all obligations Satisfied | Accept, all obligations Satisfied | no diagnostic in either build; `GATE-INFO` text only (drop place changed); drop sites 1 -> 1 |

`p8_overwrite_by_move.sha` is the decisive control: the double-drop report
disappears and the verdict stays `Reject` because a different, independent
obligation still fails. A vanished report therefore did not buy an accept.

**What the vanished `DROP-DOUBLE-DROP` reports do and do not prove.**

They prove that one static predicate no longer reports a conflict, and that
the drop obligation moved to Satisfied on those inputs. They do **not** prove
that the runtime performs no double free. Three reasons, all measured here:

1. The report is a static predicate over MIR places. It says nothing about
   which statements execute.
2. The double-free obligation `OGA-DBLFREE` was already `Satisfied` in A on
   all five probes (`dblfree_violation = 0` in both builds). The vanishing
   report was a drop-scheduling diagnostic, not a double-free finding by the
   authority that checks exactly-once destruction.
3. No probe was executed. There is no allocation/free trace for any of them.

Nor does the reverse hold: `OGA-DBLFREE` being Satisfied does not prove the
absence of a runtime double free, because the check is structural (every
destroy exactly-once on every structurally reachable path), not observational.

### 13.4 C4 -- pinned test evidence

Library suite, same 1,835-test list, both binaries, binaries copied out of
`target\` before running (section 9.2):

| build | passed | failed | ignored | failing set |
|---|---|---|---|---|
| A (pre-B1a) | 1,822 | 6 | 7 | `tests::test_array_for_loop`, `test_array_full_pipeline_multi_use`, `test_array_get_operations`, `test_array_set_get_operations` + the 2 B1a tests |
| B (post-B1a) | 1,824 | 4 | 7 | the same 4 `test_array_*` |

Evidence for the baseline claim: the A run's log
`A:\Temp\sh_lib_A.log` contains, with the pre-B1a binary:

```
test tests::test_array_full_pipeline_multi_use ... FAILED
test tests::test_array_get_operations ... FAILED
test tests::test_array_for_loop ... FAILED
test tests::test_array_set_get_operations ... FAILED
```

So the four failures are present in baseline A and are not attributable to
B1a. They fail with the compiler refusing raw array access on resource-owning
elements (section 9.3). The differential is exactly the two B1a tests: both
fail on A, both pass on B.

`cargo test --test test_ownership_regression`: 6 passed, 0 failed, 7 ignored,
on B; the pinned `valid_struct_move_and_field_string_move_pass_mir_nll` ran
green.

### 13.5 C5 -- explicit limits of this closure

1. **No program was executed.** Not one of the three accepted rows, and not
   one of the five probes, was compiled to an executable and run. The
   "Accept" verdicts are gate verdicts.
2. **No leak was proven absent.** The leak argument for the accepted rows is
   codegen inspection of the deep-copy path plus the gate's exactly-once
   analysis. It is an argument, not an observation.
3. **No double free was proven absent.** `dblfree_violation = 0` is a
   structural check. The runtime's own allocator tracker can observe a free of
   an untracked pointer, but today it ignores that case and no program has been
   run to trigger it.
4. **No compile/link/run path was exercised.** An attempt to produce an
   executable from this shell during the preparation of the observability
   report reached IR emission and then failed at the runtime-object step:
   `gcc.exe` cannot create a temporary file
   (`Cannot create temporary file in ...: Permission denied`, exit 3), and
   `clang.exe` fails identically on its output file (`permission denied`,
   exit 1). The full record is in
   `AO-B1A-NEXT-OWNERSHIP-OBSERVABILITY-EVIDENCE-01.md` section 5. No
   executable was produced.
5. **The hash evidence is file-local** (13.1). It does not certify the tree.
6. **Accept is not a runtime guarantee.** Under the current contract,
   `Accept` means "the gate found no counter-evidence within the proven
   static model". It does not mean "this program is memory-safe when run".

These limits are not caveats attached to a successful result; they define what
the result is. The next work item (limited ownership observability) exists
precisely to start converting (1)-(4) from argument into observation.

