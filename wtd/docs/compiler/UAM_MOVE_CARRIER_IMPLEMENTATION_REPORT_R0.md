# UAM Implementation Work Package — Team 1 Report (R0)

Date: 2026-09-21 — Status: IMPLEMENTED, suites green, live-driver delta demonstrated.
Scope: `ArenaToMir` move carrier + golden `move_facts` materializer + OGA-UAM detector &
Ownership-Gate integration. One structured report for Team 1 (7 sections).

---

## 1. Implementation

### 1.1 Golden move-facts materializer (`src/semantic_arena.rs`)
- `analyze()` now runs `materialize_move_facts(arena, root)` AFTER the full analysis
  walk, so every `Identifier` NodeId has a resolved TypeId (AC-UAM-2/3 location).
- `collect_move_facts_at` / `maybe_record_move_fact` / `arena_node_children` walk the
  Arena AST and record canonical **move facts** (source Identifier NodeId → type) only
  at the four transfer hosts (see 1.2) and only when the source identifier is a
  registered P-DECL with a node TypeId. `FactId` = index into `move_facts`;
  fact identity = Identifier NodeId; Drop/StorageDead never become facts.
- `move_fact_for_node = |ty.0| self.move_facts.get(...)` — presence probe only;
  **never creates** facts (`TypePropertyMap.is_copy` usage note in 1.4).

### 1.2 ArenaToMir move carrier (`src/arena_to_mir.rs`)
- Flips `Copy → Move` **only** for non-Copy sources (`is_copy` = AliasOutcome
  authority) and ONLY at the 4 transfer hosts:
  1. `LetStatement.value` (bind)
  2. assignment `=` RHS when LHS is `Identifier`(bound+registered) or `FieldAccess`
  3. `StructLiteral` field values
  4. `ReturnStatement.value`
- Flip additionally requires the direct-Identifier source to satisfy the C2 probe
  (`semantic.move_fact_for_node(source) == Some(fid)`) — AC-PROD-1..8, C1..C6.
- N-class residuals (call args/receiver, match/switch discriminants, field-read temps,
  ConstStatement, ForStatement iterables) are documented but intentionally NOT flipped.
- `MoveNote` / `MirMoveRecord` gained `terminal: bool` (true only for Return host).
  Function-finalization pushes extra `StorageDead` after the note, so the Return
  `MoveNote` was previously attached at an instruction index that drifted from the
  final `instructions.len()`. Fix: the detector helper `effective_record_location`
  re-anchors terminal records to `block.instructions.len()` at evaluate time; matching
  and scan start use it. Bind/Assign/StructField host sites stay exact.

### 1.3 OGA-UAM detector (`src/ownership_gate.rs`)
- `collect_emitted_moves` reads each emitted `Operand::Move` from function MIR and
  matches it to a `MirMoveRecord` by `(Location, Place)` via `effective_record_location`
  (record index = statement index BEFORE `push_instruction`).
- Every served `move_fact_ids` FactId is presented as `Some(fid)` (exact service).
- `scan_use_after_move` is reads-first; re-init only on simple-root `Assign`;
  `StorageDead` is not reinit; terminator read suppressed only when
  `next_stmt == start.statement+1 && next_stmt > instructions.len()`; visited set
  `(block, reinit)` guards loops.
- Verification lines produced: `OGA-UAM`, `OGA-UAM-USE`, `OGA-UAM-FALSE-MOVE`,
  `OGA-UAM-FALSE-COPY` (all authority-grade counts).

### 1.4 Ownership Gate integration
- One-MIR identity preserved: PassManager order unchanged (gate first, pre-optimization).
  The gate reads the same `arena_mir` produced by ArenaToMir; no second MIR.
- `main.rs` feeds `canonical_move` = `sema.move_facts.clone()` to the gate; verdict
  handling keeps `Unavailable → exit 2` (CONTINUE-BY-FORCE under `--force`),
  `Reject/Contradiction → exit 1` (ACCEPT-BY-FORCE under `--force`). No oracle feeds
  the verdict; no `--force` bypass added.

## 2. Evidence (live driver, `target/debug/shahin.exe`)

`متغير س = "نص"; متغير ب = س; رجع 0` (clean single move — LEGAL):
- MIR instructions: `Assign(0, String("نص"))`, `Assign(1, use(move(0)))` — carrier
  flipped the bind to Move.
- Gate OGA-UAM: `1 emitted Move end-point(s) cross-checked; 0 use-after-move;
  0 false-Move(s); 0 false-Copy(s)` → Satisfied.
- Overall NO VERDICT — Unavailable (BORROW/MOVE/NLL/DROP/DBLFREE) → **EXIT=2**
  (behavior UNCHANGED vs pre-carrier for legal programs).

`متغير س = "نص"; متغير ب = س; متغير ج = س;` (string double-bind reuse — VIOLATION):
- Carrier emits `Assign(1, use(move(0)))`, `Assign(2, use(move(0)))`.
- The **pre-existing MIR validator** (arena → MIR stage, `main.rs` hard exit at :754)
  now fires first: `MIR validation error: Local 0 used after move at b0:5` → **EXIT=1**
  (previously exit 2). No accept fabricated; halt is earlier and more precise.
  This is the OUTER belt. `--force` does NOT bypass it (arena-MIR errors are fatal).
- The Gate OGA-UAM detector is the INNER belt; its Reject path for UAM violations is
  exercised in unit tests (see §3) and covers shapes the validator cannot see.

Number-copy program (`متغير ب = س` on Number): unchanged flow, EXIT=2 (number is Copy —
carrier leaves it Copy; `TypePropertyMap.is_copy` is the sole copy authority).

## 3. Tests

### 3.1 Suites (all run on this working tree)
| Suite | Result |
|---|---|
| `cargo test --lib ownership_gate` | 27 passed, 0 failed (11 new AC-UAM/AC-PROD + 2 updated + 14 prior) |
| `cargo test --lib arena_to_mir` | 105 passed |
| `cargo test --lib semantic_arena` | 122 passed, 5 ignored |
| `cargo test --lib mir` | 274 passed |
| `cargo test --lib integration_tests` | 35 passed |
| FULL `cargo test --lib` | **1708 passed, 0 failed, 7 ignored** |
| `cargo test --tests` (integration) | green except §3.3 items |

### 3.2 New AC-UAM / AC-PROD tests (fixtures as consts)
Bind/Assign/StructField(cstruct)/Return hosts, reinit-not-flagged, tamper tests
(unbacked injected Move → `OGA-UAM-FALSE-MOVE` Reject; popped carrier record →
false-Copy Reject), empty/missing-golden-table authority tests
(`OGA-UAM-FALSE-COPY` only when a golden fact is SERVED but unbacked; empty table is
valid authority input), the return-host terminal-reanchor integration
(`ac_uam_return_host_is_carrier_lowered_and_suppressed_in_scan`), and
`ac_prod_carrier_records_align_exactly_with_emitted_moves` (AC-PROD exact alignment).

### 3.3 Environment/pre-existing notes (NOT UAM-scope)
- `tests/differential_tests.rs::differential_different_sources_produce_different_pipeline`
  fails on the working tree (`س + ص` vs `س - ص` → identical IR hash). **Proven NOT UAM:**
  (a) it passes at HEAD (`git worktree` on `7d0ac19` → ir hashes differ, `mir.len=1`);
  (b) the working tree generates `mir.len=0` for these functions because the E17
  inferred-template registration (`semantic_arena.rs:3885-3908`) marks untyped-param
  function `جمع` as a generic template, whose lowering is skipped; (c) disabling the
  UAM materializer hook re-runs still fail; the programs contain no Strings/moves, so
  no UAM code path executes. Pre-existing uncommitted-rework regression (E17).
- `tests/e10_collection_contracts.rs` (untracked WIP) does not compile:
  `ArenaTypeKind::List/Map` variants do not exist.
- `tests/e19_option_result_contract.rs` (untracked WIP) does not compile:
  `shahin::qamar` module does not exist.
- These two targets were temporarily parked during the integration run and restored
  afterward; they block `cargo test --tests` until fixed (distinct work streams).

## 4. Gate integration
- Gate first in PassManager (pre-optimization), single MIR shared with ArenaToMir.
- OGA-UAM verdict lines surface in the gate section; counts (`emitted Move end-points`,
  `use-after-move`, `false-Move(s)`, `false-Copy(s)`) are authority-grade.
- Production verdict remains **Unavailable → exit 2** when the other four checks
  (BORROW/MOVE/NLL/DROP/DBLFREE) lack evidence; UAM violations force a **Reject-style
  production halt exit 1** (or the earlier pre-existing MIR-validator halt exit 1).

## 5. Contract compliance
- UAM `Unavailable` on any authority-condition failure; one-MIR identity; `is_copy`
  sole copy authority; presence probe = `type_prop_map.iter().any(...)`;
  unregistered = presence gap, stays Copy; `FactId` = move_facts index; fact identity
  = Identifier NodeId; Drop/StorageDead never Move. — all honored.
- Carrier scope restricted to the 4 hosts + C2 probe + `move_fact_for_node = Some`
  (AC-PROD-1..8, C1–C6). §13/§13.1 ledger semantics preserved.
- Frozen/authoritative decision docs NOT modified; `OWNERSHIP_GATE_UAM_CONTRACT_R0.md`
  (old) untouched.

## 6. Remaining Unavailable conditions
- BORROW (no CFG-liveness borrow checker fed), MOVE (no move-table source),
  NLL (no liveness evidence), DROP (no drop-schedule source),
  DBLFREE (not implemented). These keep the gate `Unavailable` → exit 2 for legal
  programs — no accept fabricated. Runtime/`--force` execution is not demonstrable on
  this box (no LLVM); READ-typed behavior preserved.

## 7. Commit / status
- Working tree uncommitted. No commit performed (lead order required).
- UAM changes (this session): `src/semantic_arena.rs` (materializer + hook),
  `src/arena_to_mir.rs` (carrier + `terminal` note), `src/mir.rs` (`MirMoveRecord.terminal`),
  `src/ownership_gate.rs` (new, untracked: detector + 27 tests), `src/main.rs`
  (canonical_move wiring + gate decision), 4 test-target `MirFunction` literals
  (`move_records: vec![]`), 2 updated + 11 new tests.
- Unexported/unrelated pre-existing workstreams (untracked WIP tests e10/e19;
  E17 differential regression; many unrelated tracked modifications) are flagged and
  left untouched as requested.