# AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-SCOPE-01

Status: APPROVED and IMPLEMENTED (see the answers and results in section 9).
Source, tests, and the Stage-1A contract were changed only after the owner
approved this scope; the implementation and its acceptance run are recorded in
`AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-FIX-01.md`.

Owner directive driving this: "Defect 2 fix" is authorized, but "must be bounded
to a specific scope before any code."

---

## 1. Defect 2 restated, with durable evidence

Fixture `read_fld_reinit_whole` false-Rejects. Durable captures under
`A:\opencode_tmp\pmf3\` (`z2_OPT_read_fld_reinit_whole.txt` pre-fix,
`reissue_OPT_read_fld_reinit_whole.err` post-fix) are byte-identical:

```
[GATE-REPORT] verdict=Reject
[OGA-UAM-FALSE-MOVE]  Operand::Move(Local { local: 0, projection: [Field(0)] }) at block 0 stmt 7 has NO matching carrier move record
[OGA-MOVE-FALSE-MOVE] Operand::Move(...) at block 0 stmt 7 has NO carrier move record
[OGA-MOVE-FALSE-MOVE] move record (block 0 stmt 8 place Local { local: 0, projection: [Field(0)] }) has NO serving Operand::Move (orphan)
[GATE-STATS] ... false_move=1 ... move_false_move=2 ... drop_sites_checked=3
```

Fixture source (identifiers transcribed to ASCII; the real file uses Arabic
names, which do not affect the mechanism):

```
struct M { f: Text }
func foo() {
    n  = M { f: "a" };
    t1 = n.f;          // move of field 0 (record A)
    n  = M { f: "b" }; // reassign n (overwrite)
    t2 = n.f;          // move of field 0 (record B)
}
```

This is a legal program (the old `n` is fully moved when overwritten, so no
drop is owed; both `t1`/`t2` strings are dropped). It must `Accept`; it
`Reject`s only because record B is stale by one statement index.

### 1.1 The pre-optimizer MIR, captured read-only

`--dump-before canonicalize` (a facility of `src/main.rs:841`), block 0:

```
[3] Assign(1, use(move(0[.f0])))   <-- record A: stmt 3 == 3  (CORRECT)
[4] Assign(2, struct_construct(...))
[5] Assign(0, use(copy(2)))        <-- the reassignment of n
[6] StorageLive(3)
[7] Assign(3, use(move(0[.f0])))   <-- record B: operand at 7, record says 8 (STALE +1)
```

Record creation is index-correct (A: 3==3). Record B drifted **+1** after
creation. Reconstructing the lowering-time layout (indices 0,1,2 before A; then
`Assign(2,...)`, the overwrite drop, `Assign(0, copy(2))`, `StorageLive(3)`),
the second host was at index **8** when it was lowered, matching its record,
and is at index **7** now. So exactly one net instruction below index 8
vanished between lowering and the gate.

---

## 2. Root cause (a class, not a one-off)

Move records (`MirMoveRecord.location`) and borrow records (`BorrowData.location`)
are anchored to a `(block, statement)` **coordinate at lowering time**
(`src/ast_to_mir.rs:2085,2133`). Several **pre-optimizer** stages then rewrite the
per-block instruction vector, changing every later instruction's index, and
**none re-anchors the records**:

| Stage | Site | Position mutation |
|---|---|---|
| `nll::insert_automatic_drops` | `src/nll.rs:1427` (call `ast_to_mir.rs:592`) | **inserts** `Drop` at `last_use+1` (`:1457`), shifting later instructions **+1** each |
| `drop_elaboration::elaborate_drops` -> `elaborate_drops_in_mir` | `src/drop_elaboration.rs:747` (call `ast_to_mir.rs:595`, and a second call `borrow_check.rs:906`) | **removes** `DropStyle::Dead` drops (`:765-767`, emitted nothing) and **expands** others (1 -> 2/3/N), shifting later indices |
| `drop_elaboration::insert_drop_flag_inits` | `src/drop_elaboration.rs:868` (inside the same `elaborate_drops`) | **prepends** flag-init instructions to block 0 (`:914-916`), shifting all of block 0 |
| `MirFunction::commit_drop_schedule` | `src/mir.rs:903` (call `ast_to_mir.rs:636`) | mints `DropId`; creates `drop_records` (after the above, so it is the anchor, not a mutator of moves/borrows) |

The lowering itself also **emits** a `Drop` for an overwritten value
(`src/ast_to_mir.rs:5369-5371`); for this fixture that `Drop(0)` is later judged
`Dead` by `elaborate_drops_in_mir` and removed, one of the removals that
produces the net -1.

**Conclusion.** Records created during lowering are only coordinate-valid until
the first position-mutating stage runs. The drop pipeline runs between lowering
and the gate and mutates positions with no record maintenance. That is exactly
the "1B" record <=> location staleness class, in a pipeline region the standing
1B contract did not audit (see section 3).

---

## 3. Why the existing re-anchor machinery does not cover this

The Stage-1A contract (`MIR-RECORD-LOCATION-SYNC-CONTRACT-01.md`) blessed a
"pass-reported remap" and implemented it as:

- `MirFunction::apply_dce_index_shifts` (`src/mir.rs:437`) - applies DCE's
  per-block removed-index list to `borrows`, `move_records`, `drop_records`
  (non-terminal); removed index -> `ORPHAN_SENTINEL`.
- `mir_canonicalize::renumber_blocks` (`src/mir_canonicalize.rs:511`) - block
  renumber + record re-anchor on merge.

Callers today: `pass_manager/mod.rs:98,116` (DCE and canonicalize) only.

The contract's own pass audit (`MIR-RECORD-LOCATION-SYNC-CONTRACT-01.md`, section
6) concluded: "**Live coordinate-mutating passes: `canonicalize` and `dce` only.**"
That audit **scoped the optimizer pipeline only**. The pre-optimizer drop
pipeline (`nll::insert_automatic_drops`, `drop_elaboration::elaborate_drops` with
its two sub-mutators) is also coordinate-mutating, runs before the gate, and was
not in that table. Its `location` fields were classified "R" (rebuilt analysis,
out of scope, section 4 row 9) - true of the *analysis* structs, but the
`MirMoveRecord`/`BorrowData` *persisted records* it shifts are rows 1-2 (class I).

So section 3 is an audit-completeness finding: the mutator set is larger than the
contract recorded.

---

## 4. Proposed fix (Design C transitional, mirroring Stage 1A)

Extend the blessed "pass-reported remap" pattern to the pre-optimizer drop
pipeline: each mutating stage reports its per-block **old -> new statement index**
map, and a single shared helper applies it to the function's persisted records.

### 4.1 New shared helper

`MirFunction::apply_statement_remap(&mut self, remap: &[(BlockId, Vec<Option<usize>>)])`

- For each record in `borrows`, `move_records`, `drop_records` that is
  **non-terminal** and whose `location.block` is present in `remap`:
  - `Some(new)` -> set `location.statement = new`;
  - `None` -> set `location.statement = ORPHAN_SENTINEL` (removed instruction;
    fail-closed, reported as an evidence gap - never silently rebound, never
    proximity-matched, never reconstructed from the final MIR).
- Terminal records are skipped (their statement is re-anchored from the block's
  final instruction count by the gate, unchanged).
- Records whose block is absent are untouched.

This generalizes `apply_dce_index_shifts` from "removed indices only" to a full
old -> new map, which is required because the drop pipeline both **removes** and
**inserts** (DCE only removes).

### 4.2 Each mutator builds and applies its own map

| Stage | Map construction | Apply |
|---|---|---|
| `nll::insert_automatic_drops` | collect the planned inserts per block, rebuild once, emit `old -> new` | after rebuild |
| `drop_elaboration::elaborate_drops_in_mir` | during the existing rebuild loop, `map.push(Some(new_instructions.len()))`, or `None` when the instruction emitted nothing | at end of function |
| `drop_elaboration::insert_drop_flag_inits` | block 0: `old -> old + k` (k = inserted count) | after prepend |

Because each map is applied immediately after its own stage, no map composition
is needed and order is preserved.

### 4.3 Explicitly NOT changed

- Drop **semantics**: `drop_style_at`, `collect_init_states`, `DropStyle`
  decisions, `mark_field_moved`, the Fix A / Fix B behavior - untouched.
- `Accept` / `Reject` / `Unavailable` semantics, the `Unavailable` cap, verdict
  precedence, gate obligation/diagnostic formats - untouched.
- The gate - untouched (no gate-side re-anchoring, per the contract).
- Drop instruction placement/order in the shipping MIR - byte-unchanged; only
  record coordinates move.

### 4.4 Files

| File | Change |
|---|---|
| `src/mir.rs` | add `apply_statement_remap` (sibling of `apply_dce_index_shifts`) |
| `src/nll.rs` | `insert_automatic_drops` builds + applies its insert map |
| `src/drop_elaboration.rs` | `elaborate_drops_in_mir` + `insert_drop_flag_inits` build + apply their maps |
| `src/ast_to_mir.rs` | none (mutators self-report) |

`src/drop_elaboration.rs` is already in this package's change surface (Fix A/B);
the new hunks are separable by comment.

---

## 5. Scope options (owner decision)

- **Option 1 (recommended): apply the remap to `move_records` AND `borrows`.**
  Closes the class for both class-I records, matching what DCE already remaps.
  Slightly larger verdict surface (borrow re-anchoring could, in principle,
  change some `OGA-BORROW` verdicts - to be measured, not assumed).
- **Option 2 (minimal): apply the remap to `move_records` only.** Smallest
  surface; fixes Defect 2; leaves the identical latent staleness in `borrows`
  as a separately-tracked follow-up.

A third option, Design B (stable id travelling on the instruction), is the
architectural goal but is explicitly Stage 2 and not authorized here.

Recommendation: **Option 1**, because the same defect class will otherwise
remain live in borrows, and the mechanism is identical. If measurement shows the
borrow remap changes any verdict beyond the intended correction, fall back to
Option 2 and record borrows as an open item (no silent bundling).

---

## 6. Acceptance criteria (executable, to be run post-implementation)

| Id | Criterion | Method | Pass condition |
|---|---|---|---|
| D2-1 | Defect 2 fixed | `read_fld_reinit_whole` OPT+NOOPT | `verdict=Accept`; `false_move=0`; `move_false_move=0` |
| D2-2 | No unintended verdict change | re-run the 18-fixture corpus OPT+NOOPT | only `read_fld_reinit_whole` changes verdict (`Reject -> Accept`); all else identical |
| D2-3 | OPT == NOOPT | normalized record signature | identical for all 18 |
| D2-4 | Library suite unchanged | `cargo test --lib` | exactly the pre-existing `1761 passed / 28 failed / 7 ignored` (25 ownership_gate, 2 lexer_audit, 1 arena_to_mir) |
| D2-5 | Drop debugging intact | `cargo test --test cli_drop_loss_injection` | unchanged from P2 baseline (still the `CASE_BRANCH` baseline false-Reject) |
| D2-6 | F-PMF3 still closed | `partial_then_scope_exit` / `partial_then_bare_return` | still `Accept`, `drop_sites_checked=2` |
| D2-7 | No scaffolding | grep for temporary debug flags | empty |
| D2-8 | Determinism | `& $exe --determinism <fixture>` twice | byte-identical across runs |
| D2-9 | Unit: record follows its serving instruction | MIR unit test at the exact `read_fld_reinit_whole` shape (a move record plus an overwrite `Drop` that `elaborate_drops` removes) | record.statement == serving instruction index; the false-Move (emit/miss) imbalance is gone |
| D2-10 | Unit: no double application | run `elaborate_drops` twice (mirrors `ast_to_mir.rs:595` plus `borrow_check.rs:906`) on a record-bearing function | the record still matches its serving instruction; no double shift |
| D2-11 | Unit: orphan fail-closed | build a case where the pipeline removes the instruction a record itself points at | record set to `ORPHAN_SENTINEL`; the gate does NOT Accept (non-vacuity) |
| D2-12 | Broader corpus differential | run every `tests/reproducers/*.sha` in addition to the 18-corpus | zero unintended verdict changes; no new `Accept -> Reject` |
| D2-13 | Borrow-remap measurement (Option 1 risk) | capture `OGA-BORROW` status for every fixture before/after | any change is reported explicitly; an unintended change fails the run and triggers the Option 2 fallback |

Non-regression principle: D2-2 and D2-4 are the safety net; D2-6 proves this
change does not disturb the just-closed F-PMF3 work; D2-9..D2-11 are the
mechanism, idempotence and non-vacuity tests; D2-13 guards the newly admitted
borrow surface.

---

## 7. Risks

| Risk | Mechanism | Mitigation |
|---|---|---|
| Remap off-by-one | old -> new index arithmetic | unit test at the exact `read_fld_reinit_whole` shape; D2-2 corpus |
| Borrow re-anchor changes an unrelated verdict | borrows are gate-critical | measure (D2-2); fall back to Option 2 if so |
| Double application | a stage called twice (elaborate_drops runs twice) | each application remaps against that stage's own map, so composition is correct |
| `insert_automatic_drops` output drift | rebuild vs incremental insert | verify the rebuilt insert positions equal the current incremental ones (D2-2/D2-4) |
| Orphaned record | a non-Drop instruction removed by the pipeline | mark `ORPHAN_SENTINEL`; gate reports an evidence gap (fail-closed) |

---

## 8. Answers (owner decisions)

1. **Option 1** approved -- apply the remap to `move_records` **and** `borrows`.
2. `src/drop_elaboration.rs` **approved** for record re-anchoring only (drop
   semantics untouched).
3. The section 6 acceptance set was confirmed **sufficient**; D2-8..D2-13 were
   added per the decision.

Implementation followed these answers. See section 9 for results.

---

## 9. Implementation result

Status: IMPLEMENTED; D2-1..D2-13 all run and passing (with two documented
caveats). Full report: `AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-FIX-01.md`.

Summary:

- Defect 2 corrected: `read_fld_reinit_whole` now `Accept`s (OPT and NOOPT),
  `false_move=0`, `move_false_move=0`; its second move record follows its serving
  instruction (`stmt=7`, was stale `stmt=8`).
- No unintended verdict change across the 18-corpus: exactly one verdict change,
  the intended `read_fld_reinit_whole Reject -> Accept`. (`read_after_whole` is a
  legitimate FRONT-END `E30003` use-after-move rejection, byte-identical
  before/after, and never reaches the gate.)
- `cargo test --lib`: `1765 passed / 28 failed / 7 ignored` (the 28 are the
  pre-existing failures; 4 new D2 mechanism tests pass).
- 13 reproducers x {OPT,NOOPT}: zero changes vs a reconstructed pre-fix binary.
- No `OGA-BORROW`/borrow-stat changes (Option 1 held).
- The Stage-1A contract's pass audit was additively amended to record the
  drop-pipeline mutators now covered (section 6.5 in
  `MIR-RECORD-LOCATION-SYNC-CONTRACT-01.md`).
