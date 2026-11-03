# AO-CORPUS-REJECT-25-REMEDIATION-CONTRACT-01

Root-cause localisation (Phase A) and the remediation contract for the 25 `GATE-REJECT`
rows of `AO-RUNTIME-SOUNDNESS-01.md` §6.

* Status: **Phase A complete — read-only localisation + contract. No remediation applied.**
* Companion: `AO-CORPUS-REJECT-25-TRIAGE-01.md` (the 25/25 verdict triage). This document
  **refines its §10 blocker**: three of the four non-gate root causes do **not** live in the
  forbidden legacy files — they live in `src/drop_elaboration.rs`, which is permitted.
* Source-of-truth for intent stays `tests/test_ownership_regression.rs` and the gate
  obligations themselves. Nothing here weakens a rule, reclassifies a `Reject`, or converts
  `Unavailable` into acceptance.

---

## 1. Method

### 1.1 Instrumentation (temporary, **reverted**)

Two env-gated traces were added to `src/drop_elaboration.rs` and then removed:

| trace | env | what it printed |
|---|---|---|
| `[DROPTYPES]` | `SHAHIN_TRACE_DROPTYPES` | per-function local, `TypeId`, `ArenaTypeKind`, `ShahinType` |
| `[DROPPRUNE]` | `SHAHIN_TRACE_DROPPRUNE` | per existing `Instruction::Drop`: block, stmt, place, chosen `DropStyle` |

The distinction is decisive: `[DROPPRUNE]` prints only when a `Drop` instruction **already
exists** in the MIR. *Absence* of the line for a local therefore proves "never inserted";
*presence with `style=Dead`/`Open`* proves "inserted and then pruned".

Revert verified:

* `grep -r 'SHAHIN_TRACE_DROPTYPES|SHAHIN_TRACE_DROPPRUNE|DROPPRUNE|DROPTYPES' src\` → **no matches**.
* `cargo build --locked` → `CARGO_EXIT=0` (`target\d1-evidence\buildA3.txt`).
* `cargo test --locked --lib` → **1813 passed; 0 failed; 7 ignored; exit 0**
  (`target\d1-evidence\lib_final3.txt:3324`).
  The earlier 1811 was the instrumented run; two tests capture `stderr` and were suppressed
  by the trace output. No test was added, changed or weakened.
* 25-row re-sweep after revert → `target\d1-evidence\reject25c\`:
  * `INDEX.txt` SHA256 `C00F661D…D52E` — **identical** to `reject25b\INDEX.txt`
  * `FAILED.txt` SHA256 `41DF788A…6FFCF` — **identical** to `reject25b\FAILED.txt`
  * rebuilt binary `target\debug\shahin.exe`, 138 677 044 bytes, 2026-10-19T01:59

  So the instrumentation changed nothing observable; the evidence below is the shipping
  behaviour of the current tree.

### 1.2 Artifacts produced this phase

| artifact | path |
|---|---|
| all-25 trace (types + gate) | `target\d1-evidence\traceA1.txt`, driver `traceA1.ps1` |
| missing-drop ⇄ type-kind correlation | `target\d1-evidence\correlateA1.txt`, `correlateA1.ps1` |
| per-drop `DropStyle` traces | `target\d1-evidence\pruneA1.txt` (G1/G2), `pruneA2.txt` (G5/G6/MIXED) |
| fresh MIR dumps (this phase) | `mirA2_struct_move.txt`, `mirA3_e01b.txt`, `mirA3_g5.txt` |
| clean post-revert sweep | `target\d1-evidence\reject25c\{INDEX,FAILED}.txt` |

---

## 2. Result — root causes and row coverage

Five mechanically-proven root causes. **Four of them have a permitted primary or candidate
fix site; only RC-1 and the authoritative form of RC-3 are blocked by the file ban.**

| RC | one-line defect | rows fully explained | primary site | permitted? |
|---|---|---|---|---|
| **RC-1** | `nll::needs_drop` says *no drop* for `Generic`/`TypeVar`/`Unknown` while the gate's authority says `is_drop: true` | **8** (G1) | `src/nll.rs:1337,1343` | **no** (forbidden) |
| **RC-2** | drop elaboration treats a `Copy` field **read** as a field **move**, so a live owning field is never destroyed | **3** (G2) | `src/drop_elaboration.rs:643-665` | **yes** |
| **RC-3** | call-destination initialisation is scoped to *named* locals; this lowering binds the result to an **unnamed temp** and shallow-copies onward | **1** (G2) | `src/drop_elaboration.rs:346-353` (stopgap) / `src/ast_to_mir.rs` (authoritative) | stopgap yes / fix **no** |
| **RC-4** | the **drop-flag machinery is dead code**: `Conditional` and `Open` styles always degrade to an *unguarded* drop | **3** (G5 2 + G6 1) | `src/drop_elaboration.rs:799-823, 878-893` | **yes** |
| **RC-5** | borrow authority channel has no golden `BorrowFact` for synthesised auto-borrows / projected borrows | **7** (G3 5 + G4 2) | G3: adjudication; G4: **FIXED** in `src/semantic_arena.rs` (host parity, 2026-10-19) | **G3 adjudication; G4 done** (`AO-G4-PROJECTED-BORROW-FACT-PARITY-CLOSURE-01.md`) |

The 2 MIXED rows and `debt002` decompose as described in §6.

---

## 3. RC-1 — type-classification authority disagreement (8 rows, G1)

### 3.1 Defect

Two authorities classify the same `TypeId` differently:

| authority | file:line | `Generic` / `TypeVar` / `Unknown` |
|---|---|---|
| gate (`TypePropertyMap::need_drop`) | `src/semantic_arena.rs:1283-1289` — `_ => TypeProperties { is_drop: true, … }` catch-all | **`Drop` → drop required** |
| lowering (`nll::needs_drop`) | `src/nll.rs:1303` (`fn needs_drop(ty: &TypeId, …)`), arms at `:1337` `Unknown => false`, `:1343` `TypeVar(_) \| Generic(_, _) => false` | **`false` → no `Drop` ever emitted** |

The gate probe is `src/ownership_gate.rs:3173` (`input.type_props.need_drop(decl.ty.0) != DropClass::Drop`
→ skip) and `:3187` (`!has_drop && !has_emission && !has_move && !has_alias_owner` → reject).

### 3.2 Why the lowering never sees `Optional`

`tests/features/test_optional_simple.wtd` writes `-> اختر[عدد]`, and `shahin_type_to_kind`
maps `ShahinType::Optional(inner)` → `ArenaTypeKind::Optional(inner_id)`
(`src/semantic_arena.rs:1148-1151`). The arena nevertheless interns the binding as
`ArenaTypeKind::Generic(SymbolId(21), [TypeId(0)])` → `ShahinType::Generic("اختر", [Number])`.
**`ArenaTypeKind::Optional` is therefore dead for `اختر[…]`**, so the `ShahinType::Optional(_)
=> true` arm of `needs_drop` (`:1325`) is unreachable for these programs.

### 3.3 Evidence (per row)

| row | local | `TypeId` | `ArenaTypeKind` | `drop_sites_checked` | `[DROPPRUNE]` for that local |
|---|---|---|---|---|---|
| 6 × `test_optional_*` | 0 | 17 | `Generic(SymbolId(21),[TypeId(0)])` | **0** | **none — no `Drop` exists** |
| `test_trait_bound_nested.wtd` | 0 | 18 | `TypeVar(1)` | **0** | none |
| `array_recursion.sha` | 0 | 11 | `Unknown` | **0** | none |

`drop_sites_checked=0` for the whole program plus the complete absence of `[DROPPRUNE]`
lines proves the destruction was **never inserted** (not "inserted then pruned").

### 3.4 Contract

* **Authoritative fix site:** `src/nll.rs::needs_drop` (`:1337`, `:1343`) — e.g. derive
  drop-ness for `Generic(_, args)` from the argument list (`any(needs_drop(arg))`), for
  `TypeVar`/`Unknown` from the arena's registered class rather than a blanket `false`.
  **FORBIDDEN this session.**
* **Candidate B (permitted, no rule change):** in `src/drop_elaboration.rs`, after
  `compute_point_states`, insert a scope-exit `Instruction::Drop(local)` for every local
  whose `semantic.type_prop_map.need_drop(ty) == DropClass::Drop`, then let the *existing*
  `drop_style_at` decide `Static`/`Conditional`/`Dead`. This uses the **same authority the
  gate consumes**, so the two cannot disagree by construction, and it only ever **adds**
  drops (strengthening). The `Dead`/`Conditional` paths already suppress drops for
  consumed/conditionally-live locals.
* **Candidate C (not authorized):** `src/semantic_arena.rs` — make `اختر[…]` intern as
  `ArenaTypeKind::Optional`. Changing `type_properties_for_kind` to `is_drop: false` is
  **prohibited**: it weakens the gate to make rows pass.
* **Acceptance test:** each of the 8 rows shows `drop_sites_checked > 0`, no
  `OGA-DROP-MISSING-DROP`, `dblfree_violation = 0`; `shahin.exe --dump-before` shows a
  `Drop` for the local; `cargo test --lib ≥ 1813 / 0 failed`.
* **Risk:** *medium*. (a) a `Drop` on a `Generic`/`TypeVar` local must lower to valid IR —
  acceptance must include **running** the binary, not only gate acceptance; (b) Candidate B
  must not emit a drop for a local consumed by a call/return — mitigate by inserting
  *before* the `StorageDead`/`Return` of every exit block and relying on `drop_style_at`;
  (c) interaction with the `aliased_into_destroyed` exemption at
  `src/ownership_gate.rs:3152-3170`.

---

## 4. RC-2 — a `Copy` field read is treated as a field move (3 whole rows + drop parts of 2 MIXED rows)

### 4.1 Defect

`src/drop_elaboration.rs:641-665`, inside `collect_init_states` (`:622`):

```
// Detect field access on struct locals — marks the struct's field as "moved out"
// so the struct-level drop will skip that field (avoid double-free)
if let Rvalue::FieldAccess { … object, field, struct_type } = rvalue {
    if let Operand::Copy(_, base_place) = object {
        … self.mark_field_moved(base_local, field_idx);   // :648 → :748 → :750
```

`mark_field_moved` sets `field_init_states[(local, field)] = Uninit` **and**
`partially_moved_locals.insert(local)` (`:750`).

The codegen contradicts the premise. `src/mir_to_ir.rs:5139-5171` lowers a `Str` field read
as `%dup = call i8* @shahin_strdup(i8* %load)` — *"the result owns a fresh heap copy … the
source struct stays readable for later uses"* — and `:5173-5199` deep-copies struct payloads
*"so both can be dropped independently"*. **The source field stays live and owns its
payload.**

### 4.2 Chain of consequences (observed)

1. Every field of the struct gets `field_init_states = Uninit` (they were only *read*).
2. `partially_moved_locals` contains the struct → `drop_style_at` returns `Open`
   (`:197`, the `partially_moved_locals` arm at `:198`).
3. The `Open` expansion (`:871-886`) skips every field because
   `field_init_states[(local, field)] == Uninit` (`:864-866`) → **zero field drops emitted**.
4. The duplicate scope-exit whole-local drop then evaluates `Dead` (the first `Drop`
   already set the point state to `Uninit` via `transfer_instr`'s I3 rule, `:269`) → pruned.
5. Net: `has_drop = false`, `has_emission = false`, `has_move = false` → `ownership_gate.rs:3187`
   → `OGA-DROP-MISSING-DROP`. **The payload really does leak; the gate is right.**

### 4.3 Evidence

| row | `style` trace (`pruneA1.txt`) | gate |
|---|---|---|
| `tests/basics/test_minimal_kaf.sha` | `blk=2 stmt=1 local 0 Open`, `blk=2 stmt=2 local 0 Dead` | `missing drop: local 0 (type id 17)` |
| `tests/fixtures/ownership_valid_struct_move.wtd` | `blk=0 stmt=4 local 0 Dead` (correct: `ملف1` consumed by `local1 = Move(local0)`), `blk=2 stmt=1 local 1 Open`, `blk=2 stmt=2 local 1 Dead` | `missing drop: local 1 (type id 17)` |
| `tests/features/test_struct_ownership_full.wtd` | `blk=2 stmt=1 local 1 Open`, `blk=2 stmt=2 local 1 Dead` | `missing drop: local 1 (type id 17)` |

MIR witness `target\d1-evidence\mirA2_struct_move.txt` (post-elaboration): the function ends
with `Drop(Local 3)` only (the `اسم` temp). **No `Drop` of `Local 1` (`ملف2`) exists**, while
`Local 1 = Move(Local 0)` carries a real `MirMoveRecord`. The struct's `نص` field is never
destroyed.

`compiler/lexer_state.sha` (4 missing drops, `TypeId(17) = Struct(SymbolId(20))`,
`OpenWhole=23`) and the 17 missing drops of `compiler/combined.sha`
(`Struct(SymbolId(117))`, `Struct(SymbolId(137))`, `Str`) have the same shape.

### 4.4 Contract

* **Site:** `src/drop_elaboration.rs:643-665` — **PERMITTED**.
* **Proposed fix:** restrict the field-moved mark to an `Operand::Move` object operand
  (i.e. delete the `Operand::Copy` arm at `:644`). Under the current codegen a field read
  deep-copies on *both* operand kinds, so the mark should be driven by the real consume
  channel (`Operand::Move` on the whole local), not by the read.
* **Acceptance test:** the 3 rows clear `OGA-DROP-MISSING-DROP` with
  `drop_sites_checked ≥ 2` and `dblfree_violation = 0`;
  `tests/test_ownership_regression.rs::valid_struct_move_and_field_string_move_pass_mir_nll`
  stays green; `ownership_valid_split_borrow` and `ownership_invalid_same_field_borrow` do
  not regress; `cargo test --lib ≥ 1813 / 0 failed`.
* **Risk:** **medium-high, must be measured corpus-wide.** The branch exists to prevent a
  double-free (`:641-642`). If any lowering path aliases a field instead of deep-copying it,
  removing the mark produces a real double-free (`DBLFREE-R2`). Required measurement: a
  full-corpus delta of `dblfree_violation` / `drop_violation` before vs after.
* **Open sub-claim not re-verified:** triage §6.2 states that `test_struct_ownership_full.wtd`
  also produced **no `MirMoveRecord`** for `ملف1 → ملف2`. The current dump for the sibling
  fixture *does* carry one (`mirA2_struct_move.txt`, one `MirMoveRecord`, one `MirDropRecord`),
  so the move-record sub-claim may be stale. Re-measure before treating it as a second defect.

---

## 5. RC-3 — call destination is an *unnamed* temporary (1 whole row + Str parts of 1 MIXED row)

### 5.1 Defect

`src/drop_elaboration.rs:329-355` (`transfer_block`) has the D3-A fix — a call terminator's
destination is a definition — but deliberately narrowed:

```rust
// Scoped to SOURCE-DECLARED locals (`name.is_some()`): a compiler temporary
// that happens to be a call destination keeps its previous treatment …
if let Terminator::Call { destination: Some((place, _)), .. } = &block.terminator {
    if place.is_simple() {
        let local = place.local();
        if mir.locals.get(local).and_then(|l| l.name.as_ref()).is_some() {   // :349
            st.locals.insert(local, InitState::Init);
```

### 5.2 Evidence — `examples/e01b_string_concat.sha` (7 lines)

`target\d1-evidence\mirA3_e01b.txt`, locals table (lines 9-44):

| local | name | type |
|---|---|---|
| 0 | `نص1` | `TypeId(7)` Str |
| 1 | `نص2` | `TypeId(7)` Str |
| 2 | **`نص3`** | **`TypeId(0)` — Number** (collateral typing defect) |
| 3 | **`None`** | `TypeId(7)` Str |

and block 0's terminator is `Call shahin_string_concat(…) { destination: Some((Local{3}, 1)) }`
(lines 100-146; `destination:` at `:128`), followed by block 1 `local2 = Use(TypeId(0), Copy(TypeId(7), Local{3}))` — a
**shallow pointer alias** from the temp into the source variable.

Consequences:

* `local3` never receives `Init` (unnamed → `:349` fails) → its two scheduled drops are
  `blk=2 stmt=0 style=Dead` and `blk=2 stmt=1 style=Dead` (`pruneA1.txt:60-61`) → pruned.
* The owned concatenated string is destroyed nowhere → gate
  `missing drop: local 3 (type id 7, registered is_drop)` — **correct**.
* `local2` (`نص3`) is typed `TypeId(0)` = `Number`, so `need_drop` = `NoDrop` and the gate
  never asks for it — hiding the fact that it aliases the same buffer.

### 5.3 Contract

* **Authoritative site:** `src/ast_to_mir.rs` — the lowering should bind the call result
  *directly* to the source variable (`destination = Local 2`) instead of routing through an
  unnamed temp plus a shallow `Copy`, and should type `نص3` as `Str`.
  **FORBIDDEN this session.**
* **Permitted stopgap:** drop the `name.is_some()` predicate at `:349` so *every* call
  destination is initialised.
* **Acceptance test:** `examples/e01b_string_concat.sha` clears
  `OGA-DROP-MISSING-DROP` (`drop_sites_checked` 2 → 3, `dblfree_violation = 0`), and the
  program actually runs (`shahin.exe` end-to-end, not gate-only).
* **Risk:** **high breadth.** The comment at `:342-345` states the narrowing was deliberate;
  un-scoping it changes scheduling for *every* compiler temporary that is a call destination
  across the entire corpus. Because `local2` holds a **shallow alias** of `local3`, freeing
  `local3` leaves `نص3` dangling — correct only because `نص3` is (wrongly) typed `Number`
  and is not used after the print. **This stopgap must not be applied without a full-corpus
  `DBLFREE`/`drop_violation`/UAM delta and an explicit owner sign-off**; the real fix is the
  (forbidden) lowering change.

### 5.4 Implementation result (2026-10-21)

The owner authorized continuing the stopgap. The declaration-name restriction was removed;
call destinations are now initialized on their normal-return edge only. DBLFREE uses the
same edge rule for distinct unwind successors, and repeated fixpoint visits no longer inflate
site/diagnostic counts. The current backend emits plain calls and ignores `unwind`, so a
shared normal/unwind target follows the normal-only convention until the backend implements
unwinding.

* `call_destination_initializes_only_on_normal_return` verifies distinct normal/unwind
  states and that elaboration keeps only the valid normal-return drop.
* `dblfree_call_destination_is_initialized_only_on_normal_return` and
  `dblfree_call_with_shared_target_uses_backend_normal_edge` pin the gate behavior.
* `cargo test --lib ownership_gate::tests`: **144 passed**;
  `cargo test --lib drop_elaboration::tests`: **32 passed**.
* `examples/e01b_string_concat.sha`: baseline **Reject** (one missing-drop finding);
  updated compiler **Accept**, exit 0, with no DROP or DBLFREE findings.
* `compiler/combined.sha`: baseline **3 missing-drop + 79 DBLFREE** findings; updated
  **1 missing-drop + 100 DBLFREE** findings (7 R1, 3 R2, 90 R3), still Reject. The remaining
  missing drop is local 14 (type 21). The DBLFREE increase is exposed by the corrected
  call-edge state and remains under triage; therefore the corpus-wide RC-3 closure is still
  **OPEN**.

---

## 6. RC-4 — the drop-flag machinery is dead code (3 whole rows + 79 dblfree rows of 1 MIXED row)

### 6.1 Defect — two independent layers, both in one permitted file

**Layer 1 — flags are never created.**

* `drop_flags` (`src/drop_elaboration.rs:119`) is written **only** by
  `get_or_create_drop_flag` (`:445-454`).
* `field_drop_flags` (`:121`) is written **only** by `get_or_create_field_drop_flag` (`:462-471`).
* Repository-wide grep for `get_or_create_drop_flag(` / `get_or_create_field_drop_flag(`
  returns **only the two definitions — zero production call sites.** The only other
  `needs_drop_flag` references are the module's own unit tests (`:1045`, `:1092`).
* Therefore `insert_drop_flag_inits` (`:913`) iterates an empty map and inserts nothing.

**Layer 2 — even a "guard" would not be a guard.**

* `DropStyle::Conditional` arm (`:799-823`): when `drop_flags.get(&local)` is `None` — always —
  it falls to `else { new_instructions.push(instr.clone()); }` → **unguarded drop**.
* The `Open` per-field arm (`:878-893`): when `field_drop_flags.get(&…)` is `None` — always —
  it falls to `// No per-field flag — generate unconditional field drop` (`:884`) → **unguarded field drop**.
* Even the *taken* branches (`:815-819` and `:881-889`) only `Assign` the flag value into a
  synthetic `cond_reg` and never emit a `SwitchInt` on it. A repository-wide grep for
  `drop_flag|needs_flag|flag_id + 1000` matches **only `drop_elaboration.rs`**, i.e. nothing
  anywhere consumes `cond_reg`. The flag is read and discarded; the drop stays unconditional.

Meanwhile `needs_flag` **is** populated from the CFG-insensitive linear scan
(`mark_initialized` `:432`, `mark_maybe_initialized` `:441`, and the `Drop` arm at `:700`,
which requires `init_states[local] == MaybeInit`), while the emit decision uses the
CFG-correct `point_states` (`drop_style_at` `:197-226`). The two disagree exactly at join
blocks — precisely where a flag is required.

### 6.2 Evidence — the correspondence is 1:1

**G5 — `tests/features/test_question_simple.wtd`** (and its `_-_Copie` twin)

`pruneA2.txt:4-7`:
```
[DROPPRUNE] fn=Some("w_divide_result") blk=4 stmt=1 place=Local{local:5} style=Conditional
[DROPPRUNE] fn=Some("w_divide_result") blk=4 stmt=5 place=Local{local:3} style=Conditional
```
yet the final MIR `target\d1-evidence\mirA3_g5.txt:283-325` block 4 contains **bare**
`StorageDead(6)`, `Drop(Local 5, 0)`, `StorageDead(5)`, `StorageDead(4)`, `Drop(Local 3, 1)`,
… with **no flag local, no `StorageLive(flag)`, and no `SwitchInt` anywhere in the dump**.
Gate: `DBLFREE-R3` for `local 5` and `local 3` — exactly the two `Conditional` sites.

**`compiler/combined.sha`** — `pruneA2.txt` records `Conditional=72`; the `DBLFREE-R3`
places are `local 18`, `local 8`, `local 75`, `local 9` — the **same locals** seen
`style=Conditional` (e.g. `blk=5 stmt=9 local 18`, `blk=5 stmt=20 local 8`,
`blk=74/79/84/89 local 75`).

**G6 — `compiler/token_stream.sha`** — `Conditional=0`, `OpenProj=105`; the `DBLFREE-R3`
rows are `Local { local: 7, projection: [Field(0..3)] }`, i.e. the products of the **`Open`**
per-field arm → Layer 2, second branch.

The gate's own counters corroborate the split: for `token_stream`,
`drop_violation=0` (a different drop-elaboration check passes) while `dblfree_violation=4`
(the path-conditional check fails).

### 6.3 Contract

* **Site:** `src/drop_elaboration.rs` — **PERMITTED**.
* **Proposed fix (in dependency order):**
  1. Feed `needs_flag` / `drop_flags` from the **CFG-correct `point_states`**: any local whose
     state at a drop location is `MaybeInit` must get a flag (the current `:700` linear-scan
     predicate is insufficient).
  2. Make the emitted guard a real control-flow guard — split the block and emit
     `SwitchInt(flag) → [drop, skip]` — because copying the flag into `cond_reg` is a no-op.
     The same applies to the per-field arm at `:881-893`.
  3. Seed flags per path (definition sites), not once at entry: `insert_drop_flag_inits`
     (`:913-960`) currently writes a single constant for the whole function, which cannot
     express "true only on the branch that constructed the value".
* **Acceptance test:** `tests/features/test_question_simple.wtd` and `…_-_Copie.wtd` →
  `verdict=Accept` (their only failure is `OGA-DBLFREE`);
  `compiler/token_stream.sha` → `verdict=Accept` (its only failure is `OGA-DBLFREE`);
  `compiler/combined.sha` `dblfree_violation` → 0 with `drop_violation` not regressing;
  `cargo test --lib ≥ 1813 / 0 failed`; the two fixtures still **run**.
* **Risk:** **high.** This changes the shape of drop emission in every function in the
  corpus. Required measurements: full-corpus delta of `dblfree_violation`, `drop_violation`,
  `drop_sites_checked`, plus the MIR-diff of `tests/test_ownership_regression.rs` fixtures.
  Note also `storage`/`StorageDead` interplay and that new `SwitchInt` blocks change block
  numbering, so `MirDropRecord` `Location`s must stay 1:1 with emissions
  (`INV-D-I-3`, `ownership_gate.rs:2988`).

---

## 7. RC-5 — borrow/classification authority channel (7 whole rows + parts of 2 MIXED rows)

**Not a `drop_elaboration` defect.** Root cause and the adjudication requirement are as
established in `AO-CORPUS-REJECT-25-TRIAGE-01.md` §6.3, §6.4, §7 and are *not* re-derived
here:

* **G3 (5 rows)** — implicit `&ذات` receiver auto-borrow synthesised by lowering has
  `BorrowData.fact = None`; `materialize_borrow_facts_ast` materialises facts for
  source-written borrows only → `OGA-07` / `OGA-BORROW-FALSE-RECORD`.
* **G4 (2 rows)** — projected `Field(i)` borrows have no projector representation →
  `OGA-BORROW-UNRESOLVED`, and the gate contradicts itself (`OGA-BORROW` calls the same
  condition an **evidence gap** and reports `Satisfied`, while `OGA-PROV` fails the verdict).
* Closing these changes gate semantics (`Reject` → `Unavailable`) and **still does not make
  the programs runnable** (the `FactId` is genuinely absent). It is an adjudication, not a fix.
* `OGA-UAM-FALSE-COPY` and `OGA-MOVE-FALSE-COPY` inside `compiler/combined.sha` belong to the
  same classification family but were **not separately root-caused** this session — declared
  open, not hidden.

**Requested:** owner adjudication on whether a synthesised auto-borrow / a projected borrow
without a golden `FactId` is (a) a legitimate authority-channel gap → `Unavailable`, or
(b) a real counter-evidence → `Reject` stands. Recommendation after review of §6.4: for
`OGA-BORROW-UNRESOLVED` the gate's own doctrine already says *"never a false record"*, so
**UPDATE 2026-10-19 -- G4 is CLOSED as a fix, not an adjudication.** The G4 rows
are *source-written* `&s.x` borrows (not synthesised auto-borrows): the carrier
lowers them to a structural `Rvalue::Borrow` and passes the reference's
`SourceSpan`, so a golden `BorrowFact` can be materialised for that span. The
defect was that `materialize_borrow_facts_ast` recorded facts only for
`&identifier` while asserting (in its comment) that `&s.x` does not lower to a
borrow. Fixing that host parity (`src/semantic_arena.rs`, owner-authorized, no
gate change) turns both G4 rows `Reject -> Accept` with `OGA-PROV` and
`OGA-BORROW` both genuinely `Satisfied`; no verdict semantics are changed and
no `Reject` is reclassified to `Unavailable`.
See `AO-G4-PROJECTED-BORROW-FACT-PARITY-CLOSURE-01.md`.
The **G3** half of RC-5 (synthesised implicit `&self` receiver auto-borrows)
remains an adjudication exactly as this section states: there is no source span
to anchor, so there is no fact to materialise.

---

## 8. Per-row matrix (pinned expected verdicts)

This table is the expected-verdict regression manifest for the current tree. Any build that
changes a cell is a behavioural change requiring re-triage.

| # | row | failing obligations | class (triage §5) | RC |
|---|---|---|---|---|
| 1 | `compiler/combined.sha` | PROV, UAM, MOVE, BORROW, NLL, DROP, DBLFREE | MIXED | RC-2, RC-3, RC-4, RC-5 |
| 2 | `compiler/lexer_state.sha` | PROV, BORROW, NLL, DROP | MIXED | RC-2, RC-5 |
| 3 | `compiler/token_stream.sha` | DBLFREE | INTENDED (G6) | **RC-4** |
| 4 | `examples/e01b_string_concat.sha` | DROP | INTENDED (G2) | **RC-3** |
| 5 | `tests/basics/test_minimal_kaf.sha` | DROP | INTENDED (G2) | **RC-2** |
| 6 | `tests/features/test_method_call_var.wtd` | PROV, BORROW | **FALSE** (G3) | RC-5 |
| 7 | `tests/features/test_method_full.wtd` | PROV, BORROW | **FALSE** (G3) | RC-5 |
| 8 | `tests/features/test_method_working.wtd` | PROV, BORROW | **FALSE** (G3) | RC-5 |
| 9 | `tests/features/test_methods.wtd` | PROV, BORROW, NLL | **FALSE** (G3; NLL not adjudicated) | RC-5 |
| 10 | `tests/features/test_methods_simple.wtd` | PROV, BORROW, NLL | **FALSE** (G3; NLL not adjudicated) | RC-5 |
| 11 | `tests/features/test_optional_angular.wtd` | DROP | INTENDED (G1) | **RC-1** |
| 12 | `tests/features/test_optional_angular_-_Copie.wtd` | DROP | INTENDED (G1) | **RC-1** |
| 13 | `tests/features/test_optional_simple.wtd` | DROP | INTENDED (G1) | **RC-1** |
| 14 | `tests/features/test_optional_simple_-_Copie.wtd` | DROP | INTENDED (G1) | **RC-1** |
| 15 | `tests/features/test_optional_simple2.wtd` | DROP | INTENDED (G1) | **RC-1** |
| 16 | `tests/features/test_optional_simple2_-_Copie.wtd` | DROP | INTENDED (G1) | **RC-1** |
| 17 | `tests/features/test_question_simple.wtd` | DBLFREE | INTENDED (G5) | **RC-4** |
| 18 | `tests/features/test_question_simple_-_Copie.wtd` | DBLFREE | INTENDED (G5) | **RC-4** |
| 19 | `tests/features/test_struct_ownership_full.wtd` | DROP | INTENDED (G2) | **RC-2** |
| 20 | `tests/features/test_trait_bound_nested.wtd` | DROP | INTENDED (G1) | **RC-1** |
| 21 | `tests/fixtures/ownership_invalid_same_field_borrow.wtd` | PROV | **FALSE** (G4) | RC-5 |
| 22 | `tests/fixtures/ownership_valid_split_borrow.wtd` | PROV | **FALSE** (G4) | RC-5 |
| 23 | `tests/fixtures/ownership_valid_struct_move.wtd` | DROP | INTENDED (G2) | **RC-2** |
| 24 | `tests/reproducers/array_recursion.sha` | DROP | INTENDED (G1) | **RC-1** |
| 25 | `tests/reproducers/debt002_type_mismatch.sha` | *(verdict=Accept)* | NOT A GATE REJECT | Debt-002 codegen |

Pinned hashes of the machine-readable forms:

```
reject25c\INDEX.txt   SHA256 C00F661D15C3FB42875A6009CF7102152966330646AAAEF6BC6591F1E4DAD52E
reject25c\FAILED.txt  SHA256 41DF788A5EA0435917D2DEE71C38F1AEAF43980A4D68994D560372E60046FFCF
```

---

## 9. Authorization matrix (what Phase B actually needs)

| # | change | file | permitted by the current session's constraints? | strengthening? |
|---|---|---|---|---|
| **B1a** | `Open` field expansion: stop treating a `Copy` field read as a field move | `src/drop_elaboration.rs:643-665` | **yes — permitted file** | yes (adds destruction) |
| **B1b** | drop flags: populate from `point_states`, emit a real `SwitchInt` guard, seed per path | `src/drop_elaboration.rs:799-823, 878-893, 913-960` | **yes — permitted file** | yes (turns an unguarded drop into a guarded one; no rule changes) |
| **B1c** | scope-exit drops for `need_drop == Drop` locals (RC-1 candidate B) | `src/drop_elaboration.rs` | **yes — permitted file** | yes (adds drops) |
| **B2** | `needs_drop` type-class fix (`Generic`/`TypeVar`/`Unknown`) | `src/nll.rs:1337,1343` | **no — forbidden legacy file** | yes |
| **B3** | call-result bound to the source variable with correct `Str` typing | `src/ast_to_mir.rs` | **no — forbidden legacy file** | yes |
| **B1d** | un-scope the D3-A `name.is_some()` predicate | `src/drop_elaboration.rs:349` | technically permitted, **but a high-breadth band-aid** | neutral — needs owner sign-off + corpus delta |
| **B4** | `Reject` → `Unavailable` for missing-golden-fact borrows (RC-5) | `src/ownership_gate.rs` + authority channel | **adjudication required** — and it loosens verdicts | n/a |
| **B5** | make `اختر[…]` intern as `ArenaTypeKind::Optional` | `src/semantic_arena.rs` | **not authorized** (not forbidden either) | neutral |
| **B6** | make `Generic` `is_drop: false` | `src/semantic_arena.rs:1283` | **prohibited** | **no — this weakens the gate to make rows pass** |

**Recommended Phase B1 (no authorization beyond "edit the permitted file"):**
`B1a` → `B1b`, in that order, each measured against the pinned §8 manifest.

Rationale: `B1a` is the narrowest (3 whole rows + the struct/Str drop parts of 2 MIXED rows)
and is backed by an explicit codegen contradiction (`mir_to_ir.rs:5139-5171`).
`B1b` closes G5/G6 — 3 whole rows plus 79 `combined.sha` dblfree rows — and is the only
root cause among the INTENDED class whose fix is *both* permitted and *not* a band-aid.

`B1c` is the only candidate that closes the 8 G1 rows without touching `nll.rs`; it must be
validated by **running** the produced binaries (a `Drop` on a `Generic` local must lower to
valid IR), not by gate acceptance alone.

---

## 10. What this document does **not** establish

* It does not close any row. **Zero remediation was applied.** §8 is a pinned expectation
  of *current* behaviour, not a claim of correctness.
* It does not adjudicate RC-5 (7 FALSE rows) or the `OGA-UAM`/`OGA-MOVE` `FALSE-COPY` rows
  inside `combined.sha`.
* It does not verify whether any candidate fix makes the programs *runnable* end-to-end;
  gate acceptance and codegen validity are separate acceptance gates.
* It does not re-derive G5's hand-derived CFG argument (triage §6.5) — it identifies the
  *mechanism* that makes the hand-derived hazard real (unguarded `Conditional`), which is
  a stronger and independently checkable statement.
* The `test_struct_ownership_full.wtd` "missing `MirMoveRecord`" sub-claim of triage §6.2 was
  **not** reproduced (§4.4) and should be re-measured before it is treated as a defect.
* `drop_elaboration.rs`'s `type_needs_drop` (`:475`) is a *third* drop classifier used only
  for field filtering; its agreement with `type_properties_for_kind` was not exhaustively
  compared. It is not implicated by any observed row.

---

## Appendix A — evidence index

| artifact | path |
|---|---|
| all-25 type + gate trace | `target\d1-evidence\traceA1.txt` (driver `traceA1.ps1`) |
| missing-drop ⇄ type-kind correlation | `target\d1-evidence\correlateA1.txt` |
| `DropStyle` trace, G1/G2 | `target\d1-evidence\pruneA1.txt` (driver `pruneA1.ps1`) |
| `DropStyle` trace, G5/G6/MIXED (incl. `Conditional` counts) | `target\d1-evidence\pruneA2.txt` (driver `pruneA2.ps1`) |
| struct-move MIR (RC-2) | `target\d1-evidence\mirA2_struct_move.txt` |
| e01b MIR + locals table (RC-3) | `target\d1-evidence\mirA3_e01b.txt` |
| G5 MIR, unguarded block-4 drops (RC-4) | `target\d1-evidence\mirA3_g5.txt` |
| clean post-revert sweep | `target\d1-evidence\reject25c\{LIST,INDEX,FAILED}.txt` + `*.log` |
| build / test logs | `target\d1-evidence\buildA3.txt`, `target\d1-evidence\lib_final3.txt` |

## Appendix B — exact reproduction

```powershell
cd A:\wtd\wtd
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force
. .\setup_env.ps1
$env:TEMP = 'A:\wtd\.temp\linktmp'; $env:TMP = $env:TEMP; $env:TMPDIR = $env:TEMP

# build + lib suite (expected: 1813 passed / 0 failed / 7 ignored, exit 0)
cmd /c "cargo build --locked  > target\d1-evidence\buildA3.txt 2>&1"
cmd /c "cargo test --locked --lib > target\d1-evidence\lib_final3.txt 2>&1"

# one row, gate report:
powershell -ExecutionPolicy Bypass -File target\d1-evidence\triage25c.ps1

# RC-4 witness (Conditional styles, then the unguarded MIR):
$env:SHAHIN_TRACE_DROPPRUNE = '1'
powershell -ExecutionPolicy Bypass -File target\d1-evidence\pruneA2.ps1
Remove-Item Env:SHAHIN_TRACE_DROPPRUNE

Get-FileHash -Algorithm SHA256 target\d1-evidence\reject25c\INDEX.txt
Get-FileHash -Algorithm SHA256 target\d1-evidence\reject25c\FAILED.txt
```
