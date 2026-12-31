# AO-OWNERSHIP-PROGRAM-01 - WP-D.2 Verdict Cells - Determination 01

**Work package:** WP-D.2 (verdict-level partial-move cells), continuation of
WP-D "partial move / initialisation / use-after-move".
**Type:** READ-ONLY determination + evidence, plus the owner-authorized
default-path regression test (option A below).
**Date:** 2026-10-17.
**Amended 2026-11-03:** sections 3-4 describe the arena path **as it was**. The
carrier gap they record has since been closed for the depth-1 shape by
`AO-PROJECTION-MOVE-CARRIER-01` (program plan, Continuation 60). Read section 7
before relying on the divergence table in section 4.

This document answers whether WP-D.2's mandated verdict cells can be added,
where they can be added, and whether the underlying behaviour is correct.
**Outcome:** option A was authorized and implemented - the cells are now pinned
by `tests/cli_partial_move_verdict_cells.rs` (3 tests, all passing; non-vacuous
against the pre-fix binaries). (Source fixtures are Arabic Script; their exact
bytes live in the referenced `.sha` files. This document is ASCII-only by the
standing rule, so Arabic source and messages are paraphrased and cited.)

---

## 1. What WP-D.2 asks for

`AO-OWNERSHIP-PROGRAM-01-WP-D-PARTIAL-MOVE-MATRIX-01.md` section 7 defines
WP-D.2 as: a struct fixture that moves field `a` of a local `s` and then

| Cell | Program shape | Expected verdict |
|---|---|---|
| (i)  | move `s.a`, then read the **whole** `s` | **Reject** (`OGA-UAM-USE` / use-after-move) |
| (ii) | move `s.a`, then read the **unmoved** `s.b` | **Accept** |
| (iii)| move `s.a`, re-init `s.a`, then read the whole `s` | **Accept** |

Source syntax is confirmed from the F-PMF3 fixture set (field separator is the
Arabic comma, U+060C). The exact bytes are in:

* two-field shape: `A:\opencode_tmp\pmf3\read_two_fields.sha`
* field-move-then-whole-read: `A:\opencode_tmp\pmf3\read_fld_then_whole.sha`
* field re-init then whole read: `A:\opencode_tmp\wpd2\wpd2_iii_fieldreinit_then_whole.sha`

Shape (in ASCII pseudocode; `S` is a 2-field text struct, `x.f` a field read):

```
struct S { f: text, g: text }
fn foo() {
    let n = S { f: "A", g: "B" };   // init
    let z = n.f;                    // move field f
    let w = n.g;                    // (ii) read unmoved field g
    // or: let w = n;               // (i)  read whole n
    // or: n.f = "C"; let w = n;    // (iii) re-init f, then read whole n
}
```

---

## 2. Result on the default (production) path - all three cells PASS

Run with the current binary (`A:\opencode_tmp\shahin_t2\debug\shahin.exe`),
`--dump-gate-report`, CWD `A:\wtd\wtd`. Verdicts below are OPT; NOOPT parity
was checked for (iii) and matches.

| Cell | Fixture | Default path | Rejecting/accepting authority |
|---|---|---|---|
| (i)  | `read_fld_then_whole` | **Reject** | front-end Polonius use-after-move, surfaced as `E40001` |
| (ii) | `read_two_fields` | **Accept** | gate report `verdict=Accept` |
| (iii)| `ce_fld_reinit_then_whole` (whole re-init); `wpd2_iii_fieldreinit_then_whole` (field re-init) | **Accept** | gate report `verdict=Accept` |

Evidence (captured under `A:\opencode_tmp\wpd2\`):

* (ii) `read_two_fields_default.err` gate report:
  * `[GATE-REPORT] verdict=Accept`
  * `[GATE-OBL] code=OGA-UAM status=Satisfied reason=authority-grade UAM:
    2 emitted Move end-point(s) cross-checked; 0 use-after-move;
    0 false-Move(s); 0 false-Copy(s); 0 Derived-MIR resolution(s);
    0 evidence gap(s)`
  * `[GATE-OBL] code=OGA-MOVE status=Satisfied reason=2 true Move(s)
    class-verified`
  * `[GATE-STATS] ... uam_checked=2 ... false_copy=0 ... moves_classified=2`
* (i) `read_fld_then_whole_default.out` line 74 - the raw message is Arabic and
  reads (paraphrase): "use after move: 'local_0' was moved previously but you
  are trying to move it again at Location { block: 0, statement: 5 }". This is
  the Polonius use-after-move channel (see
  `AO-F-PMF3-CE-BOUNDARY-DETERMINATION-01.md`), a genuine use-after-move.
* (iii) `wpd2_iii_fieldreinit_then_whole_default_noopt{0,1}.out/.err`:
  `verdict=Accept` in both OPT and NOOPT.

Conclusion: the three WP-D.2 verdict behaviours are **correct on the default
path**. The former false-`Reject` of this shape (the F-PMF3 defect: a field
read lowered as a Copy while the authority records a Move fact) is no longer
present on the default path - cells (ii)/(iii) now Accept with 0 false-Copy(s).

---

## 3. Why the WP-D.2 cells cannot be added to the existing gate test harness

WP-D.2's cells are naturally gate tests, and the gate suite drives fixtures
through `golden_drive` / `golden_drive_ex` (`src/ownership_gate.rs:3621` /
`:3632`), which lower via **`ArenaToMir::generate_mir`** (the `--arena` path).
That path cannot express any of the three cells:

* `src/arena_to_mir.rs:1080` emits, for a projected move (a field read whose
  type is non-Copy, i.e. a move), an error whose Arabic text reads
  (paraphrase): "error: projection move from a field/element (projection move)
  is not supported in the current ownership model". This is the ratified
  "Option A - conservative rejection" policy
  (`AO-SH-OWNSEC-S6-PROJECTION-GUARD-01`): the arena path does not represent
  projected moves.
* Two distinct behaviour depending on the driver:
  * The gate **unit suite** drives via `golden_drive` (`src/ownership_gate.rs:3621`),
    which calls `ArenaToMir::generate_mir` and **discards its errors**
    (`golden_drive_ex`, `:3632`/`:3682`), then evaluates whatever MIR was
    produced. For a projected move the projection is not materialised, so the
    authority's golden Move facts have **no carriers** and the gate **fails
    closed**: `verdict != Accept`, `false_copy >= 1`, `OGA-UAM = Failed`. This is
    pinned by `wpd_d12_partial_move_missing_carrier_fails_closed`
    (`src/ownership_gate.rs:8287`), whose three fixtures are the **same shapes**
    as WP-D.2 cells (ii), (iii), (i) respectively.
  * The production `--arena` CLI treats the lowering error as **fatal** and
    aborts before the gate (observed: projection-move error, no gate report).
* Pre-existing and deliberate: an A/B against the clean baseline
  (`A:\opencode_tmp\baseline_target\...`) and the p2 HEAD build
  (`A:\opencode_tmp\p2_head_target\...`) shows the **same** CLI failure
  (projection-move error, no gate report) for `read_two_fields --arena` and
  `read_fld_then_whole --arena`. It is not introduced by the working tree.
* Consequence: the arena path can **never Accept** these cells (unit suite: fail
  closed; CLI: abort), so an `Accept` expectation for cells (ii)/(iii) is not
  expressible there.
* The existing gate tests already assert the **arena** path's rejection of the
  same shapes, e.g. `projection_move_then_use_remaining_field_is_rejected`
  (`src/ownership_gate.rs:6200-6207`, source = move field `a` then read field
  `b` - the same shape as cell (ii)) and
  `projection_move_then_reinit_field_is_rejected` (`:6209-6216`, source = move
  then field re-init - the same shape as cell (iii)). Adding "Accept" cells to
  `golden_drive` would directly contradict these.

Note: this refines the earlier explanation in
`AO-OWNERSHIP-PROGRAM-01-WP-D-PARTIAL-MOVE-MATRIX-01.md` section 4.1 (missing
carrier records). The root cause is the **same** (no carrier for a projected
move); the arena lowering error is the mechanism. The existing
`wpd_d12_partial_move_missing_carrier_fails_closed` test is the **complement** of
the new default-path test: it pins the arena fail-closed safety invariant, and
its own comment states it must be updated to assert healthy evidence "when the
arena path is completed" - which U-2(a) now says will not happen.

---

## 4. The residual path divergence (recorded, not resolved here)

For the same source shape, the two paths now differ:

| Source | Default path | Arena path |
|---|---|---|
| move `s.a`, then read `s.b` | **Accept** (cell ii) | **Reject** - fail-closed (unit suite) / abort (CLI) |
| move `s.a`, re-init `s.a`, read `s` | **Accept** (cell iii) | **Reject** - fail-closed (unit suite) / abort (CLI) |

This divergence is a **consequence of ratified decisions**, not a defect of
this investigation:

* The default path is the production path and, after the F-PMF3 fix, represents
  field reads as Moves and grades them (Accept when legitimate).
* The arena path is the experimental/test harness and, per
  `AO-SH-OWNSEC-S6-PROJECTION-GUARD-01`, conservatively rejects all projection
  moves; and per the owner's **U-2(a)** decision
  (`AO-ARENA-CARRIER-ADJUDICATION-01.md` section 11) the arena path is **not**
  being fixed.

So the arena path's rejection is *expected* under U-2(a) and the existing S6
tests remain correct **for that path**.

---

## 5. Closure (option A chosen and implemented)

**(A) Encode the cells on the default path - CHOSEN and DONE.** The owner
authorized option A. A default-path regression test was added:
`tests/cli_partial_move_verdict_cells.rs` (3 tests, end-to-end through the real
binary, in the style of `tests/cli_drop_loss_injection.rs`):

* `wpd2_move_field_then_read_whole_rejects` - cell (i) must emit
  `[errorE40001]` and must not Accept;
* `wpd2_move_field_then_read_other_field_accepts` - cell (ii) must Accept with
  `OGA-UAM` Satisfied, `false_copy=0`, `uam_checked=2`;
* `wpd2_move_field_reinit_then_read_whole_accepts` - cell (iii) likewise.

Result: `cargo test --test cli_partial_move_verdict_cells` -> **3 passed / 0
failed** (`cargo` exit 0).

**Non-vacuity.** Against the pre-fix binaries the same three programs behave
differently: `baseline_target` and `p2_head_target` both give
`[OWNERSHIP GATE] REJECT` for cells (ii) and (iii) (the false-Reject defect) and
emit no `errorE40001` for cell (i). Therefore all three tests FAIL on the
pre-fix binaries and pass only after the F-PMF3 field-read-as-move fix - the
test pins that fix rather than passing vacuously.

This is a **test-only** change: it touches no production code and no verdict,
obligation, or diagnostic.

**(B) Close WP-D.2 as substance-satisfied without a new test.** Not taken.

**(C) Amend the WP-D.2 framing.** Not taken (would contradict the "healthy
verdict" intent of D12).

---

## 6. Non-claims

* No **production** code was modified. The only code change is the new test
  file `tests/cli_partial_move_verdict_cells.rs` (option A).
* No verdict, obligation, diagnostic, or gate policy was changed.
* Section 2's default-path results are CLI-level observables; this document does
  not claim the arena path is correct (it is not, by design, for projection
  moves).
* The path divergence in section 4 is recorded for the owner; it is not decided
  here. It is not a new semantic question beyond Option A + U-2(a), but the
  owner may wish to confirm it.
* No Git mutation was performed.

---

## 7. Amendment — 2026-11-03: U-2(a) superseded, the arena carrier exists

Sections 3 and 4 are **kept as written** — they are an accurate record of the
tree on 2026-10-17, and the reasoning that led to option A was sound for that
tree. What changed is the premise they rest on: the owner's **U-2(a)** decision
("the arena path is not being fixed") was reversed by the standing repair
mandate, which completes the ownership and safety system on **both** pipelines
rather than leaving the experimental one conservatively blind.

Engine changes that decide this amendment:

* `AO-PROJECTION-MOVE-CARRIER-01` — `ArenaToMir` materialises a **depth-1**
  projected move as a real move record carrying a `Field` projection path, so a
  golden Move fact from the authority now has a carrier. The mechanism section 3
  named — the lowering error that made the CLI abort before the gate — no longer
  fires for that shape.
* `AO-DROP-ELAB-ARENA-01` — the arena pipeline runs
  `attach_struct_layouts_from_arena` → `elaborate_drops` →
  `commit_drop_schedule`, the same schedule the legacy path has always run. The
  covering root destroy of a partially-moved aggregate is rewritten into
  residual per-field/guarded drops; the ratified DBLFREE state table itself did
  **not** move.
* `AO-FIELD-STORE-DEAD-READ-01` — a field store no longer materialises a dead
  read of the cell it overwrites (that read produced a false `OGA-UAM-USE`
  reject once the carrier existed).

Resulting behaviour, measured in `src/ownership_gate.rs`
(`wpd_d12_partial_move_carrier_matrix`, driven through the *same* golden path
section 3 described, at both the raw and the elaborated stage):

| Shape | Raw lowering | Elaborated |
|---|---|---|
| move `s.a`, then read `s.b` | **Reject** — verbatim `DBLFREE-R2`, no exemption | **Accept** |
| move `s.a`, re-init `s.a`, move whole `s` | Accept | Accept |
| move `s.a`, then move whole `s` | Reject, `OGA-UAM` **Failed** | Reject, `OGA-UAM` **Failed** |

The third row is the point that keeps this honest: that Reject is now the
**ratified rule** (a whole-struct use after a partial move), not missing
evidence. Fail-closed is intact — the matrix still asserts
`false_copy == 0 && move_false_copy == 0`, `provenance_verified`, and that a
rejection cites a ratified row or a fatal lowering error, and lowering errors
are still fatal before codegen (`main.rs:1233`, then `:1254`–`:1263`, which no
`--force` bypasses).

Cells restated, per the authorization written into the old cell's own comment
("when the arena path is completed, this test must be updated to assert the
healthy evidence instead"):

* `wpd_d12_partial_move_missing_carrier_fails_closed` →
  `wpd_d12_partial_move_carrier_matrix` (table-driven, raw and elaborated).
* `tests/d2_projected_operand_backend.rs::d2_arena_still_rejects_projected_move`
  → `d2_arena_accepts_projected_move_without_a_leaked_token`: `--arena` on
  `tests/b23_probe_move.sha` now exits **0** — compiled, linked, and executed —
  with no rejection text on either stream and no invalid projected-operand
  token (witness: `.temp/probe63/b23_arena.out`, 2026-11-03).

`AO-SH-OWNSEC-S6-PROJECTION-GUARD-01` is **narrowed, not deleted**: projections
deeper than one field, and element projections, are still refused at the
transfer, pinned by `tests/arena_projection_move.rs`.

Residual this amendment opened (queued, not hidden): **`AO-ARENA-FIELD-REINIT-01`** —
CLOSED 2026-11-03 by Continuation 61. `OwnershipPass` kept its moved-field set
populated after a store re-initialised the field that had been moved out
(Arabic-script fixture: declare a local from `s.field`, then assign to
`s.field`), so the program was still refused by the analysis pass end-to-end
(`.temp/probe63/reinit.sha`, exit 1) even though the gate accepts the same shape
at the elaborated stage — a safe false reject on the experimental path, with the
fix site at `src/ownership_pass.rs::visit_infix_expression`. What landed there:
a store to the whole variable removes its `moved_fields` entry, a store to a
projected place clears exactly that field, gated on the same passing write access
that kills borrows, and the RHS is evaluated before the LHS state is touched so a
self-move (`س.الاسم = س.الاسم`) stays refused. Measured: `.temp/probe63/reinit.sha`
now exits `0` (`.temp/probe63/reinit_after.out`); the negative controls
`.temp/probe63/r2_noreinit.sha` and `.temp/probe63/r2_otherfield.sha` still exit
`1` with the moved-field message; the positive consequences
`.temp/probe63/r2_whole_assign.sha` and `.temp/probe63/r2_whole_after_reinit.sha`
exit `0`. Five new cells in `tests/arena_projection_move.rs` pin both directions.

