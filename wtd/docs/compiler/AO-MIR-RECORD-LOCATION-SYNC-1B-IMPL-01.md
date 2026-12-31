# AO-MIR-RECORD-LOCATION-SYNC-1B — IMPLEMENTATION EVIDENCE 01

Status: **IMPLEMENTED (increment 1 of N) — read-only evidence sealed.**
Governing contract: `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-02.md` (Rev 02).
Git: **prohibited** — all work is uncommitted in the working tree.
Owner authorization: "ابدا ... لك التفويض" (begin; explicit authorization).

---

## 1. Scope of this increment

This increment implements the **block-coordinate normalization** half of C1 —
the concrete, root-cause half:

- **C1-3** — block-id / index conflation (gaps produced by block-removing passes).
- **C1-4** — migration of location-keyed records when block ids change.

It does **not** yet implement: C1-1 (CFG edge-drop hardening), the statement-index
half of C1-4 (instruction-removing passes other than DCE), C1-6 (move preservation
across constant folding), or C2 (bounded move-record retirement). Those remain open
and are listed in §8.

---

## 2. Design decision (recorded)

Chosen: **Design C** — enforce the invariant `blocks[i].id == i` globally after every
block-mutating step, and migrate every record.

Rationale:
1. The entire codebase already assumes `id == index` (`blocks[id]`, `successors[id]`,
   `effective_record_location`). Enforcing the invariant is the **smallest change
   surface** — it touches one migration function plus its call sites, and leaves all
   ~18 consumer sites untouched.
2. Design B (opaque `BlockId` + an id→index map at every consumer) is a much larger,
   higher-risk refactor and was therefore not attempted first.
3. Design C is fully compatible with a later transition to Design B.

This decision is flagged for owner confirmation (contract Rev 02 §4.8 left B-vs-C open).

---

## 3. What was implemented (5 edits, 3 files)

### 3.1 `src/mir_canonicalize.rs`
- `renumber_blocks` is now `pub` and **migrates every location-keyed record**
  (`borrows`, `move_records`, `drop_records`). A record whose block was removed by the
  transform is **orphaned** (`statement = ORPHAN_SENTINEL`) — never silently re-pointed
  (fail-closed).  (C1-4)
- `merge_linear_blocks` now **re-anchors** records that pointed into a merged-away block:
  `block := pred_id`, `statement += base_offset` (the offset at which the target's
  instructions begin inside the predecessor). This is the **N3** countermeasure: a naive
  renumber would orphan these (their instruction still exists, relocated) and produce a
  fail-closed false reject.  (C1-4 / N3)

### 3.2 `src/pass_manager/mod.rs` (DCE pass)
- After the Stage-1A statement-index shifts and drop retirement, call
  `renumber_blocks(func)` so the DCE's Phase-1 `retain` (which removes unreachable blocks
  **without** renumbering) cannot leave id gaps at gate time. Runs strictly *after* the
  shifts, which are keyed by the pre-renumber block id.  (C1-3)

### 3.3 `src/ast_to_mir.rs` (lowering)
- After the lowering `optimize_mir(&mut func.blocks)` (which removes unreachable blocks
  before `canonicalize` runs), call `renumber_blocks(func)` so lowering output is
  self-consistent for any caller, independent of the PassManager pipeline.  (C1-3)

No verdict semantics, obligation codes, diagnostic formats, `Unavailable` cap, or
precedence were changed. No source edits outside these three files. No git operations.

---

## 4. Validation

### 4.1 Corpus A/B (the decisive test)
Because the working tree already contained the earlier Stage A/B/C ownership fixes, the
honest comparison is **pre-edit vs post-edit of this increment**, not `df1efa2`.

Two binaries were built from the *same* tree:
- **pre-edit** = Design-C edits temporarily reverted (then re-applied).
- **post-edit** = Design-C edits present.

Corpus = the 271 `reached=True` files of `corpus_sweep.blockfix.csv`.

| build      | ran | Accept | Reject |
|------------|-----|--------|--------|
| pre-edit   | 271 | 262    | 9      |
| post-edit  | 271 | 262    | 9      |

**Verdict differences (pre-edit vs post-edit): 0.**

### 4.2 Witness suite A/B (25 probes)
A1, U1–U3, C1–C3, D1–D7, E1–E3, V3–V5, T1/T2/T4/T6/T7.

**Verdict differences: 0.** All probes carry the same verdict pre-edit and post-edit.

### 4.3 Adjudication of the one `df1efa2` flip
The `df1efa2 → post-edit` sweep differs on exactly one file:
`tests/reproducers/array_borrow.sha` (`df1efa2`=Reject, post-edit=Accept).

This flip is **not** caused by this increment:
- The **pre-edit** working-tree binary already returns `Accept` for `array_borrow`
  (its block table is already dense, `idx==id`).
- `array_borrow.sha` is a **valid** program: a struct field move, then an immutable
  borrow `&ح`, then use of the (non-borrowed) result. The `df1efa2` Reject is a
  **false reject** fixed by the earlier Stage A/B/C work, not by Design C.
- Post-edit gate report: all obligations `Satisfied`; `idx==id` for every block.

⇒ **No fail-open and no new false-reject is attributable to this increment.**

### 4.4 Internal-effect evidence (the change is not a no-op)
`C2` (`uam_checked`): **pre-edit = 0 → post-edit = 2**, verdict `Reject` unchanged.
Fixing the record coordinates makes the records resolve, so the UAM scan actually runs;
the (correct) `Reject` is now produced by the genuine UAM path instead of a degenerate
path. Post-edit witness record tables (C1, C2, C3, D1–D4) are all **dense and in range**
(no `SENTINEL`, no OOR), e.g. C2 recs at `block 1 stmt 1` and `block 3 stmt 0`.

### 4.5 Build / tests / hygiene
- `cargo build --bin shahin`: OK.
- `cargo test --lib`: **1702 passed / 29 failed / 7 ignored** — identical to the current
  baseline. The 29 failures are the known pre-existing set (ownership_gate golden-fact
  tests, lexer, and one semantic-instantiation test in `arena_to_mir`); none are in
  `mir_canonicalize` / `mir_optimize` / `pass_manager`.
- `git diff --check`: exit 0.
- Line endings: `mir_canonicalize.rs` and `ast_to_mir.rs` CRLF / 0 bare LF.
  `pass_manager/mod.rs` is uniform LF, which is a **pre-existing** condition (several
  untouched `.rs` files are likewise LF per `git diff --check`).
- 29 modified `.rs` files (unchanged count relative to before this increment).

---

## 5. Risk / regression register

| id | risk | status |
|----|------|--------|
| N3 | merge/whole-block move relocates a record | **addressed** (merge re-anchor); D7 regression reproduced and then removed |
| N1 | records stale after renumber | addressed by `renumber_blocks` migration |
| N2 | invasive change surface | minimized by choosing Design C |
| — | fail-open | **not observed** (corpus 0 diffs; C2 correct reject preserved) |
| — | false reject | **not observed** (D5/D7 still Accept; D7 regression fixed) |

---

## 6. Open items (not in this increment)

1. **C1-1** — CFG hardening: `add_edge` silent edge-drop; `successors`/`predecessors`
   returning `&[]` for out-of-range. (Now that ids are dense, OOR should be impossible;
   a fail-closed assertion can be added.)
2. **C1-4 (statement half)** — instruction-removing passes *other than* DCE
   (`constant-fold`, and any instruction removal inside `optimize_mir`) still do not
   report index shifts for records.
3. **C1-6** — move preservation across constant folding.
4. **C2** — bounded identity-based `MirMoveRecord` retirement (`MoveId` + `retired`),
   memory-safe per N3.

These are required for full C1/C2 closure and for the I2 coupling invariant.

---

## 7. Files touched

- `src/mir_canonicalize.rs` — `renumber_blocks` (migration, pub); `merge_linear_blocks` (re-anchor).
- `src/pass_manager/mod.rs` — DCE pass: `renumber_blocks` after shifts.
- `src/ast_to_mir.rs` — lowering: `renumber_blocks` after `optimize_mir`.

Rollback: revert these five hunks only; no other file is affected.

---

## 8. Evidence artifacts (outside repo)

- `A:\opencode_tmp\sweep_preedit.csv`, `A:\opencode_tmp\sweep_postedit.csv` — A/B sweeps.
- `A:\opencode_tmp\ab_preedit.txt`, `A:\opencode_tmp\ab_new.txt`, `A:\opencode_tmp\ab_base.txt`.
- `A:\opencode_tmp\backup_designc\` — pre-revert backups of the three files.
