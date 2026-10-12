# BATCH-1 — OGA Projection-Semantics Completion — Implementation Evidence Report (R0)

> Status: **IMPLEMENTED / VERIFIED — PENDING CLOSURE REVIEW** — official
> implementation evidence for the BATCH-1 OGA Projection-Semantics Completion
> WP (Lead authorization). Sole permitted authority boundary: `src/ownership_gate.rs`
> ONLY. Every shipping producer / carrier (`arena_to_mir.rs`, `mir.rs`,
> `semantic_arena.rs`, `type_properties.rs`, `mir_to_ir.rs`, `detector_nll.rs`)
> is FROZEN — read-only reference. Place identity = the shared
> `Local + Projection*` representation (DBLFREE's covers relation as the
> gate-level derived authority). Toolchain: GNU (`C:\msys64\mingw64\bin` on
> PATH), `-j 4`. No commits.

---

## 1. WP Scope — fixed BEFORE any code (per the ratified authorization)

| Item | Content |
|---|---|
| **WP name** | BATCH-1 — OGA Projection-Semantics Completion |
| **Touch-set** | `src/ownership_gate.rs` ONLY |
| **Frozen (forbidden)** | `arena_to_mir.rs`, `mir.rs`, `semantic_arena.rs`, `type_properties.rs`, `mir_to_ir.rs`, all producers, `detector_nll.rs` (cannot even add tests there); no BATCH-2/3 work now |
| **In scope** | unify place identity (`Local + Projection*`) across UAM / MOVE / BORROW / NLL so: field borrowing binds to real verdicts, field moves are projection-aware, MOVE never conflates root with projection, NLL stays green; live battery evidence + evidence report, then **STOP** |
| **Guardrail (non-negotiable)** | place normalization must NEVER hide an evidence gap: insufficient shipping-MIR info ⇒ stays **Unavailable**, never fabricated toward Accept, never silently downgraded |
| **Acceptance** | whole/field/nested identity; different fields ≠ same Place; same field == same Place; field borrow NOT Unavailable merely because of projection identity; MOVE/BORROW no root-vs-projection conflation; DBLFREE + NLL regressions green; full lib suite green |
| **Stopping rule** | evidence report submitted → **STOP** for closure review |

## 2. Verified producer facts (read-only, BEFORE coding — anchor the design)

- `arena_to_mir.rs:2746-2772` — `Node::ReferenceExpression` lowers via
  `resolve_place(arena, semantic, *target, ..)`.
- `arena_to_mir.rs:623-649` — `resolve_place` pushes `Projection::Field(idx)`
  for a `FieldAccess` target, so `&ن.حقل` becomes
  `Rvalue::Borrow(_, kind, Place{ن, [Field(idx)]})` **and** emits a
  `BorrowData { place: SAME projected place, kind, region: 0, location, fact }`.
- NLL (`detector_nll`) covers borrow targets by **root local**
  (`target.local()`), so a projection borrow target stays root-covered.
- `Place` has full `Hash`/`PartialEq`/`Eq` in the frozen `src/mir.rs` — exact
  (location, place, kind) binding is expressible in shipping MIR.

## 3. Deliverables — source-level delta (everything inside `src/ownership_gate.rs`)

### 3.1 Shared place identity + place-level read surface
- `dbl_covers(a, b)` (:981, pre-existing): `Local + Projection*` prefix identity —
  root covers every projection; a field covers only deeper projections on the
  same path; disjoint fields never cover. This is the BATCH-1 shared covers
  relation across UAM, MOVE, BORROW and NLL reasoning.
- Place-level read helpers (mirror the retired root-local helpers):
  `operand_place` (:623), `rvalue_read_places` (:631), `terminator_read_places`
  (:665), `instruction_read_places` (:686) — cover `Use`/`UnaryOp`/`Cast`/
  `BinaryOp`/`FieldAccess`/`StructConstruct`/`Dereference`/`VirtualCall`/
  `Borrow` + all terminator operand positions. (The old root-local variants and
  their `operand_root_local` were removed — no dead code, zero warnings.)
- `count_instr_reads` gone from UAM entirely — the scan reads places directly.

### 3.2 UAM — projection-aware scan
- `scan_use_after_move_p(func, &moved_place, start)` (:797) replaces
  `scan_use_after_move`. Read of place `p` is a use-after-move iff
  `dbl_covers(moved_place, p)`; a re-initializing write is any `Assign(dest, _)`
  (instruction index) or `Terminator::Call` destination with
  `dbl_covers(dest, moved_place)`. Whole-move still covers every sub-place read
  (root-cover regression pin); same-field move flags the same-field read; a
  disjoint-field read after a field move is clean (accepts an all-seven Accept
  when the program is otherwise detector-verified).
- `evaluate_uam` (:1478) call site passes `&rec.place`.

### 3.3 BORROW — exact (location, place, kind) binding with the projection grading split
- `evaluate_borrow` (:1899): a projected (`!place.projection().is_empty()`)
  emitted `Rvalue::Borrow` binds ONLY through an exact `BorrowData` row at the
  same (location, place, kind).
- **Grading split (decision, documented in-code):** the WHOLE-place path keeps
  its byte-identical false-record semantics. The PROJECTED path grades a muted
  or absent canonical provenance as a real evidence gap —
  `OGA_BORROW_UNRESOLVED` (Unavailable) — because the frozen `BorrowFact` is
  VARIABLE-anchored and has NO projector representation, so a field borrow
  whose row lacks a valid anchored fact is an authority-channel absence, never
  a broken binding. A kind disagreement against an *anchored* fact stays a
  concrete `OGA_BORROW_FALSE_IDENTITY`. A root-place fallback projector was
  REJECTED: it would yield BORROW=Satisfied while OGA-07's exact cross-check
  still Rejects — incoherent; absence of an exact row is always a gap.

### 3.4 MOVE / NLL — no product change
- MOVE's existing exact-place audit + `executed_per_fact` 1:1 already
  guarantees a projection execution can never ride a root carrier record;
  documented with two new regression pins (§4). No code change needed.
- NLL covers by target root local — projection borrow targets stay
  root-covered; one regression pin added. No code change needed.

## 4. Live evidence — the added battery (all `#[test]` in `ownership_gate::tests`, gate module)

| Test (:line) | Proves |
|---|---|
| `b1_place_identity_whole_field_nested_same_field_different_field` (:5572) | shared covers relation: whole ⊇ field ⊇ nested; same field == same projection; disjoint fields and different locals never cover |
| `b1_borrow_golden_field_reference_channel_silence_is_gap_not_false_record` (:5601) | golden `&ن.حقل` lowers to a PROJECTED `Rvalue::Borrow` AND a projected `BorrowData` row (fix-point: projection identity is not the mechanism of doubt); the row arrives `fact = None` (muted projector channel) ⇒ BORROW = Unavailable, `OGA_BORROW_UNRESOLVED`, never a false record |
| `b1_borrow_field_with_no_exact_row_is_gap_not_false_record` (:5661) | a projected borrow whose exact row is absent is a gap, NOT false_record; golden fact stays served (no false promise) |
| `ac_borrow_field_projection_binds_with_exact_row_and_satisfies` (AC-BORROW-7 rewritten, :4618) | with a FULL anchored projected fact, the projected borrow binds through the exact row and resolves **Satisfied** (zero unresolved) |
| `b1_uam_field_move_read_of_same_field_is_use_after_move` (:5696) | moving `ن.حقل` then reading `ن.حقل` is UAM (OGA-UAM-USE), place-aware scan flags it |
| `b1_uam_field_move_read_of_disjoint_field_is_clean` (:5745) | moving `ن.حقل` then reading disjoint `ن.حقل2` is clean — and the fully detector-verified program is an **all-seven Accept** |
| `b1_uam_root_move_read_of_projection_still_flags` (:5797) | whole move of `ن` still flags a later `ن.حقل` read (root-cover regression pin) |
| `b1_move_unbacked_projection_move_is_false_move_not_root_covered` (:5843) | emitted `Operand::Move(ن.حقل)` with no exact record is false Move even with a LATER whole-root record for the same canonical event |
| `b1_move_shared_fact_root_and_projection_records_is_duplicate_false_move` (:5896) | one event whose FactId is served at TWO places (root + projection) is a duplicate execution (event↔execution 1:1) |
| `b1_nll_field_borrow_target_stays_root_covered_green` (:5951) | a projected borrow target under `detector_nll` stays root-covered — no uncovered count, no violation |

Test-module helpers added: `hand_fn` (:5498), `hand_input` (:5529), `fld`
(:5544), `one_move_event` (:5552). Hand-built MIR fixtures initialize the root
local before a field move so DBLFREE's untracked-root evidence never fires
except when intended.

## 5. Honest findings — unresolved by design (recorded, never hidden)

1. **Well-B — projected canonical channel silence.** The frozen golden
   `BorrowFact` is variable-anchored (`target: Identifier`), so the arena does
   not attach a canonical fact to a projected borrow row (`fact = None`).
   BATCH-1 cannot change the frozen producer. The gate now grades this as an
   honest `OGA_BORROW_UNRESOLVED` evidence gap — the program is **capped at
   Unavailable / never Accept** — instead of fabricating a false record. A
   future producer attaching facts at projected places (or an extended,
   projector-carrying `BorrowFact`) makes the same path resolve Satisfied
   (proven by AC-BORROW-7's rewired fixture).
2. The overall verdict for the golden field-borrow fixture is Reject, driven by
   OGA-07 (PROV): the emitted projected borrow has no exact row in the
   canonical cross-check — this is the SAME, unchanged authority cross-check
   and is the correct conservative outcome for a program the golden table
   cannot prove.

## 6. Regression (all suites green)

- `cargo test --lib ownership_gate -j 4` → **84 passed; 0 failed** (75 prior +
  1 rewritten AC-BORROW-7 + 9 new BATCH-1 tests).
- `cargo test --lib -j 4` → **1787 passed; 0 failed; 7 ignored** (prior 1778 +
  9 new).
- `cargo build --lib -j 4` → **zero warnings** in `src/ownership_gate.rs`
  (dead root-local helpers removed; `LocalId` import moved into the tests
  module; two trivial `mut`/unused-variable cleanups in gate code).
- Touch-set honored: `git status` shows only `src/ownership_gate.rs` (untracked
  as before) gained BATCH-1 content; no frozen file touched.
- Known-unrelated pre-existing: `tests/e19_option_result_contract.rs` still
  fails to compile (`shahin::qamar`, E0433); outside the lib suite.

## 7. Stopping rule

Evidence report submitted → **STOP** for closure review. No commit.