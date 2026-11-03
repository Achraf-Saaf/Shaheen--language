# AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01 -- Closure Review

Owner authorization: **P3-HI-TEST-REALIGNMENT-01** (narrow scope).

Status: **COMPLETE**. All approved changes implemented; all evidence collected.
This report is the requested closure; no new package is started.

---

## 1. Scope and change surface

In-scope file changed by this package: **`src/ownership_gate.rs`** only.

| Change | Location |
|---|---|
| Rename + reframe the former negative gate test as a positive test | `src/ownership_gate.rs:7803-7902` |
| Reframe the test's leading comment block (ASCII) | `src/ownership_gate.rs:7805-7812` |
| Update the Blocker-C header comment to state option 3 now serves the `StructField` host | `src/ownership_gate.rs:7528-7546` |
| Relabel the hand-built fixture as a model of the OLD un-executed shape | `src/ownership_gate.rs:7548-7558` |

Not changed (invariants honored):

- No gate logic changed (`OwnershipForward`, obligation checks, verdict
  precedence, thresholds all untouched).
- No `OGA-MOVE` requirement weakened.
- No other test's expectation changed.
- The independent negative test
  `path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied` is
  **unmodified**.
- No file outside the approved scope was edited (verified by modification
  timestamps: only `src/ownership_gate.rs` changed in this package).

---

## 2. Why the realignment was necessary

Option 3 (`AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01`) lowers struct-literal field
values through `lower_consuming_expression`, so the shipping MIR now EXECUTES a
`StructField` transfer as a real `Operand::Move` plus a `MirMoveRecord`.

The former test `path_b_ast_materializes_real_struct_field_move_and_rejects_unrepresented_transfer`
drove the REAL Path B pipeline on the struct-literal program and asserted the
OLD defect: that the MIR did **not** execute the transfer, therefore requiring
`OGA-MOVE != Satisfied` and `verdict == Reject`. After option 3 that premise is
false -- the transfer IS represented, the program is legal, and it Accepts. The
test therefore pinned the exact defect the fix removes. It was the **only**
lib-test consequence of option 3 (`cargo test --lib` moved 28 -> 29 failures).

---

## 3. The realigned test (final form)

`src/ownership_gate.rs:7804` --
`path_b_ast_materializes_and_represents_real_struct_field_move`.

Same source program (struct literal consuming a non-Copy `Str` local into a
struct field). Assertions:

1. `materialized == true` and the carrier records a
   `MoveTransferClass::StructField` fact.
2. The shipping MIR EXECUTES the transfer: **exactly one `Operand::Move` inside
   a `Rvalue::StructConstruct`** (a `Copy` would leave the promise unserved).
3. A `MirMoveRecord` exists for the **same place** as that operand, anchored to a
   canonical fact (`record.fact.is_some()`).
4. The Gate serves the fact: `OGA-MOVE == Satisfied`, both the `OGA-MOVE` and
   `OGA-UAM` reasons contain `0 false-Copy(s)`, and `verdict == Accept`.

The anti-vacuous property (an un-executed / unrepresented transfer must never be
`Satisfied`) remains pinned independently by the unmodified hand-built negative
test.

---

## 4. Evidence

### 4.1 Tests

```
test ownership_gate::tests::path_b_ast_materializes_and_represents_real_struct_field_move ... ok
test ownership_gate::tests::path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied ... ok
test ownership_gate::tests::path_b_ ... 6 passed; 0 failed
```

### 4.2 MIR / move-record / gate-status (cli: `--dump-gate-report --dump-gate-records`)

Case H = `structfield_ident` (whole local moved); Case I = `structfield_fld`
(source field projected).

| case | mode | verdict | move_records | record place | fact | false_copy | move_false_copy | move_unresolved |
|---|---|---|---|---|---|---|---|---|
| H | OPT | Accept | 1 | `Local { local: 0, projection: [] }` | `Some(FactId(0))` | 0 | 0 | 0 |
| H | NOOPT | Accept | 1 | `Local { local: 0, projection: [] }` | `Some(FactId(0))` | 0 | 0 | 0 |
| I | OPT | Accept | 1 | `Local { local: 0, projection: [Field(0)] }` | `Some(FactId(0))` | 0 | 0 | 0 |
| I | NOOPT | Accept | 1 | `Local { local: 0, projection: [Field(0)] }` | `Some(FactId(0))` | 0 | 0 | 0 |

Raw lines (H, OPT):

```
[GATE-REPORT] verdict=Accept
[GATE-STATS] ... false_copy=0 ... moves_classified=1 move_unresolved=0 move_false_move=0 move_false_copy=0 ... drop_gap=0 ... dblfree_gap=0 ...
[GATE-REC] fn=Some("w_foo") locals=2 blocks=1 drop_records=1 move_records=1
[GATE-REC-MOVE] fn=Some("w_foo") place=Local { local: 0, projection: [] } ty=7 block=0 stmt=3 terminal=false fact=Some(FactId(0))
```

Raw lines (I, OPT):

```
[GATE-REPORT] verdict=Accept
[GATE-STATS] ... false_copy=0 ... moves_classified=1 move_unresolved=0 move_false_move=0 move_false_copy=0 ... drop_gap=0 ... dblfree_gap=0 ...
[GATE-REC] fn=Some("w_foo") locals=2 blocks=1 drop_records=1 move_records=1
[GATE-REC-MOVE] fn=Some("w_foo") place=Local { local: 0, projection: [Field(0)] } ty=7 block=0 stmt=3 terminal=false fact=Some(FactId(0))
```

The record's `place` matches the `Operand::Move` place asserted by the positive
test (requirement: the record represents the same place, not a false `Copy`).
The driver's non-zero exit after `Accept` is the post-gate dummy-LLVM backend
phase, not a gate verdict.

#### 4.2b MIR-derived IR body (driver stdout, case H)

The driver's MIR-derived IR for the function shows the transfer executed and the
drop obligation MOVED from the source local to the destination struct field
(there is NO `shahin_free` on local 0; there is ONE `shahin_free` on the field):

```
  %heap_str_84 = call i8* @shahin_strdup(i8* %ptr_83)
  store i8* %heap_str_84, i8** %0            ; local 0 = the Str value
  %3 = load i8*, i8** %0                     ; the move source
  %4 = getelementptr { i8* }, { i8* }* %1, i32 0, i32 0
  store i8* %3, i8** %4                      ; into struct field 0
  ...
fdrop_free_9:
  call void @shahin_free(i8* %7)             ; drop on the FIELD, not the source
  br label %fdrop_skip_9
fdrop_skip_9:
  store i8* null, i8** %5
  ret void
```

There is no `shahin_str_copy` call for this program (the `declare` lines are the
fixed prelude). This corroborates `move_records=1` / `drop_records=1` and the
absence of a source-local free: ownership moved, it was not copied.

### 4.3 `cargo test --lib` vs baseline

```
test result: FAILED. 1766 passed; 28 failed; 7 ignored
```

Set-difference vs the recorded pre-existing 28-failure baseline: **IDENTICAL**
(no new failures, none removed). The 29th failure introduced by option 3 is gone.

### 4.4 Corpus (18 fixtures x {OPT, NOOPT}) vs post-D2 baseline

Exactly the 4 intended changes, all Reject -> Accept:

```
OPT   structfield_fld    Reject -> Accept
OPT   structfield_ident  Reject -> Accept
NOOPT structfield_fld    Reject -> Accept
NOOPT structfield_ident  Reject -> Accept
corpus changes: 4
```

### 4.5 Reproducers (13 fixtures x {OPT, NOOPT}) vs baseline

```
reproducer changes: 0
```

### 4.6 Binary hashes (SHA-256)

- Pre-realignment option-3 build (behavior-identical non-test code):
  `0DA92985D1360D0CFC3DBC28E14BBFFF270E05D632E66F40B3586A1A6E6227FD`
- Current build (after the test-only realignment; source edit triggered a
  relink but `cfg(test)` code is not compiled into the binary):
  `084DC56B404E95478E7E3C1B358213CF040995F1ADA7A1DAB18B2498DAFDA0FF`

The 4.2 / 4.4 / 4.5 evidence was re-collected with the current binary to confirm
the relink changed no behavior.

---

## 5. Invariants verified

- Positive and negative tests pass (4.1).
- No unrelated failures added to baseline (4.3).
- No unintended changes in the H/I matrix and OPT/NOOPT (4.4: exactly 4).
- Source/comment changes confined to the approved file (section 1).
- `OGA-MOVE` requirement unchanged; gate logic unchanged (section 1).

---

## 6. Non-claims and bookkeeping (out of scope; flagged, not edited)

1. `tests/ownership_gate_e2e_halt.rs` has 3 failing subprocess tests. This is
   **pre-existing**: the clean HEAD baseline binary
   (`A:\opencode_tmp\baseline_target\debug\shahin.exe`, 2026-10-14) reproduces
   the identical behavior (E40001 on the borrow probes; no `ACCEPT` marker for
   the simple program -- it reaches the backend `4c` marker but never prints the
   literal `ACCEPT`). Not caused by option 3. Not fixed here (out of scope).
2. Two historical docs still cite the renamed test:
   `docs/compiler/AO-DROP-SCHEDULE-FIX-CONTRACT-01.md:206` and
   `docs/compiler/AO-OWNERSHIP-SECURITY-PATH-B-MOVE-CARRIER-MATERIALIZER-EVIDENCE-REPORT.md:129`.
   Editing them was outside the realignment scope; an owner-authorized follow-up
   bookkeeping pass has since added `UPDATE` notes there (section 8).
3. `docs/compiler/AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01.md` section 4.3
   under-specified the real-pipeline test affected by option 3. An
   owner-authorized follow-up added an `UPDATE` correction note there (section 8).
4. The 28 pre-existing lib failures and the 2 pre-existing integration failures
   (`golden_test::golden_regression_llvm_tests`, `e032::authority_architecture_guard`)
   are unchanged and were previously proven pre-existing by controlled A/B.

---

## 7. Status

The final open F-PMF3 acceptance item (H/I false rejection) is closed:
`structfield_ident` and `structfield_fld` now Accept, with the transfer
represented in the MIR and the carrier, `OGA-MOVE == Satisfied`, and no false
`Copy`. The gate test that pinned the old defect is realigned, the anti-vacuous
negative test remains, and no new failures were introduced.

---

## 8. Bookkeeping applied (owner-authorized follow-up, docs only)

Scope: documentation only. No source, test, or code change; no git mutation.

1. `docs/compiler/AO-DROP-SCHEDULE-FIX-CONTRACT-01.md` -- the "must not regress"
   list now names `path_b_ast_materializes_and_represents_real_struct_field_move`
   (`:7804`) and carries an `UPDATE` blockquote explaining the rename + inverted
   expectation (line numbers noted as historical).
2. `docs/compiler/AO-OWNERSHIP-SECURITY-PATH-B-MOVE-CARRIER-MATERIALIZER-EVIDENCE-REPORT.md`
   -- the evidence-table row is retained as the historical record, marked
   *(renamed; see UPDATE note below)*, with an `UPDATE` blockquote below the table.
3. `docs/compiler/AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01.md` section 4.3 -- an
   `UPDATE` blockquote records the missed consequence (the real-pipeline test) and
   its resolution, while confirming the two hand-built tests were unaffected.

All three edits are ASCII-only. No code was rebuilt or re-tested (docs-only), so
the section 4 evidence remains current.
