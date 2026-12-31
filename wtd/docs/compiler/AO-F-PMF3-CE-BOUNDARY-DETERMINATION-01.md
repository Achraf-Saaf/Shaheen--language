# AO-F-PMF3-CE-BOUNDARY-DETERMINATION-01

**Status:** **RATIFIED (B1-B4)** by the owner. The C/E "false rejection" item is
closed as **NOT A DEFECT** (see section 10). No code change, no test change, no
git mutation.

**Question (owner, option B):** are `read_fld_twice` and `read_fld_then_whole`
(front-end `E40001`, no gate report) **false rejections**? Define the intended
boundary.

**Answer summary:** **No, they are not false rejections.** They are genuine
use-after-move errors, correctly rejected one layer earlier than the ownership
gate. Sections 4-6 give the evidence and the proposed boundary.

---

## 1. Fixtures

The two subject fixtures are D2-2 corpus program shapes. Their source uses
Arabic identifiers; the English gloss in parentheses is the equivalent shape
(the fixtures themselves are not reproduced here to keep this note ASCII-only).

```
read_fld_twice.sha   (gloss)
    struct S { f: Text }
    func foo() {
        let s = S { f: "x" };
        let a = s.f;
        let b = s.f;     -- same field twice
    }

read_fld_then_whole.sha   (gloss)
    struct S { f: Text }
    func foo() {
        let s = S { f: "x" };
        let a = s.f;
        let b = s;       -- field then whole
    }
```

`Text` is a Move class. A by-value field read of a Move-class field is a
**move of that field** (this is the adjudicated semantics; see
`AO-F-PMF3-SEMANTIC-ADJUDICATION-01.md` section 10, rejected by-value copy).

## 2. Method

Run the current binary (`A:\opencode_tmp\shahin_t2\debug\shahin.exe`, post
option 3) with `--dump-gate-report --dump-gate-records` over a family of field
read shapes, plus the two subject fixtures. Then A/B the two subject fixtures
against older builds to locate the layer.

## 3. Evidence

### 3.1 Read family on the current binary

| Fixture | Field type | Shape | Verdict |
| --- | --- | --- | --- |
| `ce_num_read_only` | Num (Copy) | one read | **Accept** |
| `ce_num_twice` | Num (Copy) | same field twice | **Accept** |
| `ce_num_then_whole` | Num (Copy) | field then whole | **Accept** |
| `read_fld_num` | Num (Copy) | one read | **Accept** |
| `read_fld_str` | Text (Move) | one read | **Accept** |
| `read_two_fields` | Text , Text (Move) | two *disjoint* fields | **Accept** |
| `ce_two_flds_then_whole` | Text , Text (Move) | two fields then whole | **E40001** |
| `read_fld_twice` | Text (Move) | same field twice | **E40001** |
| `read_fld_then_whole` | Text (Move) | field then whole | **E40001** |
| `ce_fld_reinit` | Text (Move) | read, *re-init*, read | **Accept** |
| `ce_fld_reinit_then_whole` | Text (Move) | read, *re-init*, whole | **Accept** |
| `ce_whole_then_fld` | Text (Move) | whole then field | **E30003** |

Readings:

* Every **legal** shape Accepts: Copy fields (single, twice, then whole),
  a single Move-class field read, two *disjoint* Move-class fields, and any
  shape that re-initialises the moved place before the next use.
* Every **illegal** shape Rejects: same Move-class field twice, two Move fields
  then the whole, field then whole, whole then field.
* The check is both **Copy-aware** (Num variants Accept) and
  **projection-aware** (`read_two_fields` Accepts; only the *same* field, or a
  covering whole move, conflicts).

Therefore the two subject fixtures are **genuine use-after-move of a
partially-moved place**, not false rejections.

### 3.2 The legal case still reaches the gate (boundary is intact)

`read_fld_str` (one Move-class field read, legal) Accepts *at the gate*, and the
gate sees the surviving partial move, not a fabricated one:

```
[GATE-REPORT] verdict=Accept
[GATE-STATS] ... moves_classified=1 move_false_move=0 move_false_copy=0
             uam_checked=1 drop_violation=0 dblfree_violation=0 ...
[GATE-REC-MOVE] place=Local { local: 0, projection: [Field(0)] } block=0 stmt=3 fact=Some(FactId(0))
[GATE-REC-DROP] place=Local { local: 1, projection: [] }         block=0 stmt=4 fact=None
```

So the gate still owns and clears the obligation for the legal partial move; the
front-end net catches only the *second* use.

### 3.3 Where the two subject fixtures are caught, and why

A/B over builds (same fixtures, `[OWNERSHIP GATE] REJECT` vs `E40001`):

| Build | `read_fld_twice` | `read_fld_then_whole` |
| --- | --- | --- |
| `baseline_target` (clean, 2026-10-14) | `[OWNERSHIP GATE] REJECT` | `[OWNERSHIP GATE] REJECT` |
| `p2_head_target` (clean HEAD, 2026-10-16) | `[OWNERSHIP GATE] REJECT` | `[OWNERSHIP GATE] REJECT` |
| current working tree | `E40001` (no gate report) | `E40001` (no gate report) |

`E40001` is emitted by the **Polonius engine** (`src/polonius.rs:879` and `:1012`),
reached through `borrow_check::borrow_check` at `ast_to_mir.rs:624-626`; it is a
`PoloniusErrorKind::UseAfterMove` whose message is pushed through
`emit_diagnostic`, which hard-codes `error_codes::MIR_INVALID_BLOCK` (= `E40001`)
and span `0:0` (`ast_to_mir.rs:305-315`).

Causal note (why the surface moved from gate to Polonius):

* The uncommitted place-level move work (the field-read-as-move fix that also
  makes cases A and D Accept) lowers a Move-class field read as an
  `Operand::Move` of the projected place. Polonius then sees the *first* move,
  and flags the *second* use as use-after-move.
* At clean HEAD the same field read was lowered as a `Copy` (the documented
  false-Copy defect), so Polonius saw no move; the program passed borrow_check
  and was rejected later by the gate (case C row: false-Copy 2; case E row:
  missing-drop; see `AO-F-PMF3-SEMANTIC-ADJUDICATION-01.md` section 1.2).
* This is **not** caused by the D2 record re-anchor: neither `polonius.rs` nor
  `borrow_check.rs` reads `move_records` or `MoveData`; both rebuild their fact
  database from raw MIR (`FactDatabase::build_from_mir`). The `polonius.rs`
  working-tree diff is purely mechanical (`Instruction::Drop(place)` ->
  `Instruction::Drop(place, _)`; the `DropId` change), with no logic change.
* Net effect on the *verdict*: Reject -> Reject. No legal program newly Rejects.
  The change is that the genuine error is now caught, correctly, one layer
  earlier (the gate's own move scan remains in place as a backstop).

## 4. Finding 1 - not false rejections

The rejections are correct. They satisfy the same property the hand-built
negative gate test pins: an unrepresented/again-used transfer must never be
Accepted. No `Accept`/`Reject`/`Unavailable` semantics changed; only the layer
that fires first.

## 5. Finding 2 - there are three ownership layers, not one

The front end is not a single checker. Ordered by pipeline stage:

1. **Semantic analysis** (`E30003`, `OWN_USE_AFTER_MOVE`): whole-variable
   use-after-move (e.g. `ce_whole_then_fld`).
2. **MIR borrow_check / Polonius** (stage 4b; currently surfaces as `E40001`):
   *place-level* use-after-move, which needs MIR projections (cases C/E).
3. **Ownership gate** (`OGA-MOVE` / `OGA-UAM` / `OGA-DROP`): obligation-level
   checks on programs that pass 1 and 2 (verified intact in 3.2).

The C/E subject fixtures are place-level, so layer 2 owns them.

## 6. Proposed boundary definition (for ratification)

> **B1.** Whole-variable use-after-move is owned by the front-end semantic layer
> (`E30003`).
>
> **B2.** Place-level (field/projection) use-after-move is owned by the front-end
> MIR borrow_check / Polonius layer, which runs before the ownership gate; it is
> **not** the gate's obligation. This layer is projection-aware and Copy-aware.
>
> **B3.** The ownership gate remains responsible for obligation-level verdicts
> (false-Copy clearing, `OGA-MOVE`, `OGA-UAM`, `OGA-DROP`) on programs that pass
> B1 and B2, including the *legal* partial-move case (3.2). The gate's own
> use-after-move scan remains a backstop.
>
> **B4.** A program that is illegal under B1 or B2 need not produce a gate
> report; its rejection at the front-end is the intended outcome.

Cases C and E are **B2**, not gate cases. Ratify (or amend) B1-B4.

## 7. Diagnostics-quality observations (flagged, NOT fixed)

These are real nits but are **not** false rejections and are out of this scope:

1. The Polonius use-after-move is surfaced with code `E40001`
   (`MIR_INVALID_BLOCK`), not the ownership code `E30003`
   (`OWN_USE_AFTER_MOVE`). A move error is reported as a MIR-block error.
2. Its span is `0:0` (`emit_diagnostic` default), so no source location.
3. It names the MIR local (`local_0`) via `var_names.get(..)` fallback, not the
   source identifier.

Fixing these would change the diagnostic *surface* (code/text/span) and needs its
own owner scope; recommended as a separate, low-risk follow-up.

## 8. Non-claims and residual risk

* No claim that every place-level use-after-move is caught at B2. Nested-struct
  projections, generics/monomorphisation, and loop-carried partial moves were
  **not** probed here. B2's projection handling (`places_conflict_mir`, Deep /
  Overlap) matched every shape in section 3.1, but the corner cases are unproven.
* No claim about coroutine/generator partial moves.
* No code, test, or git change was made; the section 3.3 A/B used existing build
  artifacts only.
* The 28 lib-test failures and the `ownership_gate_e2e_halt` failures are
  pre-existing and unrelated (see
  `AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md` section 6).

## 9. Ratification request

Please **ratify B1-B4 as the C/E boundary**, or amend. If ratified, the
"read_fld_twice / read_fld_then_whole = false rejection" open item closes as
**NOT A DEFECT**, and section 7 is filed as an optional diagnostics-quality
follow-up.

---

## 10. Ratification and closure

**Resolution: B1-B4 RATIFIED by the owner.** The C/E "false rejection" open
item is closed as **NOT A DEFECT**.

Closure rationale: the two subject fixtures are genuine place-level
use-after-move errors (section 3.1); the rejection is correct, only earlier
(section 3.3, Reject -> Reject, no legal program newly Rejects); and the gate's
obligation handling of the *legal* partial move is intact (section 3.2).

Carried forward (separate scopes; not part of this closure):

* **Section 7 diagnostics-quality** (Polonius UAM surfaced as `E40001` /
  `MIR_INVALID_BLOCK`, span `0:0`, MIR name `local_0`) - optional follow-up,
  needs its own bounded scope; diagnostic surface only, no verdict change.
* Section 8 residual-risk probes (nested projections, generics, loop-carried
  partial moves) remain unproven.
* The remaining open items (P2 is closed; P3 H/I is closed; WP-ARENA U-1..U-5 is
  closed in disposition; R-C1, WP-I I5, O-B+1/O-B+2) are unchanged by this note.
  (Later: R-C1, WP-I I5, O-B+1/O-B+2 are now **closed** by the owner rulings
  D-1..D-4 - `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`.)
