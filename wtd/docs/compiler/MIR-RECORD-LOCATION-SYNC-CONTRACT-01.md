# MIR-RECORD-LOCATION-SYNC-CONTRACT-01 — Rev 01

**Status: `CONTRACT REVISION AUTHORIZED` (Order 01). IMPLEMENTATION NOT
AUTHORIZED. GIT MUTATIONS PROHIBITED.**

This revision responds to *AO-MIR-RECORD-LOCATION-SYNC — Contract Revision Order
01*. It changes **no** source, test, MIR, or gate code. It revises only this
document. `AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01.md` §12.8 (the
`block_falls_through` evidence) is retained verbatim.

**Owner rulings incorporated (binding):**

- **Design B** (stable identity on the entity) is the **architectural goal**.
- **Design C** (canonical coordinate + explicit remap) is permitted **only as a
  conditional transitional stage**; it must not become a permanent exception
  without a closure plan.
- Do **not** generalize Design B to all record types at once. Stage 1 is limited:
  it must close `array_borrow` **and** unify block-location semantics.
- **No gate-side re-anchoring** (similarity / nearest) and **no reconstructing
  records from the final MIR** (non-circular).
- Do not change `Accept` / `Reject` / `Unavailable` semantics.
- GVN is recorded **separately** (§6.1), not fixed here.
- Do not infer any pass's safety from its name or from its being disabled in the
  current build (§6.4 knowledge limits).

**Evidence tags:** `[SRC]` source-read (file:line), `[EXE]` measured, `[PROPOSED]`
design awaiting approval, `[OPEN]` unresolved, `[RISK]`.

---

## 0) Scope and exclusions

In scope: this contract only. Out of scope (prohibited by the order): any source
or test edit; implementing Design B or C; gate semantics changes; staging /
commit / stash / reset / clean; expanding scope to fix GVN or LICM.

---

## 1) Reconciliation with Rev 00

| Rev 00 element | Rev 01 disposition |
|---|---|
| "Recommended Design B; C acceptable" | **B is the goal; C is a conditional transitional stage** with an explicit closure plan (§5). |
| "Smallest safe stage" left general | **Concretized** to two ordered stages (§8). |
| `MirInst { id, kind }` mentioned only as an option | **Full comparison** vs. editing `Instruction`, with generation/deletion/move/rewrite analysis (§9). |
| GVN noted inline | **Separated** into §6.1 with the call-path proof. |
| `BlockId` vs index noted | **Full map** of identity vs index and every affected structure (§3, §7). |
| Records listed but unclassified | **Classified** into three categories with justification (§4). |
| T1–T9 conceptual | **Converted to executable acceptance steps** with commands (§12). |
| Knowledge limits implicit | **Explicit** (§6.4, §14). |

---

## 2) The defect, restated with empirical evidence

Two independent mechanisms. `[EXE]` reproduced on `tests/reproducers/array_borrow.sha`
(cwd `A:\wtd\wtd`; exe `A:\opencode_tmp\shahin_t2\debug\shahin.exe`).

### 2.1 Mechanism (a) — intra-block instruction-index shift (the `array_borrow` defect)

**Generated MIR** (`--dump-before canonicalize`), `main` block 1, in order:

```
[0] Assign(0, use(copy(1)))          <-- DEAD: local 0 written, never read
[1] StorageLive(2)
[2] Assign(2, struct_construct("حاويه", {"بيانات": copy(1)}))
[3] StorageLive(3)
[4] Assign(4, borrow(Shared, 2))     <-- the borrow; RECORD emitted at stmt 4
[5] StorageLive(5)
```

**Post-DCE MIR** (`--dump-after dce`), same block:

```
[0] StorageLive(2)
[1] Assign(2, struct_construct("حاويه", {"بيانات": copy(1)}))
[2] StorageLive(3)
[3] Assign(4, borrow(Shared, 2))     <-- now at stmt 3; the record still says 4
[4] StorageLive(5)
```

DCE removed index 0 (`mir_optimize.rs:110-112`, the `else { changes += 1 }` branch),
shifting every later instruction in the block down by one. Gate output `[EXE]`:

```
[GATE-DIAG] [OGA-07] ... borrow ... at block 1 stmt 3 has NO matching BorrowData —
            borrow record missing canonical provenance
[GATE-DIAG] [OGA-BORROW-FALSE-RECORD] ... at block 1 stmt 3 has NO matching
            BorrowData — the binding contract is broken (false record)
```

`OGA-NLL` and `OGA-DROP` are `Satisfied` (they do not key on this borrow's
coordinate). **Block ids stay dense here** (`--dump-gate-records`: idx==id==0..3),
so mechanism (a) is the *sole* cause for this file.

### 2.2 Mechanism (b) — block-coordinate divergence ("defect M-B")

`Location` is `{ block: BlockId, statement: usize }` (`mir.rs:405`) and
`BlockId = usize` (`mir.rs:14`), so the type cannot distinguish a block's
**identity** from its **position in `func.blocks`**. Three conventions coexist:

| Site | Coordinate | Evidence |
|---|---|---|
| borrow matching (emitted side) | **enumerate index `bidx`** | `ownership_gate.rs:2312-2315` |
| `collect_emitted_moves` | **enumerate index `bidx`** | `ownership_gate.rs:804-806` |
| `collect_emitted_drops` | **`block.id`** ("P1 coordinate unification") | `ownership_gate.rs:895-902` |
| terminal re-anchor (`effective_record_location`, `effective_drop_location`) | **`rec.location.block` used directly as a Vec index** (`func.blocks.get(rec.location.block)`) | `ownership_gate.rs:769-778`, `785-794` |

`collect_emitted_drops`'s own doc names the consequence `[SRC]`:

> "…the two can diverge (canonicalize renumbers blocks, merge concatenates, block
> removal leaves ids non-dense), which is defect M-B." (`ownership_gate.rs:891-894`)

### 2.3 Why the gate is currently correct only by coincidence

Ids equal positions only while (i) `add_block` keeps `id == blocks.len()`
(`mir.rs:795-799`) and (ii) no transform removes a block without renumbering.
`canonicalize` renumbers (restoring id==position but *changing* ids), and `dce`
retains unreachable-block removals **without** renumbering (`mir_optimize.rs:71`)
— breaking (ii). Both the "verdict is right" and "verdict is wrong" outcomes are
therefore coordinate-dependent.

---

## 3) Block identity vs. vector index — explicit map  `[SRC]`

| Aspect | Rule today | Evidence |
|---|---|---|
| Identity value | `BlockId = usize`; assigned at creation as `id = blocks.len()` | `mir.rs:14`, `mir.rs:795-799` |
| Declared identity field | `BasicBlock.id: BlockId` | `mir.rs:582-583` |
| Where identity is *rewritten* | `renumber_blocks`: `block.id = old_to_new[id]` (new = position); also updates `entry`, `return_block`, terminator refs | `mir_canonicalize.rs:439-464` |
| Where identity is assumed == index | DCE reachability `reachable.insert(0)`, `blocks.get(block_id)`, `successor < blocks.len()` | `mir_optimize.rs:41,46,49` |
| Where identity is assumed == index | gate borrow loop, `collect_emitted_moves` (`bidx`) | `ownership_gate.rs:2312-2315`, `804-806` |
| Where identity is used as an index | terminal re-anchors `func.blocks.get(rec.location.block)` | `ownership_gate.rs:773`, `789` |
| Where positions change without renumber | DCE block removal `blocks.retain(...)` | `mir_optimize.rs:70-72` |

**`[PROPOSED]` canonical rule (Design-C transitional; survives into Design B):**

1. `block.id` **is** the block identity; it is **not** the vector index.
2. `BlockId` must never index `func.blocks` directly. All conversions go through
   one validated helper `block_index_by_id(func, id) -> Option<usize>` (built as
   an id→index map; `debug_assert!` uniqueness).
3. Either a transform preserves `id == index` (by renumbering after any removal),
   or it updates every consumer via the map — never by assumption.

---

## 4) Record inventory and classification  (Revision 6) `[SRC]`

Classification key: **I** = stable identity required (goal: Design B);
**C** = canonical coordinate + explicit remap (Design C transitional);
**R** = rebuilt analysis record (not persisted across the pass pipeline).

| # | Structure | Field(s) | Class | Justification |
|---|---|---|---|---|
| 1 | `BorrowData` (`mir.rs:298-313`) | `location` | **I** | Gate-critical; matched against a specific instruction by exact coordinate (`ownership_gate.rs:2327`, `3166`). `Borrow` is non-pure (`optimizer_contract.rs:41`) so it is never legitimately DCE-deleted intra-block, only relocated. Stable id removes coordinate fragility (mechanism a). |
| 2 | `MirMoveRecord` (`mir.rs:325-337`) | `location`, `terminal` | **I** | Gate-critical; matched by `effective_record_location` against `collect_emitted_moves` (`ownership_gate.rs:1440,1695-1700`). Same fragility. |
| 3 | `MirDropRecord` (`mir.rs:370-386`) | `location`, `terminal`, `retired` | **I (already satisfied)** | Already identified by a stable `DropId` carried **inside** `Instruction::Drop(place, id)` (`mir.rs:823-836`, `844-861`); retirement is identity-based (`mir.rs:921-957`). This is the proven template for rows 1–2. Keep as-is. |
| 4 | `method_origins: HashMap<BlockId,…>` (`mir.rs:673`) | keys | **C** | Block-keyed map, not instruction-keyed; its semantic relation is "the block containing the Call terminator" (`mir.rs:671-672`). Needs the canonical block coordinate + remap on renumber/merge, not an instruction id. |
| 5 | `OpaqueTypeDef.defining_location` (`mir.rs:691`) | `defining_location` | **C** | A definition site, read by `borrow_check` (`borrow_check.rs:2084-2174`), not by the gate. Coordinate + remap. |
| 6 | `YieldPoint.location` + `resume_block`/`drop_block` (`mir.rs:728-735`) | location + BlockId | **C** | Coroutine metadata; block-referencing. Coordinate + remap. |
| 7 | `promoted: Vec<MirFunction>` (`mir.rs:664`) | nested functions | **C (recursive)** | Each nested function has its own coordinate space; the remap must recurse. |
| 8 | `borrow_source: Vec<Option<LocalId>>` (`mir.rs:670`) | none | **excluded** | Local-indexed, not location-indexed (`ownership_gate.rs:2305` uses it as local→source). No remap needed unless the audit finds an undocumented dependency. |
| 9 | analysis-local `location` fields — `borrow_check.rs:61`, `move_tracking.rs:40/49`, `detector_nll.rs:52`, `nll.rs`, `ownership.rs`, `drop_elaboration.rs:197/215`, `memory_ssa.rs:48/134` | `location` | **R** | Rebuilt per analysis run / live in a solver; never read after the pass pipeline. Out of the cross-pass problem. |

**Rows 1–2 are the target of Stage 1's identity work.** Row 3 is the model to
emulate. Rows 4–7 are block-coordinate structures to be unified in Stage 1 and
carried into Design B. Row 8 is excluded with reason. Row 9 is out of scope.

---

## 5) Canonical identity decision  (Revision 1) `[PROPOSED]`

### 5.1 Design B — architectural goal

Every record that must remain tied to a specific MIR instruction is identified by
a **stable id that travels with the instruction**, not by a coordinate. The proof
of concept already ships: `Instruction::Drop(place, DropId)` with its doc
`[SRC]`:

> "the id travels on the instruction, so the gate can compare the committed
> schedule against the shipping MIR after every permitted transformation
> (relocation, merge, renumber, unreachable-block removal) without coordinate
> guessing." (`mir.rs:823-836`)

Under B, relocation / merge / renumber require **no** record maintenance; only
deletion requires an explicit report. Orphan (id with no instruction) and
unregistered (instruction with no id) are direct detections, never reconstructions.

### 5.2 Design C — conditional transitional stage

Coordinate-based, but with (i) one canonical coordinate and (ii) an **explicit,
pass-reported remap**. It is admitted **only** for Stage 1, and only with the
closure plan of §5.3.

### 5.3 Closure plan (mandatory, so C cannot become permanent)

Stage 1 (C) must be followed, before this workstream closes, by a Stage 2 that
converts rows 1–2 to Design B (stable ids), at which point C's coordinate/remap
machinery for rows 1–2 is deleted. Rows 4–7 may remain C permanently **if** the
contract demonstrates a coordinate (not an instruction id) is the correct
semantic key for them — that demonstration is a Stage-2 deliverable, not assumed.

### 5.4 Forbidden (owner constraints)

No gate-side similarity/nearest rebinding; no circular reconstruction; no silent
legalization of a lost record.

---

## 6) Pass audit  (Revisions 4 and 8) `[SRC]`

Shipping pipeline (`pass_manager/mod.rs:251-263`; driven in `main.rs:2240-2318`):

`canonicalize → mir-validate → constant-fold → dce → copy-propagation → gvn →
licm → mir-validate → mir-to-ir` (mir-to-ir runs **after** the gate).

| Pass | Removes instrs | Removes/merges blocks | Renumbers ids | Assumes id==index | Maintains records | In pipeline |
|---|---|---|---|---|---|---|
| `canonicalize` (`mir_canonicalize.rs:6`) | via `remove_empty_blocks` (`:29`, drain `:81`) | yes `merge_linear_blocks` (`:99`, `remove :126`, append `:133`) | yes (`:89`, `:145` → `renumber_blocks :439`) | no (uses `find(\|b\| b.id==…)`) | **no** | **yes** |
| `constant-fold` (`mir_optimize.rs:333`) | no (in-place `*rvalue = folded` `:344`) | no | no | no | n/a | yes |
| `dce` (`mir_optimize.rs:29`) | **yes** (`block.instructions = new_instructions` `:129`; drop branch `:110-112`) | **yes**, `blocks.retain` `:71` (**no renumber**) | no | **yes** (`:41,46,49`) | drop ids only (`:59-68`, caller `pass_manager/mod.rs:88-100`) | **yes** |
| `copy-propagation` (`mir_optimize.rs:632`) | no (in-place `:645`) | no | no | no | n/a | yes |
| `gvn` (`mir_optimize.rs:900`) | no | no | no | no | n/a | **yes (no-op, §6.1)** |
| `licm` (`mir_optimize.rs:1028`) | **no — stub `let _ = (func, cfg); 0`** | no | no | no | n/a | **yes (no-op)** |
| `mir-validate` (`pass_manager/mod.rs:22`) | no | no | no | no | n/a | yes |
| `loop_optimization` (`mir_optimize.rs:761`) | yes (`:828`) | yes (preheader) | — | — | no | **no (not wired)** |
| `simplification` (`mir_optimize.rs:1092`) | yes (`:1153`) | — | — | — | no | **no (not wired)** |

**Live coordinate-mutating passes: `canonicalize` and `dce` only.**

### 6.1 GVN — separate, audited, non-active as a defect  (Revision 4)

Call path `[SRC]`:
1. Factory `create_gvn_pass_boxed` (`pass_manager/mod.rs:172-202`) executes
   `let mut funcs = ctx.mir_functions.clone(); let changed =
   global_value_numbering(&mut funcs);` — **the clone is mutated and dropped**;
   `ctx.mir_functions` is never written back.
2. `global_value_numbering(functions)` (`mir_optimize.rs:900-908`) forwards to
   `gvn_on_function(func)` (`:911-937`), which mutates the passed slice in place.

**Conclusion `[SRC]`:** GVN's output does **not** reach production MIR; it is
**not** an active cause of location staleness. It **is** recorded as an `[RISK]`:
it reports `ok_changed` (`pass_manager/mod.rs:182-188`) for a mutation that is
discarded — a latent trap if the write-back is ever "fixed". **Decision per the
order:** leave it out of scope; if evidence later shows a path applying its output
to production MIR, open a separate scope **before** enabling that path.

### 6.2 DCE's own id-as-index

DCE Phase 1 treats ids as indices and retains without renumbering
(`mir_optimize.rs:41,46,49,71`). It is only sound today because `canonicalize`
ran first and renumbered (entry assumed `0` at `:41`). Stage 1 must make this
explicit (renumber or `block_index_by_id`).

### 6.3 Non-wired mutating passes

`loop_optimization` and `simplification` mutate and maintain no records, but are
unreachable from `main`. They are governed by this contract **when enabled**;
they are not a present defect.

### 6.4 Knowledge limits  (Revision 8)

- We can assert `canonicalize`/`dce` are the only **live** mutators because the
  pipeline is read directly (`pass_manager/mod.rs:251-263`, `main.rs:2240-2318`).
- We **cannot** claim any pass is safe merely because it is named or currently
  disabled; `gvn`'s discard is evidenced (`pass_manager/mod.rs:179`), `licm`'s
  stub is evidenced (`mir_optimize.rs:1028-1031`), but *re-enabling* either
  requires re-audit.
- The arena path (`main.rs:2240-2318`) and the non-arena path
  (`main.rs:1655-1760`) run the *same* named passes; the coordinate analysis is
  common, but the two entry points were not diffed line-by-line here `[OPEN-O6]`.

### 6.5 Additive amendment -- drop-pipeline coordinate mutators  (Rev 01-A)

The original section 6 audit enumerated only the `pass_manager` optimization passes and
concluded "live coordinate-mutating passes: `canonicalize` and `dce` only." That
conclusion holds **for the optimizer**, but it is incomplete for the compiler as
a whole: the **pre-optimizer drop pipeline** also rewrites instruction vectors
and block ids, and therefore also moves live record locations. This amendment
records those mutators (added when Defect 2 was fixed; see
`AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-FIX-01.md`).

| Mutator | Mutates | Record hazard it creates | Now re-anchors |
|---|---|---|---|
| `nll::insert_automatic_drops` | insert instructions per block | shifts a block's serving instruction index past existing `move_records`/`borrows` | **yes** (remap applied per insertion) |
| `drop_elaboration::elaborate_drops_in_mir` | rebuild instruction vectors; may drop instructions and empty blocks | reindexes surviving instructions; removes serving sites | **yes** (`Some(new_idx)`/`None` -> orphan) |
| `drop_elaboration::insert_drop_flag_inits` | insert flag inits at block 0 | shifts block 0's serving indices | **yes** (`old -> old+k`) |

Mechanism added: `MirFunction::apply_statement_remap` (sibling of the existing
`apply_dce_index_shifts`), taking a full old-index -> new-index map
(`Option<usize>`; `None` fails closed to the orphan sentinel). Each mutator
builds and applies its own map immediately after it mutates.

Scope of this amendment: it records **where** re-anchoring is now performed and
**which** records are covered (`move_records` and `borrows`, per the Defect-2
owner decision, Option 1). It does not widen the Stage-1 canonical-identity
target (Design B, section 5.1); it keeps the Design-C transitional mechanism (section 5.2)
honest by extending its coverage. Drop *semantics* are unchanged.

---

## 7) `renumber_blocks` and affected structures  (Revision 5) `[SRC]`

`renumber_blocks` (`mir_canonicalize.rs:439-464`) builds `old_to_new` (new =
position), then rewrites only: `block.id` (`:449`), `entry` (`:454-456`),
`return_block` (`:459-463`), and terminator refs via `update_block_refs`
(`:450`, `:467`).

**Call sites (complete):** `mir_canonicalize.rs:89` (end of `remove_empty_blocks`)
and `:145` (end of `merge_linear_blocks`). `canonicalize` (`:6-22`) drives both in
a fixpoint loop.

**Structures a renumber must keep consistent (current status):**

| Structure | Keyed by | Updated by `renumber_blocks`? |
|---|---|---|
| `borrows[].location.block` | `BlockId` | **no** |
| `move_records[].location.block` | `BlockId` | **no** |
| `drop_records[].location.block` | `BlockId` | **no** (but matched by `DropId`, and drops re-anchor by `block.id` on both sides) |
| `method_origins` keys | `BlockId` | **no** |
| `opaque_types[].defining_location.block` | `BlockId` | **no** |
| `yield_points[].location.block`, `.resume_block`, `.drop_block` | `BlockId` | **no** |
| `promoted[]` (nested) | own space | **no** |
| `BasicBlock.id`, `entry`, `return_block`, terminators | `BlockId` | **yes** |
| rebuilt analyses (`MirCfg`, `memory_ssa`, …) | `BlockId` | rebuilt/invalidated by the pass (`pass_manager/mod.rs:112-113`, `:137-140`) |

**Stage-1 obligation:** `renumber_blocks` (and the two callers) must update **all**
rows that store a `BlockId` — not a subset.

---

## 8) Smallest executable stage that closes `array_borrow`  (Revision 2)
`[PROPOSED]`

Constraints: no gate-side re-anchoring; no record inference from the final MIR.

### 8.1 The minimal mechanism

The only reason the borrow record misses is that **the pass that removed an
instruction did not tell the record-holders**. The pass knows exactly what it did;
it must report a **remap**, and a shared consumer must apply it. That is not
re-anchoring and not inference — it is the pass reporting its own effect.

**Stage 1A — DCE statement remap (closes `array_borrow`).**

1. Extend `dead_code_elimination_reporting` (`mir_optimize.rs:29`) to also return,
   per function/block, the **old→new statement index** for every surviving
   instruction (equivalently, the sorted removed indices per block).
2. In the DCE pass wrapper (`pass_manager/mod.rs:85-101`), apply the remap to
   `func.borrows`, `func.move_records`, `func.drop_records` for that block:
   for each record, set `statement = new_index` via the report; a record whose
   index was *removed* is handled by the explicit-removal rule (§10).
3. This is deterministic and pass-reported; the gate is untouched.

For `array_borrow`: the borrow record at `statement 4` becomes `3`; the emitted
borrow at `3` matches; `OGA-PROV`/`OGA-BORROW` become `Satisfied`; verdict
`Reject → Accept`.

**Stage 1B — block-coordinate unification (required for general soundness; not
needed by `array_borrow`, which has dense ids).**

1. Add `block_index_by_id` (§3) and forbid direct `BlockId`-as-index.
2. `collect_emitted_moves` (`:804-806`) and the borrow loops (`:2312-2315`,
   `:3160-3165`) use `block.id` (matching `collect_emitted_drops`).
3. `effective_record_location`/`effective_drop_location` (`:769-794`) use
   `block_index_by_id` for the terminal `statement = instructions.len()`.
4. `canonicalize` reports the block remap + merged-instruction statement offsets;
   `renumber_blocks` updates all §7 structures.
5. `dce` Phase 1 renumbers after retain (or uses `block_index_by_id`).

### 8.2 Scope table (proposed) `[PROPOSED]`

| Item | Stage 1A | Stage 1B | Stage 2 (B) |
|---|---|---|---|
| `mir_optimize.rs` DCE return type | changed | changed | unchanged |
| `pass_manager/mod.rs` dce wrapper | changed | changed | changed |
| shared remap on `PassContext` | added | extended | removed (rows 1–2) |
| `mir_canonicalize.rs` remap report | — | changed | changed |
| gate emitted-side collectors | — | changed (`block.id`) | unchanged |
| gate `effective_*` | — | changed | unchanged |
| gate matching key for borrows/moves | unchanged | unchanged | **id** |
| `Instruction`/`Rvalue`/`Operand` | unchanged | unchanged | changed (§9) |

**Recommended:** implement **1A first** (smallest, closes the repro), then **1B**
(soundness), measure after each.

---

## 9) Identity carrier: `MirInst { id, kind }` vs. editing `Instruction`
(Revision 3) `[PROPOSED]`

Owner preference: instruction identity belongs to the **instruction**, not to an
instruction *kind*; and the id must be **optional / kind-typed** (not every
instruction needs `BorrowId`+`MoveId`+`DropId`). The two candidate carriages:

| Criterion | **(a) Field inside `Instruction` variants** | **(b) Wrapper `MirInst { id, kind }`** |
|---|---|---|
| Change scope | Every arm of the `Instruction` enum + every constructor/match across the crate; large, pervasive | `BasicBlock.instructions: Vec<MirInst>`; constructors/match sites adjust at the seam |
| Id "travels with the instruction" | yes (per-variant field) | yes (wrapper field) |
| Optional / kind-typed id | natural (only some variants carry one) | needs an `InstId` enum or `Option<StableId>` with a kind discriminant |
| Instruction generation (new instrs) | each constructor chooses whether to mint | wrapper mints centrally at `push_instruction` (`mir.rs:597-599`) |
| Legitimate deletion | id disappears with the variant | id disappears with the wrapper |
| Movement (LICM-style) | id moves with the value | id moves with the wrapper |
| In-place rewrite (`constant-fold` `:344`, `copy-prop` `:645`) | must decide id stability on rewrite | rewrite must **preserve** the wrapper id (a rewrite is not a new instruction) |
| Match ergonomics | matches stay on `Instruction` | many `match inst.kind` adjustments |
| Verdict semantics | unchanged | unchanged |

**`[OPEN-O3]`** Whether `MirInst` can be introduced **without breaking existing
MIR interfaces** (`BasicBlock.instructions` is consumed widely; e.g.
`mir_to_ir.rs`, validators, analyses). This is **not** approved until a
compile-time spike (not authorization to change semantics) proves the seam is
contained. Required documented semantics before approval:

- **Creation / stabilization:** (proposed) mint at the authoritative commit point
  (mirror `commit_drop_schedule`, `mir.rs:823`) so ids are assigned once and are
  stable thereafter.
- **Movement:** id preserved.
- **In-place rewrite:** id preserved (rewrite ≠ new entity).
- **Legitimate deletion:** reported by id → retires the record.
- **Illegitimate loss:** id referenced by a record but absent from the MIR →
  orphan gap (fail closed).
- **No reuse / no collision:** ids unique per function; monotonic allocator; never
  recycled (`debug_assert` uniqueness, cf. the R-D post-condition `mir.rs:867-886`).

---

## 10) The invariant, legitimate vs. illegitimate removal, and loss detection

`[PROPOSED]`.

- **INV-R1 (identity stability).** A recorded site keeps its identity across
  relocation, merge, renumber, and unrelated deletion.
- **INV-R2 (1:1 coverage, both directions).** Every live record ⇄ exactly one live
  serving instruction (generalizes R-D, `mir.rs:867-886`).
- **INV-R3 (conservation).** A live recorded site disappears only via an explicit,
  recorded reason; otherwise it is an evidence gap.
- **INV-R4 (no guessing).** No consumer resolves a record by proximity/similarity.

**Legitimate removal:** (i) whole block removed (`retire_whole_block_removals`,
`mir.rs:921-942`); (ii) a proof-carrying pass reports the removal by id (DCE's
`removed_drop_ids`, `mir_optimize.rs:56-68` → `retire_drops`).

**Illegitimate:** any unreported intra-block instruction loss, or any record whose
block survived but whose instruction vanished (R-7 rule, `mir.rs:921-927`).

**Loss detection — current status (an important, previously implicit finding):**

- Direction A (instruction with **no** record): **detected** for borrows/moves
  (`ownership_gate.rs:3160-3184`; moves `:1695-1707`; drops `:2670`).
- Direction B (record with **no** serving instruction): **detected for drops**
  only (`ownership_gate.rs:2737`; tests `:5518-5534`). For **borrows/moves there
  is no Direction-B check** — `2b-ii` (`:3186-3235`) validates each record's
  `fact`, not that a serving instruction exists. `:3159`'s "orphan" is Direction A.
- **Consequence:** after the Stage-1 remap, if a borrow instruction were ever
  silently lost with its record left live, the gate would not catch it — a
  non-vacuity hole. Stage 1 must not rely on Direction B for borrows; a Direction-B
  add is a **Stage-1B or Stage-2 hardening item** with its own differential
  (because adding new detection can change verdicts). `[OPEN-O7]`.

---

## 11) Risk analysis

| Risk | Mechanism | Mitigation |
|---|---|---|
| Remap off-by-one | DCE removal index arithmetic | pass-reported map; unit test at the exact `array_borrow` shape (§12 T5) |
| Remap of a *moved* (merged) instruction | `merge_linear_blocks` append (`mir_canonicalize.rs:133`) | canonicalize emits block map + statement offsets (§8.1B) |
| Id/position drift | `dce` retain w/o renumber (`:71`) | Stage-1B: renumber or `block_index_by_id` |
| Record reused by wrong instruction | coordinate collision after shift | exact key + uniqueness `debug_assert`; Design B removes the class |
| Silent loss becomes legal | remap turns an orphan into a match | only pass-reported maps; Direction-B detection (§10) |
| New detection changes verdicts | adding Direction-B | separate differential; never bundled silently |
| `method_origins` stale after renumber | not updated (`§7`) | Stage-1B updates all `BlockId`-keyed rows |
| GVN write-back trap | discarded clone (`§6.1`) | out of scope; recorded as `[RISK]` |

---

## 12) Executable acceptance criteria  (Revision 7) `[PROPOSED]`

Environment (Windows/PowerShell), per the project harness:

```
$env:SHAHIN_LLVM_PREFIX='C:\llvm\dummy_llvm'
$env:PATH='C:\Users\user\.cargo\bin;C:\msys64\mingw64\bin;'+$env:PATH
$env:CARGO_TARGET_DIR='A:\opencode_tmp\shahin_t2'
$exe='A:\opencode_tmp\shahin_t2\debug\shahin.exe'
```

| Id | Criterion | Command / method | Pass condition |
|---|---|---|---|
| T1 | `array_borrow` closed | `cd A:\wtd\wtd; & $exe --dump-gate-report tests/reproducers/array_borrow.sha` | `verdict=Accept`; `OGA-PROV`/`OGA-BORROW` `Satisfied` |
| T2 | renumber/merge round-trip | unit test: emit a record, run `mir_canonicalize::canonicalize`, assert record still matches its instruction | record’s serving instruction found; verdict unchanged |
| T3 | illegitimate intra-block loss (Direction B) | unit test: delete a serving borrow instruction without retiring its record | **not** `Accept` — `Unavailable`/obligation failure |
| T4 | unregistered instruction (Direction A) | unit test: borrow instruction with no record (cf. `ownership_gate.rs:3974`) | obligation failure; never `Accept` |
| T5 | DCE shift at unit level | unit test reproducing §2.1 (dead `Assign` before a `borrow`) | record follows the instruction; emit/miss balance restored |
| T6 | legitimate whole-block removal | existing tests `ownership_gate.rs:5850-5891`, `pass_manager/pipeline.rs:229-308` | still pass unchanged |
| T7 | corpus differential | `C:\Users\user\AppData\Local\Temp\opencode\corpus_sweep.ps1` (deleted in cleanup commit e25a6a0c; env `SWEEP_EXE`, `SWEEP_CSV`) vs. Rev-00 baseline | **exactly** `array_borrow` `Reject→Accept`; **zero** `Accept→Reject`; all else identical |
| T8 | lib suite unchanged | `cargo test --lib` in `A:\wtd\wtd` | identical to baseline (`1699 passed / 29 failed / 7 ignored`) |
| T9 | determinism | `& $exe --determinism <file>` (repeat) | byte-identical across runs |
| T10 | no scaffolding | `Select-String -Path src\*.rs -Pattern 'SHAHIN_LEGACY|legacy_block_cleanup'` | empty |

**Non-regression principle:** T7 is the gate’s safety net — healthy paths must not
regress. T3/T4 are the **non-vacuity** tests (detection of illegitimate loss must
survive). T6 is the **explicit-retirement** test (legitimate deletion stays
legitimate).

---

## 13) Unresolved issues  (Revision 8)

| Id | Issue | Why not resolvable from current evidence |
|---|---|---|
| O1 | Design **B** or **C** for Stage 1 scope | owner decision (§5) |
| O2 | GVN write-back discrepancy | out of scope; needs a separate ticket (§6.1) |
| O3 | `MirInst { id, kind }` seam containment | requires a compile-time spike; not yet run (§9) |
| O4 | Rows 4–7: stable id vs. canonical coordinate | depends on whether a coordinate is the true semantic key; a Stage-2 deliverable (§5.3) |
| O5 | Is `block.id` the single canonical coordinate | recommended yes (drops already use it, `ownership_gate.rs:895-902`); owner confirmation requested |
| O6 | Arena vs. non-arena entry-point parity | two pipelines not line-diffed here (§6.4) |
| O7 | Borrow/move Direction-B orphan detection | absent today (§10); add as Stage-1B/Stage-2 with its own differential |
| O8 | Whether `defining_location`/`yield_points` can even be reached post-pipeline | only fully knowable with instrumentation; deferred |

---

## 14) Review checklist (acceptance gate)

The following must be answerable from this contract before approval:

- [x] Smallest safe implementation that closes `array_borrow` — §8.1 (Stage 1A).
- [x] All affected production paths — §6 (canonicalize, dce live; others audited).
- [x] All records affected by MIR-location changes — §4, §7.
- [x] How a lost record is detected without binding it to a wrong instruction —
      §10 (and the identified Direction-B gap for borrows/moves, O7).
- [x] How legitimate deletion is distinguished from silent loss — §10.

**TÉRMINÉ — awaiting the next architectural decision. No implementation. No git
mutation.**
