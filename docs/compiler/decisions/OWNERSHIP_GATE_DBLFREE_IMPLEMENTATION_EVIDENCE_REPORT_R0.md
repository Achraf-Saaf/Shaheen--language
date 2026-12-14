# OGA-DBLFREE — Implementation Evidence Report (R0)

> Status: **IMPLEMENTED / VERIFIED — PENDING CLOSURE REVIEW** — official
> implementation evidence for `IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE`
> (Lead ratification, 2026-09-24). Model A, sole permitted authority boundary:
> the shipping `MirCfg::build(func)` fixpoint over `func.drop_records` /
> `func.move_records` re-anchored via `effective_drop_location` /
> `effective_record_location` / `func.blocks` + `input.type_props.need_drop`
> (E-1) + `MirMoveRecord.fact` provenance. Toolchain: GNU
> (`C:\msys64\mingw64\bin` on PATH), `-j 4`. No commits.

---

## 1. WP Scope — fixed BEFORE any code (per the ratified authorization)

| Item | Content |
|---|---|
| **WP name** | OGA-DBLFREE Implementation WP |
| **Sole authority** | `IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE` (ratified; runs to closure: R1/R2/R3 / evidence-gap machinery, six-bit state machine, Site Precedence R1 > R2 > R3) |
| **In scope** | the projection-aware exactly-once-destruction state machine over the shipping MIR's `drop_records` / `move_records` + `TypePropertyMap.need_drop` + shipping `MirCfg` (Model A); exactly ONE OGA-DBLFREE obligation found INSIDE the existing `OwnershipForward::evaluate`; live battery evidence + evidence report, then **STOP** |
| **Forbidden (authorization)** | ownership.rs, ownership_pass, def_use, polonius, drop_elaboration, any legacy `MoveData`-style DBLFREE detector, security_validator, runtime.c, mir_to_ir.rs (read-only reference), freed-set, AST drop heuristics, feasibility solvers, oracle |
| **Guardrails** | G1 — legal sweep-drop R1/R2/R3 mapping (re-init legal, double-drop R1, after-move-order R2, projection-move root-drop **R2 — NO exemption**); G2 — place identity `Local + Projection*`; G3 — Pin the mass register via the 7th `owned_obligations` parameter (UAM,MOVE,BORROW,NLL,DROP,DBLFREE), forbidden on no_verdict (seam) — allowed via the P0-B mirror (mass register on the authority function itself) |
| **Acceptance** | Live per-rule evidence: R1 (double-drop, merge-continuation), R2 (second-move AND projection-move-root), R3 (uninitialized drop), EVIDENCE (untracked root, ambiguous reinit, unregistered dropped type), whole-local sweep no-op legal; warning builds; every suite green |
| **Stopping rule** | evidence report submitted → **STOP** for closure review |

## 2. Deliverables — byte/source-level delta (implemented, all inside `src/ownership_gate.rs`)

### 2.1 State representation — the six-bit power-set lattice
- `DblfreeStateSet(u8)` (:930) with bits `DBL_ST_UNINIT` / `DBL_ST_INIT` /
  `DBL_ST_CONSUMED_WHOLE` / `DBL_ST_CONSUMED_PARTIAL` / `DBL_ST_DESTROYED` /
  `DBL_ST_AMBIGUOUS` (:933-940). A place may legitimately hold MULTIPLE bits
  (confluence of path states at a join) — the fixpoint is a power-set join,
  which is exactly what makes "merge ≠ double" provable (§4).
- `dbl_covers(a, b)` (:981): `Local+Projection*` prefix identity — `a` covers
  `b` iff same root local and `a.projection` is a prefix of `b.projection`
  (root covers every projection; a projection covers only deeper projections).
- `DblfreeState { places: HashMap<Place, DblfreeStateSet> }` (:996);
  `for_function` (:1004) seeds **params → Initialized**, every other declared
  local → **Uninitialized**; `state_of` (:1020) lazily derives a projected
  place's bits from its root (or walks the deepest covered ancestor), so a
  projection read/does-not-own entry never has to be materialized for every
  sub-place.

### 2.2 Transitions (mirror rules of the ratified state machine)
- `assign_whole` (:1038): assigns Initialized to the place and clears its
  consumed/destroyed/ambiguous bits (whole re-init is evidence). A partial
  write UNDER a `CONSUMED_WHOLE` root *re-materializes* that base (µ-struct
  copy), so `assign_partial` (:1056) records the write **and** flips the root
  to `AMBIGUOUS` — the re-init alarm state.
- `move_whole` (:1068) / `move_partial` (:1084): whole move consumes the root
  (`CONSUMED_WHOLE`); projection move consumes the sub-place
  (`CONSUMED_PARTIAL`) without touching the root.
- `destroy` (:1090): a scheduled destroy of a place marks it (and every
  place it covers) `DESTROYED`.
- `judge_drop` (:1105) — Drop instructions, precedence R1 > R2 > R3:
  - untracked root (no entry, never declared/touched) → `DBLFREE-EVIDENCE`
    (gap) — never silently legal;
  - covered by a `DESTROYED` place → **R1** (cover of destroyed =
    re-destruction);
  - a projected drop under a `CONSUMED_WHOLE` root → **R2**;
  - own `AMBIGUOUS` → `DBLFREE-EVIDENCE` (gap);
  - covered `CONSUMED_PARTIAL` → **R2** (projection-move root-drop — the Lead's
    decisive no-exemption ruling);
  - own `UNINIT` → **R3**;
  - simple local whose root is `CONSUMED_WHOLE` → the ONLY legal no-op (the
    whole-local sweep exemption G1);
  - any other consumed/destroyed → **R2**.
- `judge_move` (:1217): untracked root → EVIDENCE gap; covered
  consumed/destroyed → **R2**; then the consumption transition applies. Moves
  get the exemption **never**.

### 2.3 The fixpoint — Model A, shipping CFG
- `analyze` (:1256): forward worklist fixpoint over **`MirCfg::build(func)`**
  (shipping authority, `src/mir_cfg.rs`). Entry carries the function-transfer
  seed; `MirCfg` keys by `bb.id` (NOT dense 0..n) so ids are mapped to array
  indices before any transfer (§5 honest finding). IN(b) = seeded entry state
  else the **power-set join of every processed predecessor's OUT**;
  per-block statement walk `0..=instructions.len()`:
  - consumption events applied BEFORE the destination write at the same index
    (`moves_at[(block, idx)]`, terminal moves at `idx == block_len`);
  - `Instruction::Drop` classified via the drop record at the same
    re-anchored `(block, idx)` — record present ⇒ `judge_drop`; missing /
    `NoDrop` / `Unresolved` class ⇒ `DBLFREE-EVIDENCE` gap;
  - `Instruction::Assign` whole → `assign_whole`, `Rvalue::Use` sources →
    `judge_move`, storage markers ignored;
  - `Terminator::Call` destination = whole-place write (reinit, the P0-B M1
    mirror) (:1360+);
  - `Terminator::Return` — terminal moves already collected as
    `moves_at[(block, block_len)]` (the `effective_record_location` / `mirror`
    rule for terminal `MirMoveRecord`s, matching OGA-MOVE §2g).
- Site Precedence R1 > R2 > R3 is structural: `judge_drop` returns on the
  first resolved rule; `judge_move` is R2-only by construction.
- Diagnostics: `OGA_DB_FREE_R1` / `R2` / `R3` / `OGA_DB_FREE_EVIDENCE`
  (:230-243); `locations` recorded per (block, statement).

### 2.4 The obligation — exactly ONE slot inside the existing gate
- `DblfreeOutcome { verdict, sites_checked, gap_count, violation_count,
  locations, diagnostics }` (:612-619), `evaluate_dblfree` (:2455), per
  function `for_function` + `analyze`, `status = violations ? Failed :
  gaps ? Unavailable : Satisfied`, reason strings always cite counters.
- Wiring (step 2g): `owned_obligations` takes the **7th** `dbl` verdict
  parameter (G3 mass register, :847); `evaluate` runs
  `let dbl = self.evaluate_dblfree(mir_functions)` (:2800) and passes
  `dbl.verdict` (:2825); diagnostics `extend(dbl.diagnostics)` (:2855+);
  the four new `GateReport` fields (`dblfree_sites_checked`, `dblfree_gap_count`,
  `dblfree_violation_count`, `dblfree_locations`, :497-506) destructured
  (:2848-2851) and filled (:2898-2901); `no_verdict` fills zeros (:2572-2575).
- The DROP-I seam test `contract_12_obligation_surface_is_explicit` now pins
  slot 6 = OGA-DBLFREE resolved by the closed detector (no reverse-drive here:
  DBLFREE consumes OGA-DROP's already-frozen `drop_records` carrier).

### 2.5 Expectations updated (only where the LOCKED Unavailable was the cause) — each with a comment naming the closure
- Clean powers of the pristine fixture always asserted `Unavailable` ONLY
  because slot 6 was summarily `Unavailable`; with the detector live they now
  resolve Satisfied/Accept and assert the counters: `contract_12…` (df
  Satisfied, sites 0), `pristine_fixture_never_fabricates_accept` →
  _`pristine_fixture_accept_is_fully_detector_verified`_, `double_free_…` →
  _`double_free_clean_fixture_resolves_satisfied_after_closure`_,
  `run_pass_unavailable_never_maps_to_success` (now drives Unavailable via
  `input.canonical = None`, the AC-3 guard kept) + new
  _`run_pass_accept_maps_to_success_after_dblfree_closure`_,
  `ac_uam_carrier_flips_…` / `ac_uam_empty_golden_table…` /
  `ac_move_clean_string_transfer…` / `ac_borrow_canonical_borrow…` (all
  Accept), `ac_borrow_force_remains_consequence_only` (force-demotion now
  exercised on a genuine Unavailable), `ac_nll_satisfied_does_not_imply_overall_accept`
  (all-seven-Satisfied fixture; §8 correction preserved through the NLL-gap
  path). `inv_d_i_4…` comment fixed (body unchanged).

### 2.6 Battery (10 new items, live over the golden drive)
1. `dblfree_whole_move_sweep_drop_is_legal_noop` (UAM_CLEAN) — P1: `ب = س`
   consumes the whole local; sweep `Drop(س)` = vacated-cell no-op ⇒ Satisfied,
   sites ≥ 1 (both `س`/`ب`), 0 violations, 0 gaps.
2. `dblfree_reinit_after_consumption_is_initialized_clean` (UAM_REINIT) —
   P2: whole-assign re-init before sweep ⇒ Satisfied.
3. `dblfree_second_move_of_consumed_is_r2` (UAM_REUSE) — N2: second whole
   move of the consumed cell ⇒ **R2**, Failed (independent of UAM's own
   verdict).
4. `dblfree_projection_move_then_root_drop_is_r2_no_exemption` (struct fixture
   `هيكل م { حقل: نص } … ن.حقل`) — N1: root drop over a moved field is **R2**;
   projections get NO exemption.
5. `dblfree_uninitialized_drop_is_r3` (DROP_SIMPLE + index-preserving pad) —
   N3: sweep over a never-initialized cell ⇒ **R3**.
6. `dblfree_unregistered_dropped_type_is_evidence_gap_unavailable` — every
   `drop_records.ty` set to an unregistered id ⇒ `need_drop` Unresolved ⇒
   **EVIDENCE** gap, 0 violations, verdict Unavailable.
7. `dblfree_ambiguous_reinit_is_evidence_not_guessed` (struct fixture with
   post-move field-write) — ambiguous root ⇒ **EVIDENCE** gap, no R-rule;
   overall verdict Reject from UAM's independent counter-evidence (never a
   DBLFREE guess).
8-10. `build_branchy_drop_fn` + `dblfree_mutually_exclusive_drops_merge_without_double`
   + `dblfree_merge_then_continuation_drop_is_r1` — a 4-block CFG with two
   mutually-exclusive arms dropping the same cell once each: merge ⇒ **2 sites,
   0 violations** (path-state exactly-once), a continuation destroy after the
   join ⇒ **R1** (DESTROYED flows forward).

## 3. Live Evidence (GNU build, 2026-09-24)

| # | Evidence | Command | Result |
|---|---|---|---|
| E1 | Legal anchor (compile) | `cargo check` / lib build of the gate test harness | **compile clean** (only pre-existing warnings) |
| E2 | Gate-level battery incl. all 10 new DBLFREE items | `cargo test --lib ownership_gate` | **75 passed / 0 failed** |
| E3 | Full lib suite (no regressions) | `cargo test --lib` | **1778 passed / 0 failed / 7 ignored** |

## 4. Acceptance — per-rule evidence (the Lead's decisions, demonstrated)

| Rule / doctrine | Where demonstrated |
|---|---|
| R1 — legal sweep-drop stays legal; double-drop / re-destroy ⇒ R1 | `dblfree_whole_move…`, `dblfree_merge_then_continuation…` |
| R2 — after-move-order; projection-move root-drop (NO exemption) | `dblfree_second_move…`, `dblfree_projection_move…` |
| R3 — uninitialized cell destroyed | `dblfree_uninitialized_drop…` |
| EVIDENCE — untracked root, ambiguous reinit, unregistered type ⇒ Unavailable, never guessed | `dblfree_unregistered…`, `dblfree_ambiguous…`, `judge_drop`/`judge_move` untracked-root branch |
| Whole-local sweep no-op (the ONLY exemption) | `dblfree_whole_move…` (UAM_CLEAN, satisfies with 0 violations) |
| Site precedence R1 > R2 > R3 (structural) | `judge_drop` early-return order (:1105) |
| Merge ≠ double (path-state, not drop-count) | `dblfree_mutually_exclusive…` (2 sites, 0 violations) |
| One obligation inside the existing gate; mass register via 7th param | `contract_12…`, `owned_obligations` (:847), `evaluate` (:2800-2851) |
| Verdict precedence Failed > Unavailable > Accept; precise reasons; no fabricated Accept | gap/violation tests assert status + non-empty reason + counters |
| Shipping CFG is the fixpoint authority (Model A) | `analyze` calls `MirCfg::build` (:1256) |

## 5. Honest findings fixed DURING implementation (in-scope, all in `ownership_gate.rs`)
1. **`bb.id` vs array index** — `MirCfg` keys by `bb.id`, which is NOT dense
   0..n in the shipping MIR. The first fixpoint indexed `func.blocks[b]` by id
   and silently inspected nothing (0 sites). Fixed with an id→index map; ids
   retained for worklist/preds/succs.
2. **Entry re-transfer** — seeding the entry's IN *and* OUT identically made
   the `changed` test skip the entry's transfer (0 sites everywhere). The
   entry is now transferred on first visit.
3. **Record index alignment after corruption** — deleting instructions shifts
   recorded statement indices (record↔emission 1:1 breaks, the site degrades
   to EVIDENCE). Battery corruptions now use index-preserving pads.
4. **Untracked root was silently legal** — `state_of` returning the empty set
   for a place with no tracking made `judge_drop`/`judge_move` report legal;
   both now raise `DBLFREE-EVIDENCE` for an untracked root.

## 6. Honest limitations (claim boundaries — by design)
- The detector consumes the **frozen** `drop_records` / `move_records`
  scheduling channels + `need_drop` + shipping `MirCfg`; it does not re-derive
  any of them (Model A, no oracle).
- `DblfreeState` is a bounds/identity abstraction over equality-hashed `Place`s
  (`Local + Projection*`); it re-materializes projected roots on demand and
  never enumerates fields beyond the observed projection suffixes.
- Struct `is_drop: true` fixtures are exercised via the arena emitter's real
  whole-struct move lowering (`Move(Place(root))`); the post-move field write
  alarm (ambiguous reinit) is honored as a gap, never guessed — the overall
  verdict for that fixture is correctly Reject via UAM's counter-evidence.
- Entry-function local 0 (return/scratch) is seeded Uninitialized like any
  declared local; no sweep drops it on the golden fixtures, so no spurious R3.
- OGA-DROP (per-block, statement-ordered) and OGA-DBLFREE (CFG path-state) are
  deliberately disjoint authorities — DROP stays bounded to the static-emission
  model; DBLFREE owns cross-block exactly-once (G2).

## 7. Status Update

| Item | Status |
|---|---|
| P0 / P1-A / P1-B / OGA-NLL-R1 / OGA-DROP-I | CLOSED / VERIFIED / FROZEN (unchanged) |
| **OGA-DBLFREE** | **IMPLEMENTED / VERIFIED — evidence above; PENDING CLOSURE REVIEW** |
| Other obligation slots | unchanged (UAM / MOVE / BORROW / NLL / DROP live authorities) |

**STOPPED (awaiting closure ruling).** No commit. All evidence captured on the
authorized authority boundary; no frozen file touched.