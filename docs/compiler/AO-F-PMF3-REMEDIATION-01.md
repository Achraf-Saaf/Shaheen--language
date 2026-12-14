# AO-F-PMF3-REMEDIATION-01

**Package:** F-PMF3 (non-Copy consuming field read) — R-full remediation, plus the
drop-elaboration idempotency repair discovered while validating it.

**Base revision:** `df1efa2` (worktree `A:\wtd\wtd`, uncommitted; no git mutation performed).

**Status:** R-full implemented and verified; drop-elaboration idempotency defect
(Defect 1) repaired and verified. Two adjacent items remain (Defect 2 open,
pre-existing integration failure) and are reported, not fixed.

---

## 1. Authority and scope

Owner decision (recorded in `AO-F-PMF3-SEMANTIC-ADJUDICATION-01.md`):

- A non-Copy field read in a **consuming** position is a **partial move**.
- Implement **R-full**: retire the `lower_field_access` temporary and rely on the
  `MoveData`-derived partial-move marking (i.e. a real `Operand::Move` of the
  projected field place), rather than the V-min "marker-only" variant.
- Projection-read hosts in scope: **Bind / Assign / Return**. The StructField
  host (option 3 — routing struct-literal field values through
  `lower_consuming_expression`) was **not** selected.

Binding constraints honoured throughout:

- No change to `Accept` / `Reject` / `Unavailable` semantics, the `Unavailable`
  cap, verdict precedence, or any gate obligation/diagnostic format.
- No git mutation (`reset`/`clean`/`stash`/`commit`/`add`/`checkout`/`switch`/`rebase`).
- Preserve all other uncommitted work.
- New code and comments are ASCII-only.
- No new false `Accept` of invalid programs; no new false `Reject` of valid programs.
- Semantics are not decided by intuition or to make a test pass.

---

## 2. Changes

### 2.1 R-full lowering — `src/ast_to_mir.rs`

- **FieldAccess pre-check** at the top of `lower_consuming_expression`
  (~L2070-2095): when a consuming field read `obj.field` is lowered and
  `semantic.move_fact_for_span(&fa.span)` exists and `projected_move_place`
  resolves a place for it, the base local is removed from `moved_locals`, a
  canonical `MirMoveRecord { place: obj.field, ty: field_ty, location, terminal,
  fact }` is emitted, and the result operand is
  `Operand::Move(field_ty, Place::Local { local: base, projection: [Field(idx)] })`.
  The MIR for `z = n.field` is therefore
  `Assign(Local{z}, Use(field_ty, Move(field_ty, Local{n,[Field(0)]})))` — a real
  partial move of the field place, not a whole-local move of `n`.
- **`projected_move_place`** helper (~L2156-2186): requires `fa.object` to be a
  plain `Identifier`; resolves the struct via `lookup_by_name` with the
  `\u{0647}` -> `\u{0629}` fallback; returns
  `Place::Local { local: base, projection: [Field(idx)] }`. Every other shape
  returns `None` (fail-closed).
- `lower_field_access` no longer un-moves the base local (the consuming path is
  now handled by the pre-check above).

### 2.2 Projection-guarded whole-local move recording — `src/nll.rs`

- `nll::validate_moves` is projection-blind (`HashMap<LocalId, Location>`), so a
  new helper `record_whole_local_move` guards **every** insert site with
  `place.projection().is_empty()`. Only whole-local moves are recorded there;
  projected moves are delegated to polonius and the ownership Gate. Routed sites:
  `record_moves_in_rvalue` (~L781-823) and both terminator-argument sites
  (~L893, ~L910).

### 2.3 Drop-elaboration idempotency repair — `src/drop_elaboration.rs`

While validating R-full, the fixture `partial_then_scope_exit` exposed a
**residual-field leak**: the shipping MIR kept only the temp drop and silently
lost the drop of the struct's non-moved field. Root cause is a
non-idempotent `elaborate_drops` (run twice: once at `ast_to_mir.rs:595`, again
inside `borrow_check.rs:906`). Two coordinated, minimal repairs were made.

**Fix A — a `Drop` is a consumer, never a move (`collect_init_states`).**
The `Instruction::Drop(place, _)` arm previously called `mark_field_moved` for
every `Projection::Field` in the dropped place. That inferred "this field was
moved out earlier" from the mere presence of an already-emitted Drop. Field-level
"moved out" state is established **only** by real moves (the `Assign` arm and
`MoveData`); it is never inferred from observing a Drop. The loop was removed;
the maybe-init flag logic is unchanged.

*Why this matters:* on the second pass `collect_init_states` read the residual
projection drop emitted by the first pass as proof that the field had been moved
out; the `Open` expansion then skipped re-emitting it and the destruction was
silently deleted (leak, no UAF/double-drop). The Gate reported `Satisfied`
because the *remaining* schedule was internally consistent — consistency is not
exhaustiveness.

**Fix B — point-aware `Open` (`drop_style_at`).**
`drop_style_at` returned `Open` unconditionally for any partially-moved local,
ignoring the per-point whole-local state. The drop schedule intentionally
contains redundant whole-local drop sites (body scope exit + cleanup/return
block + `insert_automatic_drops` last-use). For whole locals the redundancy is
collapsed because a `Drop` marks a simple place `Uninit` and later sites become
`Dead`. For a partially-moved local the unconditional `Open` defeated that
collapse, so every site re-expanded and re-emitted the same residual.

Fix B makes the `Open` decision point-aware: if the local is partially moved but
the per-point whole-local state is `Uninit` (the residual was already consumed on
every path reaching this point), the site is `Dead`; otherwise it is `Open`.
This is strictly a "do not destroy what is already gone" refinement — it cannot
cause a double drop, and (since `Uninit` only arises from a join of `Uninit`
paths) it cannot skip a destruction that is live on any path.

**Rejected alternative.** A blanket "pass projection drops through unchanged on
the second pass" was explicitly rejected by the owner: it hides the duplication
in one test while risking a real leak, and it does not address the meaning error
(Fix A). Fix A + Fix B instead keep exactly the semantically-required residual
destruction and derive the decision from the ownership contract (value
availability), not from drop identity heuristics.

---

## 3. Correctness argument

Ownership contract invariant **I3** (already in the codebase): *destruction
consumes its place*. Consequences used here:

1. Seeing a `Drop(p.field)` instruction does not imply `p.field` was moved out;
   only an actual move (`Operand::Move` of a projected place, tracked by
   `MoveData`) does. Hence Fix A.
2. A site whose target is already consumed on every incoming path must not
   destroy it again; the per-point whole-local state is the authority for
   "already consumed", so the `Open` (field-by-field) expansion must be gated on
   it. Hence Fix B.

Together they make `elaborate_drops` idempotent on the shipping pipeline:

- Pass 1 (input = lowered MIR with redundant whole-local drops) collapses the
  redundant sites to `Dead` and emits exactly one residual projection drop.
- Pass 2 (input = pass-1 output) sees only the residual projection drop, does not
  infer a move from it, and re-emits the same single residual drop.

No Accept/Reject/Unavailable decision, cap, precedence rule, or gate format was
touched; both fixes live entirely in the drop-style decision.

---

## 4. Evidence

### 4.1 Case matrix

Test fixtures under `A:\opencode_tmp\pmf3\`. Verdicts (OPT build; identical with
`SHAHIN_NO_MIR_OPT=1`):

| Case | Fixture | Before | After |
|------|---------|--------|-------|
| A | `read_fld_str`    | Accept | Accept |
| B | `read_fld_num`    | Accept | Accept |
| C | `read_fld_twice`  | Reject (front-end `E40001`) | Reject (front-end `E40001`) |
| D | `read_two_fields` | Accept | Accept |
| E | `read_fld_then_whole` | Reject (front-end `E40001`) | Reject (front-end `E40001`) |
| F | `whole_move`      | Accept | Accept |
| G | `ret_fld_str`     | Accept | Accept |
| H | `structfield_ident` | Reject (`OGA-UAM`/`OGA-MOVE` false-Copy) | Reject (unchanged) |
| I | `structfield_fld`   | Reject (`OGA-UAM`/`OGA-MOVE`/`OGA-DROP`) | Reject (unchanged) |
| J | `arg_fld_str`       | Reject (`OGA-DROP` MISSING-DROP) | Reject (unchanged) |
| K | `read_fld_reinit_dest` | Accept | Accept |
| L | `read_after_whole`  | Reject (front-end `E30003`) | Reject (front-end `E30003`) |
| M | `read_fld_copy2`  | Accept | Accept |
| + | `ret_fld_multi` | Accept | Accept |
| + | `partial_then_scope_exit` | Accept *(silent residual leak)* | Accept *(residual dropped)* |
| + | `partial_then_bare_return` | Accept | Accept |
| + | `read_fld_reinit_whole` | Reject (`OGA-UAM`/`OGA-MOVE`) | Reject (unchanged) — Defect 2 |
| + | `ident_move_after_reinit` | Accept | Accept |

No verdict changed. The only behavioural change is inside the `Accept` case
`partial_then_scope_exit`, from a leaking schedule to a correct one.

### 4.2 `partial_then_scope_exit` — the leak, before and after

Program: a 2-field struct `m { field: text, field2: text }`; `n = m{...}`;
`z = n.field` (partial move of field 0); function end.

**Before (baseline).** First pass expanded the redundant whole-local drops of
`n` into residual drops, and the second pass deleted them all:

- MID drops (after pass 1): `Drop(Local0.[Field1])` x3 (body stmt 6, cleanup
  stmt 1, cleanup stmt 2).
- FINAL drops (after pass 2): **none**. Only `Drop(Local1)` (the temp `z`)
  survived.
- Gate records: `drop_records=1` (`Local1` only); `OGA-DROP` = Satisfied
  ("1 drop site") — the leak was invisible to the gate.

**After (Fix A + Fix B).**

- MID drops (after pass 1): exactly one `Drop(Local0.[Field1])` (body stmt 6);
  the two redundant cleanup sites resolved to `Dead` and were removed.
- FINAL drops (after pass 2): `Drop(Local1)` (stmt 4) **and**
  `Drop(Local0.[Field1])` (stmt 6) — unchanged from MID (idempotent).
- Gate records: `drop_records=2` (`Local1` stmt 4; `Local0.[Field1]` stmt 6),
  `move_records=1` (`Local0.[Field0]` stmt 3, fact 0).
- Gate obligations: `OGA-DROP` Satisfied ("2 drop site(s) verified ... no
  double-drop and no missing drop"); `OGA-DBLFREE` Satisfied.

### 4.3 Idempotency

`elaborate_drops` mid-pipeline output equals its final output structurally for
the repaired case: the drop set is `{ Local1@b0s4, Local0.[Field1]@b0s6 }` after
both passes (the final pass additionally mints the committed `DropId`). No drop
is added by the first pass and removed by the second, and none is duplicated.

Gate-record dump for the repaired case (`--dump-gate-records`):

```
fn=w_foo locals=2 blocks=1 drop_records=2 move_records=1
DROP  place=Local{local:1, projection:[]}            ty=7  block=0 stmt=4  fact=None
DROP  place=Local{local:0, projection:[Field(1)]}    ty=17 block=0 stmt=6  fact=None
MOVE  place=Local{local:0, projection:[Field(0)]}    ty=7  block=0 stmt=3  fact=Some(FactId(0))
```

### 4.4 Optimizer-mode parity

Every fixture was run twice, with and without `SHAHIN_NO_MIR_OPT=1`. All verdicts
are identical between the two modes. The only record differences are block-id
renumbering performed by the optimizer (e.g. a cleanup block that is `block=2`
in OPT is `block=1` in NOOPT); drop/move places and statement indices agree.
This is the same OPT/NOOPT relationship as at baseline.

### 4.5 Drop-site counts (sanity)

Correct destruction counts after the repair (from the gate reports):

| Fixture | Drop sites | Interpretation |
|---------|-----------|----------------|
| `read_fld_str` | 1 | only the moved-out field (temp) |
| `read_two_fields` | 2 | both fields moved out |
| `read_fld_copy2` | 1 | only the string field (number field needs no drop) |
| `partial_then_scope_exit` | 2 | temp + residual field |
| `partial_then_bare_return` | 2 | temp + residual field |
| `ret_fld_str` / `ret_fld_multi` | 0 | struct returned whole (no local drop) |

### 4.6 Test parity

- `cargo test --lib`: **1761 passed; 28 failed; 7 ignored** — byte-identical to
  the pre-existing baseline. The 28 failures are exactly: 25
  `ownership_gate::tests::*`, 2 `lexer_audit::*`, 1 `arena_to_mir::tests::*`.
  **Zero** `drop_elaboration` failures (all AO-DROP-SCHEDULE-FIX-01 regression
  tests and `open_partial_move_remains_final_state_based` still pass).
- `cargo test --test cli_drop_loss_injection`: **1 passed, 1 failed** — identical
  to baseline (see section 6.2). The failure is at the *baseline* assertion and is
  pre-existing; it is not caused by this remediation.

---

## 5. Deviations

### 5.1 Cases C and E reject via the front-end, not the Gate

The adjudication report (`§12.1`) framed cases C (`read_fld_twice`) and E
(`read_fld_then_whole`) as Reject. They are Reject, but via the **front-end**
`E40001` ("use after move") emitted by polonius, which preempts the Gate
(`session.diagnostics.has_errors()` -> `exit(1)` before the Gate runs —
`main.rs` ~L2180). The Gate itself is never reached for these fixtures, so no
`OGA-UAM` diagnostic is produced for them.

The substantive requirement — a genuine Reject that is not a false-Copy — is met.
The deviation is that the rejecting authority is the front-end polonius
projection-aware checker, not the Gate. This is a pre-existing pipeline ordering,
not introduced here.

> UPDATE (CLOSED): the boundary was ratified as **NOT A DEFECT** (B1-B4):
> place-level use-after-move is owned by the front-end borrow_check / Polonius
> layer, pre-gate; the gate keeps obligation-level checks. See
> `AO-F-PMF3-CE-BOUNDARY-DETERMINATION-01.md`.

### 5.2 Cases H and I were not changed

`§12.1` requires H (`structfield_ident`) and I (`structfield_fld`) to change from
Reject. That requires the **StructField host** (option 3): routing struct-literal
field values through `lower_consuming_expression` so a fact-carrying FieldAccess
is served. Option 3 was **not** authorized, so this package does not meet `§12.1`
on H/I. They remain Reject (false-Copy via `OGA-UAM`/`OGA-MOVE`, plus
`OGA-DROP` MISSING-DROP for I). This is a scope deviation, reported for a decision.

> UPDATE (CLOSED): option 3 was subsequently authorized, implemented and
> verified; H/I now Accept. See
> `AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md`.

---

## 6. Discovered adjacent defects (not fixed)

### 6.1 Defect 2 — false-Move / orphan record after whole-struct re-init (open)

Fixture `read_fld_reinit_whole`:
`n = m{field:".."}; z = n.field; n = m{field:".."}; w = n.field;`
(partial move of field 0; whole-struct re-init; partial move of field 0 again).

Verdict: Reject via `OGA-UAM-FALSE-MOVE` / `OGA-MOVE-FALSE-MOVE` (operand
`Move(Local0.[Field0])` at block 0 stmt 7 has no carrier record; the record at
stmt 8 is orphaned).

Root cause (from a LOWER dump): the assignment path emits a
`Drop(Local0, [])` which `nll::insert_automatic_drops` later **removes**,
shifting subsequent instructions by -1. The move record keeps its lowering-time
location (stmt 8) while the operand moved to stmt 7, producing the off-by-one
record/operand mismatch. The identifier analogue `ident_move_after_reinit`
retains its drop and therefore Accepts.

This is pre-existing (present before this package), newly *reachable* because
R-full now produces fact-carrying projected moves at these sites. It is a
record<->location synchronization defect (the "1B" class) and is **not** fixed
here. Needs separate authorization; it touches the move-record-location pipeline,
not the drop contract.

### 6.2 Pre-existing integration failure — `cli_whole_block_drop_loss_is_unavailable_and_reported`

`tests/cli_drop_loss_injection.rs::cli_whole_block_drop_loss_is_unavailable_and_reported`
fails at its **baseline** assertion (`baseline must Accept`). On `CASE_BRANCH`
(`if (1 == 1) { s = "text"; print_number(1) } return 0`) the baseline verdict is
`Reject` with `OGA-DBLFREE` Failed:

```
[DBLFREE-R3] drop of place Local { local: 1 } executes on storage the CFG
proves was never initialized on this path (never-initialized destruction, R3)
```

with the accompanying warnings `Local 1 read before being assigned at b4:0`.

**Verified pre-existing:** with both Fix A and Fix B temporarily reverted and the
compiler rebuilt, the exact same test, the exact same assertion, and the exact
same `DBLFREE-R3` failure reproduce (1 passed, 1 failed). This remediation does
not cause it and does not change it. It is a candidate false-`Reject` of a valid
program (field-scope drop placement relative to the `if` CFG), out of scope here.

---

## 7. Reproduction

Build (Windows / MSYS2):

```
set CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2
set SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm
set PATH=C:\msys64\mingw64\bin;%PATH%
cargo build            # workdir A:\wtd\wtd
```

Run a fixture (Arabic console output is garbled by `cmd`; read captured files):

```
shahin.exe A:\opencode_tmp\pmf3\partial_then_scope_exit.sha --dump-gate-report --dump-gate-records
```

`SHAHIN_NO_MIR_OPT=1` disables the MIR optimizer. `--dump-gate-report` /
`--dump-gate-records` write to stderr.

Lib tests:

```
cargo test --lib
```

---

## 8. Open items (awaiting owner decision)

1. **Defect 2** (section 6.1): authorize a fix in the move-record-location
   pipeline (record must follow the instruction after `insert_automatic_drops`
   removes a lowering-emitted drop), or accept the Reject for
   `read_fld_reinit_whole`.
2. **H/I scope** (section 5.2): authorize (or decline) the StructField host
   (option 3) to satisfy `§12.1` on H/I.
3. **Pre-existing `cli_drop_loss_injection` baseline Reject** (section 6.2):
   confirm whether this is a known pre-existing item or a new work item (it is a
   candidate false-`Reject`).
4. **Deferred packages** (unchanged, from the program state): WP-ARENA U-1..U-5
   (now CLOSED in disposition - arena stays experimental, U-2(a); see
   `AO-ARENA-CARRIER-ADJUDICATION-01.md` section 11);
   WP-D.2 healthy partial-move verdict cells (now DONE -
   `tests/cli_partial_move_verdict_cells.rs`; see
   `AO-OWNERSHIP-PROGRAM-01-WP-D2-VERDICT-CELLS-DETERMINATION-01.md`);
   R-C1; WP-I I5; O-B+1/O-B+2 (now all CLOSED by the owner rulings D-1..D-4 -
   `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`).
