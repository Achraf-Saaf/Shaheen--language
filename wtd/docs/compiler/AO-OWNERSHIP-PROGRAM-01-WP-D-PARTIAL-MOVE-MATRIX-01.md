# AO-OWNERSHIP-PROGRAM-01 — WP-D Partial-Move / Re-init / Use-After-Move Matrix — Increment 01

Status: **CLOSED** — increment 1 (lattice level) closed; WP-D.2 (verdict level) is
now pinned by `tests/cli_partial_move_verdict_cells.rs` on the default path
(see `AO-OWNERSHIP-PROGRAM-01-WP-D2-VERDICT-CELLS-DETERMINATION-01.md`).
**Amended 2026-11-03:** section 8 resolves the open carrier question in 4.1.
Package: WP-D "partial move, initialisation / re-initialisation, use-after-move"
Governing contract: `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-02.md`, program plan
`AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` §3.D
Predecessor: `AO-OWNERSHIP-PROGRAM-01-WP-H-OPTIMIZER-SOUNDNESS-CLOSURE-01.md`
Scope of change: **tests only** — `src/dataflow.rs`

---

## 1. Authority and scope

WP-D is a **verification** package at the lattice level. Partial-move state is
tracked by the generic dataflow infrastructure in `src/dataflow.rs`
(`PlaceState { Init, Moved, Dropped, PartiallyMoved }` keyed by *canonical Place
= root local + projection path*). As the module header states (AMEND-A/AMEND-B/
AMEND-C), that module is **infrastructure, never an authority**: it produces
abstract states and a fixpoint, and never a verdict.

The verdict channel for these states is **OGA-UAM** in the ownership gate
(`OGA_UAM_USE`, `OGA_UAM_FALSE_MOVE`, `OGA_UAM_FALSE_COPY`, `OGA_UAM_UNRESOLVED`,
`OGA_UAM_DERIVED`). WP-D increment 1 therefore closes the **state matrix**; the
verdict matrix is WP-D.2.

Nothing in this increment changes any production code, any verdict, any
obligation, or any diagnostic.

---

## 2. The matrix

| Cell | Scenario | Authoritative expectation | Status |
|------|----------|---------------------------|--------|
| D1 | `s = init` | `s = Init` | pre-existing (`e2`) |
| D2 | `dest = move(s.a)` | `s.a = Moved`, `s.b = Init`, `s = PartiallyMoved` | pre-existing (`e2`); "preserved simultaneously" (`test_partial_move_preserved_simultaneously`) |
| D3 | re-init the **moved field**: `s.a = v` | `s.a = Init`, `s = Init` | **NEW** `wpd_d3_reinit_moved_field_restores_projection_and_root` |
| D4 | move **every** field individually | every field `Moved`; root `PartiallyMoved` (conservative) | **NEW** `wpd_d4_move_all_fields_leaves_no_init_field` |
| D5 | whole-place move then whole-place re-init | `s = Init` (lossless) | **NEW** `wpd_d5_whole_move_then_whole_reinit_is_lossless` |
| D6 | second move of the same place | place stays `Moved` (idempotent) | **NEW** `wpd_d6_double_move_stays_moved` |
| D7 | **read** (`Copy`) of a moved place | stays `Moved` — never revived | **NEW** `wpd_d7_copy_read_after_move_does_not_revive` |
| D8 | nested projection move / re-init | per-projection subtree states | pre-existing (subtree reset covered by `e3_snapshot_reinit_resets_subtree`) |
| D9 | drop one field of a partially-moved struct | that field `Dropped`, moved field `Moved`, root `PartiallyMoved` | **NEW** `wpd_d9_drop_field_of_partially_moved_struct` |
| D10 | **whole-place use after move → verdict** | Reject (`OGA-UAM-USE`) | pre-existing, **passing**: `ac_uam_reuse_of_moved_string_rejects_with_oga_uam` |
| D11 | **re-init → verdict** | `OGA-UAM` Satisfied, 0 use-after-move | pre-existing, **passing**: `ac_uam_reinitialized_source_is_not_flagged` |
| D12 | **partial (field) move → verdict** | fail-closed: never Accept while a golden move fact lacks a carrier | **NEW** `wpd_d12_partial_move_missing_carrier_fails_closed` (characterisation, 3 fixtures) — **replaced 2026-11-03** by `wpd_d12_partial_move_carrier_matrix`; see section 8 |

### Design notes

* **D4** records a deliberate, safe asymmetry: the lattice **cannot** distinguish
  "every field moved" from "some field moved" — the root is the conservative
  join of its fields, so it is `PartiallyMoved` in both cases. This is correct
  for the gate (both are non-usable as a whole) and is asserted explicitly so a
  future "optimisation" that promotes it to `Moved` cannot pass unnoticed.
* **D6** asserts only the *lattice* property. The *legality* of a second move is
  the gate's concern (`OGA-UAM-USE`), not the lattice's — by design (AMEND).
* **D7** is the lattice-level counterpart of use-after-move: a plain read must
  never clear `Moved`. `OwnershipAnalysis::apply_operand` transitions state only
  for `Operand::Move`, which is exactly what makes this hold.

---

## 3. Result of the investigation

**No production defect was found in these cells.** Every new test passed on the
first run against the unmodified lattice, i.e. the six NEW cells are
**verification / regression guards**, not fixes. That is a positive result and is
recorded as such: the mandated matrix is *already* implemented correctly at the
state level, and this increment converts that into reproducible evidence.

What remains genuinely unproven is narrower than expected:

1. **D12** — the partial-move verdict cells are now **characterised**: the
    verdict-level UAM channel is proven for whole-place moves and field stores
    (D10/D11, `ac_uam_field_store_lhs_host_is_carrier_lowered`), and the
    partial-move path is proven **fail-closed** (§4.1). What is *not* yet proven
    is the *healthy* partial-move verdict (read root ⇒ Reject; read unmoved field
    ⇒ Accept; re-init ⇒ cleared), because the arena path currently cannot produce
    the carrier evidence for it.
2. The **arena-path borrow gap** (§4), which blocks the borrow/NLL/provenance
    fixture tests — but *not* the move/UAM ones, which pass.

---

## 4. Blocking finding — the ArenaToMir evidence carrier is incomplete

While preparing the verdict-level matrix (WP-D.2) I traced the 25 pre-existing
`ownership_gate::tests::*` failures and established their common root cause:

* The fixture-driven gate tests call `golden_drive(source)` →
  `golden_drive_ex` → lex → parse → normalize → **`ArenaToMir::generate_mir`**
  (the `--arena` opt-in path), then run the gate.
* On `BORROW_FIXTURE = "دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); }"`
  the resulting MIR has **zero borrow records** —
  `e5_borrow_has_canonical_provenance` fails at
  `assert!(total_borrows > 0, "E5: mir.borrows.len() must be > 0")`.
* Move records on the **same** path do work: `ac_uam_reuse_of_moved_string_rejects_with_oga_uam`,
  `ac_uam_reinitialized_source_is_not_flagged`,
  `ac_uam_field_store_lhs_host_is_carrier_lowered` and
  `ac_uam_unbacked_emitted_move_is_false_move_reject` all pass through the same
  `golden_drive`. The gap is specific to **borrow** records.
* Consequently `provenance_verified` (computed as `oga_07_count == 0`,
  `src/ownership_gate.rs:3495`) is **false** for a *pristine* program, and the
  gate returns `Reject` where the test demands `Accept`
  (`run_pass_accept_maps_to_success_after_dblfree_closure`: `left: Reject`,
  `right: Accept`).

So the 25 failures are one defect: **missing canonical borrow evidence on the
ArenaToMir path**, which turns a valid program into a false `Reject`. This is
pre-existing at `df1efa2`, affects a non-default path, is **not** a regression
from WP-B/WP-H+, and is **not** changed here (it is a real semantic-completeness
change that needs an owner decision — see the program plan §6 item 3).

Gate tests overall: **94 pass / 25 fail**, so the gate itself is substantially
functional; the failure is the fixture/arena-path evidence supply, not the gate
logic.

### 4.1 Partial (field) moves: golden facts with no carrier record

Probing the mandated partial-move cells (`wpd_d12_…`) produced a consistent,
reproducible result on the arena path:

| Fixture | golden move facts | carrier `MirMoveRecord`s | `false_copy` | verdict |
|---------|-------------------|--------------------------|--------------|---------|
| two fields, read `أ` then read `ب` | 2 | **0** | 2 | Reject |
| partial move, re-init `أ`, then move whole | 2 | 1 | 1 | Reject |
| partial move, then move whole | 2 | 1 | 1 | Reject |

The golden authority records a **Move** for a field read (`متغير ح = ن.أ`), but
the MIR carrier emits no matching carrier record — so `false_copy` /
`move_false_copy` rise, `OGA-UAM` and `OGA-MOVE` resolve **Failed**, and the gate
**Rejects**. This is the *same defect class* as the WP-B / C1-6 work (a committed
authority fact with no matching execution record), but in the **producer**
direction, and it is a **false-reject** source.

The gate's behaviour here is *safe* — fail-closed, it never Accepts on missing
evidence — and WP-D.2 locks that safety property in
(`wpd_d12_partial_move_missing_carrier_fails_closed`). The **root cause is not
adjudicated here**: deciding whether (a) the authority is wrong to record a field
read as a Move, or (b) the carrier is wrong not to materialise one, is a
**semantic decision** and must not be made unilaterally. It is filed together
with the arena-path borrow gap as one owner decision: *complete the `ArenaToMir`
evidence carrier.*

---

## 5. Evidence

Environment: `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2`,
`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`, host `x86_64-pc-windows-gnu`.

| Evidence | Command | Result |
|----------|---------|--------|
| WP-D matrix tests (lattice) | `cargo test --lib dataflow` | **21 passed / 0 failed** (15 pre-existing + 6 new) |
| WP-D.2 characterisation | `cargo test --lib wpd_d12` | **1 passed / 0 failed** |
| Full lib suite | `cargo test --lib` | **1729 passed / 28 failed / 7 ignored** — the 28 failing **names** are identical to the pre-WP-D baseline |
| File encoding preserved | `[System.IO.File]::ReadAllBytes` | `src/dataflow.rs` LF-only no BOM; `src/ownership_gate.rs` BOM+CRLF preserved byte-for-byte (via `repl2.ps1`) |

New tests: `wpd_d3_…`, `wpd_d4_…`, `wpd_d5_…`, `wpd_d6_…`, `wpd_d7_…`, `wpd_d9_…`
in `dataflow::tests`, plus `wpd_d12_partial_move_missing_carrier_fails_closed` in
`ownership_gate::tests`.

---

## 6. Exclusions / non-changes

* No production code changed in this increment (`src/dataflow.rs` tests only).
* No verdict, obligation, diagnostic, or gate-policy change.
* The `--arena` path is left untouched (owner adjudication pending).

---

## 7. Next

* ~~**WP-D.2 (verdict level)**~~ **DONE** — the D12 partial-move verdict cells
  are pinned by `tests/cli_partial_move_verdict_cells.rs` (3 tests, all passing,
  non-vacuous): (i) read `s` after moving `s.a` ⇒ Reject (`errorE40001`);
  (ii) read `s.b` ⇒ Accept; (iii) re-init `s.a` then read `s` ⇒ Accept. Struct
  source syntax was confirmed (fixture set) and is not guessed. The cells could
  **not** be added to the `ownership_gate` unit suite: that suite drives the
  arena path, which rejects every projected move by design (`arena_to_mir.rs:1080`,
  Option A). See `AO-OWNERSHIP-PROGRAM-01-WP-D2-VERDICT-CELLS-DETERMINATION-01.md`.
* **Arena-path borrow completeness** (owner decision, program plan §6 item 3):
  `ArenaToMir::generate_mir` emits move records but **no borrow records**, so the
  borrow/NLL/provenance fixture tests Reject a pristine program. Largest
  remaining false-`Reject` cluster (25 fixtures).

---

## 8. Amendment — 2026-11-03: section 4.1's adjudication is made, and it is (b)

Section 4.1 left a semantic question deliberately open: was (a) the authority
wrong to record a field read as a Move, or (b) the carrier wrong not to
materialise one? It is now decided as **(b)**, under
`AO-PROJECTION-MOVE-CARRIER-01` (program plan, Continuation 60; the D2
determination carries the full verdict table in its own section 7).

* The authority stays as it was. A read of an owning field out of a live struct
  (`متغير ح = ن.أ`) **is** a move; the lattice rows D3–D11 in this document are
  unchanged and still pass.
* The carrier now agrees: `ArenaToMir` emits a move record whose projection path
  is `Field`, so the golden Move facts have carriers and `false_copy` /
  `move_false_copy` resolve to **0** for the depth-1 shape. That was the missing
  half of section 4.1's "complete the `ArenaToMir` evidence carrier" filing.
* The 2-fact / 0-record row of the 4.1 table is therefore obsolete at both
  stages measured: raw lowering still **Rejects**, but now for the *ratified*
  reason — the covering root destroy is `DBLFREE-R2` with no exemption, verbatim
  — and after `elaborate_drops` + `commit_drop_schedule` (`AO-DROP-ELAB-ARENA-01`)
  it **Accepts**, because the schedule rewrote that covering destroy into
  residual per-field drops. The rule did not move; the schedule did.
* `wpd_d12_partial_move_missing_carrier_fails_closed` is replaced by
  `wpd_d12_partial_move_carrier_matrix`, exactly as the old cell's own comment
  authorized. The fail-closed invariant it existed to protect
  (*no Accept on missing evidence*) is asserted *more* strictly now: the matrix
  requires `false_copy == 0`, `move_false_copy == 0`, a carrier on a `Field`
  path in every case, and that every rejection cites a ratified row or a fatal
  lowering error — so a bare missing carrier cannot pass as an Accept.

Evidence (2026-11-03): `cargo test --lib` **1959 passed / 0 failed**
(`.temp/suite62/lib.log`), `tests/arena_projection_move` **5/5**, and the
`--arena` CLI compiles *and runs* `tests/b23_probe_move.sha` to exit 0
(`.temp/probe63/b23_arena.out`).

Not superseded: projections deeper than one field and element projections are
still refused at the transfer (`AO-SH-OWNSEC-S6-PROJECTION-GUARD-01`, narrowed),
and the borrow-record half of the carrier filing above is still open.
