# AO-MIR-RECORD-LOCATION-SYNC-1B — Contract and Evidence Order 01

**Status:** `CONTRACT / EVIDENCE` — authorized.
**Implementation:** NOT AUTHORIZED.
**Git mutations:** PROHIBITED (no `add` / `commit` / `stash` / `reset` / `clean`).
**Nature:** read-only investigation + this document. No source, test, MIR, or gate
file was modified.
**Branch / HEAD:** `milestone/i9.3` @ `df1efa21163294ed85ada81906b8ae34d5020691`.
**Governed by:** `AO-MIR-RECORD-LOCATION-SYNC-1A-CLOSURE-REVIEW-01.md` conditions
**C1** (BlockId identity vs. index) and **C2** (DCE and Move-record retirement).

---

## ملخّص تنفيذي (Arabic executive summary)

هذا العقد يجمع أدلة المقروء على مساري العمل A وB. أهم ما ثبت:

1. **مصادر تقادم المواقع أكثر ممّا اعتُقد في 1A.** سجلات `borrows` و`move_records`
   و`drop_records` تُنشأ أثناء التخفيض، ثم يمرّ عليها **مسار تحويل ثانٍ قبل
   `canonicalize`** لم يُذكر في 1A: `generate_mir_from_program` يستدعي
   `mir_optimize::optimize_mir(&mut func.blocks)` (‏`ast_to_mir.rs:6848`)، وهذا
   يستدعي `dead_code_elimination` و`simplification` و`loop_optimization`. والتوقيع
   يستقبل **الكتل فقط** (`&mut Vec<BasicBlock>`) فلا يستطيع هيكليًّا ترحيل أي سجل.
   و1A تُطبّق خريطة الإزاحة على **DCE الخاص بـ PassManager فقط**، لا على هذا المسار.
2. **`BlockId` ما هو إلا `usize`** (`mir.rs:14`)، فالهوية والفهرس متطابقان نوعيًّا؛
   والبوابة نفسها تستعمل الفهرس في `collect_emitted_moves`
   (`ownership_gate.rs:806`) و`effective_record_location` (`:773`)، بينما السجلات
   تحمل الهوية. هذا مصدر خطأ حقيقي ممكن (رفض خاطئ أو — أسوأ — قبول خاطئ عند
   إعادة الترقيم).
3. **C2 ممكن وقابل للبناء، لا مستحيل:** مُسجِّل حقيقة النقل
   (`maybe_record_move_fact_ast`) **لا ينظر إلى حياة الوجهة إطلاقًا**، وشرط DCE
   يسمح هيكليًّا بحذف `Assign(simple_dest, Use(_, Move))`. لذا يلزم **آلية تقاعد
   صريحة** لسجل النقل (على نمط تقاعد `Drop`)، ولا يجوز خفض شدّة `OGA-MOVE`.
4. **لا إغلاق كامل الآن.** العقد يحدّد شروط إغلاق C1 وC2 وخطة تنفيذ مرحلية، دون
   تنفيذها، بانتظار مراجعة العقد والموافقة عليه.

---

**Evidence tags:** `[SRC]` source-read (file:line) · `[EXE]` previously measured (from
1A evidence) · `[PROPOSED]` design awaiting approval · `[OPEN]` unresolved ·
`[RISK]` unproven risk.

---

## 0) Authority, scope, exclusions

**Authority.** This document exists solely to resolve the two open conditions of
`AO-MIR-RECORD-LOCATION-SYNC-1A-CLOSURE-REVIEW-01.md`:

- **C1** — `BlockId` identity vs. vector index; block deletion / merge /
  renumbering can invalidate location-keyed records.
- **C2** — DCE and Move-record retirement: prove DCE cannot legitimately delete a
  Move instruction carrying a live record, **or** design an explicit bounded
  retirement mechanism.

**In scope.** Evidence from actual functions and call paths; a unified proposed
contract; alternatives comparison; a state matrix; acceptance tests; separation of
proven facts from unproven risks; closure conditions for C1 and C2; a staged
implementation plan.

**Out of scope (prohibited by the order).** Editing any source/test/MIR/gate;
implementing 1B; changing `Accept`/`Reject`/`Unavailable`; re-anchoring a record
speculatively; any Git mutation; extending to GVN or LICM.

**Standing constraints (inherited).** Do not change the `Unavailable` cap, verdict
precedence, or gate obligation/diagnostic formats. Preserve record identity and
meaning. Never auto-`Accept` a record whose serving instruction disappeared.

---

## 1) Target invariants (what 1B must establish)

- **INV-1 (block identity):** a `BlockId` denotes a stable block *identity*, never a
  position in `MirFunction::blocks`. No consumer may index `blocks` with a
  `BlockId`, and no producer may reuse an identity for a different block.
- **INV-2 (coordinate completeness):** every block/instruction-set/order transform
  either (a) preserves identities so no record coordinate changes, or (b) emits an
  explicit migration/retirement event consumed by *every* location-keyed structure
  (`borrows`, `move_records`, `drop_records`, `method_origins`, `opaque_types`,
  `coroutine_info.yield_points`, `entry`, `return_block`).
- **INV-3 (instruction index):** established by Stage 1A for the PassManager DCE
  (survivors shifted; removed sites orphaned via `ORPHAN_SENTINEL`). 1B extends the
  same non-rebinding discipline to every other mutating transform.
- **INV-4 (non-vacuity):** a record whose serving instruction is gone is reported
  (orphan/retired-by-identity), never silently rebound and never auto-accepted.
- **INV-5 (non-circular):** retirement/migration is driven by the transform's own
  removal/relocation event, never by re-deriving records from the final MIR.

---

## 2) Workstream A — Block identity and location migration

### A.1 Complete inventory of block-set / block-order mutations

**A.1.1 Shipping path — how MIR reaches the pipeline** `[SRC]`

- Default (shipping) path: `main.rs:2116` binds `mir_functions` from
  `generate_mir_from_program(...)` (`main.rs:2142`; defined `ast_to_mir.rs:6820`).
  Move/borrow carriers are materialized from the analysed AST at `main.rs:2135`
  (`materialize_move_facts_ast`) and `main.rs:2140`
  (`materialize_borrow_facts_ast`).
- The ArenaToMir path (`main.rs:1455-1495`) is **opt-in**: `use_arena` is set only
  by `--arena` (`main.rs:785`, gated at `main.rs:1305`). On the default path the
  arena binding at `main.rs:1495` is shadowed by the `main.rs:2116` binding.
  → ArenaToMir is **not** the default shipping MIR.

**A.1.2 Mutations that run on the shipping path** `[SRC]`

| # | Transform | Site | Block set | Block order | Block ids | Instruction set |
|---|---|---|---|---|---|---|
| M1 | Lowering optimization | `ast_to_mir.rs:6848` `optimize_mir(&mut func.blocks)` | may remove | may change | unchanged (or extended) | may remove/relocate |
| M2 | DCE Phase 1 (unreachable) | `mir_optimize.rs:87` `blocks.retain(\|b\| reachable…)` | removes | compacts | **unchanged → gaps** | — |
| M3 | Simplification self-assign | `mir_optimize.rs:1132`, `1156-1160` | — | — | — | removes |
| M4 | Loop-opt hoist | `mir_optimize.rs:801`, `868`, `873-874`, `908` | **inserts** | **changes** | new id = `max+1` | removes (relocates) |
| M5 | `canonicalize` empty blocks | `mir_canonicalize.rs:29-92` | removes | compacts | `renumber_blocks` (`:89`) | — |
| M6 | `canonicalize` merge | `mir_canonicalize.rs:99-148` | removes (`:126`) | compacts (`:141`) | `renumber_blocks` (`:145`) | appends target→pred (`:133`) |
| M7 | `renumber_blocks` | `mir_canonicalize.rs:439-464` | — | — | **reassigns id := position** | — |
| M8 | Pipeline DCE | `pass_manager/mod.rs` wrapper → `dead_code_elimination_reporting_indexed` | removes (Phase 1) | compacts | unchanged → gaps | removes (Phase 2) + Stage 1A shift |

**A.1.3 Not on the shipping path** `[SRC]`

- `inline_small_functions` (`mir_optimize.rs:1416`, adds `param_block` at `:1595`):
  referenced only by its own tests (`:3472`, `:3515`, `:3566`, `:3614`, `:3642`,
  `:3688`). **Not wired** into `optimize_mir`, the pipeline, or lowering.
- `main.rs:2709` `f.blocks.remove(idx)`: inside `inject_drop_loss_for_test`
  (`main.rs:2654`) — test fault injection; compiled in all profiles since
  2026-12-27 (debug-only when written), inert unless `SHAHIN_INJECT_DROP_LOSS` is set.
- Test/analysis-only block mutation: `mir_canonicalize.rs:619-660`,
  `ownership_gate.rs:5950`, `pass_manager/pipeline.rs:234/292`,
  `ownership.rs:5347`, `move_tracking.rs:574-783`, `polonius.rs:1677-2424`,
  `mir_validator.rs:1601-1602`, `mir_type_check.rs:310/335`,
  `liveness_advanced.rs:335`.

### A.2 Where `BlockId` is used as a vector index vs. as an identity `[SRC]`

`BlockId` is defined `pub type BlockId = usize;` (`mir.rs:14`) — there is **no type
distinction** between identity and index.

| Site | file:line | Interpretation | Correct? |
|---|---|---|---|
| DCE reachability seed | `mir_optimize.rs:53,56` (`reachable.insert(0)`, `vec![0]`) | **index** | assumes entry id == 0 |
| DCE successor visit | `mir_optimize.rs:58` `blocks.get(block_id)` | **index** | id-as-index |
| DCE successor bound | `mir_optimize.rs:61` `successor < blocks.len()` | **index** | id-as-index |
| DCE shift-map key | `mir_optimize.rs:167` `(block.id, removed)` | **identity** | correct |
| `apply_dce_index_shifts` | `mir.rs:441-450` keyed by `loc.block` | **identity** | correct |
| `collect_emitted_moves` | `ownership_gate.rs:804-806` `enumerate()`→`block: bidx` | **index** | ✗ vs. records |
| `effective_record_location` | `ownership_gate.rs:773` `blocks.get(rec.location.block)` | **index** | ✗ (terminal records) |
| `effective_drop_location` | `ownership_gate.rs:789` `blocks.get(rec.location.block)` | **index** | ✗ (terminal records) |
| borrow Direction-B | `ownership_gate.rs:2522-2524` `find(\|b\| b.id == bd.location.block)` | **identity** | correct lookup |
| borrow instruction index | `ownership_gate.rs:2528` `b.instructions.get(bd.location.statement)` | **index** | correct (per block) |
| move Direction-B | `ownership_gate.rs:2172-2178` compare with `emitted` (index keys) | **id vs index** | ✗ |
| `retire_whole_block_removals` | `mir.rs:996-1001` (`emitted_drop_ids`, `blocks.iter().map(\|b\| b.id)`) | **identity** | correct |
| `method_origins` | `mir.rs:739` `HashMap<BlockId, MethodOrigin>` | **identity** | unsafe if renumbered |
| DCE liveness id→idx | `mir_optimize.rs:177` `compute_cfg_liveness` | builds id→index | defensive (handles gaps) |

### A.3 Impact of each transform on location-keyed structures `[SRC]`

Location-keyed structures (`mir.rs`): `borrows[].location` (`:298/:302`),
`move_records[].location` (`:325`), `drop_records[].location` (`:370`),
`method_origins: HashMap<BlockId,_>` (`:739`), `opaque_types[].defining_location`
(`:757`), `coroutine_info.yield_points[].location` + `resume_block`/`drop_block`
(`:796/:798/:800`), `entry` (`:697`), `return_block` (`:699`).

| Transform | borrows | move_records | drop_records | method_origins | opaque/yield | entry/return |
|---|---|---|---|---|---|---|
| M1 lowering `optimize_mir` (DCE/simplify/loop-opt) | **not migrated** | **not migrated** | identity-retired only (`ast_to_mir.rs:6857-6863`) | not migrated | not migrated | not migrated |
| M4 loop-opt insert/relocate | **not migrated** | **not migrated** | not migrated | not migrated | not migrated | not migrated |
| M5/M6/M7 canonicalize remove/merge/renumber | **not migrated** | **not migrated** | not migrated (identity guard elsewhere) | **not migrated** | **not migrated** | updated (`:454/:459`) |
| M8 pipeline DCE | **shifted / orphaned** (1A, `mir.rs:437`) | **shifted / orphaned** (1A) | retired by DropId | — | — | — |

**Proof that `renumber_blocks` does not migrate records** `[SRC]`: `renumber_blocks`
(`mir_canonicalize.rs:439-464`) builds `old_to_new` by vector position
(`enumerate`), then updates only `block.id` (`:449`), terminator refs via
`update_block_refs` (`:450`), `mir.entry` (`:454`), `mir.return_block` (`:459`).
No record, `method_origins`, `opaque_types`, or `yield_points` update exists.

**Proof that `merge_linear_blocks` relocates instructions without migration**
`[SRC]`: it removes the target from the vector (`:126`), appends the target's
instructions to the predecessor (`:133`), takes the target's terminator (`:134`),
then renumbers (`:145`). A record at `(target_id, s)` is physically at
`(pred_id, pred_len + s)` afterwards, but still stores `(target_id, s)` — and
`target_id` no longer exists.

**Proof that the lowering optimization structurally cannot migrate records** `[SRC]`:
`optimize_mir` is typed `pub fn optimize_mir(blocks: &mut Vec<BasicBlock>) -> usize`
(`mir_optimize.rs:1383`) and is called as `optimize_mir(&mut func.blocks)`
(`ast_to_mir.rs:6848`) — it never receives the `MirFunction` and therefore cannot
touch `borrows`/`move_records`/`drop_records`. It is **opt-out**, not opt-in:
`if std::env::var("SHAHIN_NO_MIR_OPT").is_ok() { continue; }` (`ast_to_mir.rs:6844`).
Only drops are reconciled afterwards, by identity diff
(`ast_to_mir.rs:6857-6863`).

### A.4 Current gate behavior (Direction B) and its two failure modes `[SRC]`

- **Moves** `[SRC]`: `evaluate_move` step (1c) (`ownership_gate.rs:2165-2192`). For
  each `MirMoveRecord`, `eff = effective_record_location(func, rec)`
  (`:2174`) and `served = eff.statement != ORPHAN_SENTINEL && emitted.contains((eff, place))`
  (`:2175-2178`), where `emitted = collect_emitted_moves(func)` (`:2172`) keys
  locations by **vector index** (`:804-806`). A non-served record ⇒
  `OGA-MOVE-FALSE-MOVE` (Reject).
- **Borrows** `[SRC]`: `evaluate_borrow` step (1b) (`ownership_gate.rs:2509-2552`).
  `served` looks the block up by **identity** (`find(|b| b.id == bd.location.block)`,
  `:2522-2524`) and then indexes instructions by `statement` (`:2528`), requiring an
  `Assign(_, Rvalue::Borrow(k, p))` with equal `kind` and `place`.
- **Terminal re-anchor** `[SRC]`: `effective_record_location` (`:769-778`) and
  `effective_drop_location` (`:785-794`) compute a terminal record's statement from
  `func.blocks.get(rec.location.block)` — i.e. they read the stored **block identity
  as a vector index**.

**Failure mode F1 — false Reject (fail-closed).** After a merge (M6) or block
removal, the record's block id no longer exists (borrow path: `find` → `None`; move
path: index-keyed `emitted` has no entry) ⇒ the record is not served ⇒ Reject, even
though the transfer/borrow is semantically valid. This is the same class as the
`array_borrow` defect that Stage 1A fixed for instruction indices only.

**Failure mode F2 — false Accept (soundness) `[RISK]`.** `renumber_blocks` maps old
ids to dense new ids by position. A record storing OLD id `k` will, after renumber,
`find`/match whatever block now has id `k` — a *different* block. If that block's
instruction at `statement` happens to be an `Assign(_, Borrow(kind, place))` with the
same `place`/`kind` (borrow path) or an `Operand::Move` of the same `place` at the
same index (move path), the record is **falsely served**. This is precisely the
"record matched to an unrelated instruction" hazard the order requires preventing.

### A.5 Proposed unified contract for C1 `[PROPOSED]`

**Goal (owner ruling O1): Design B — stable identity on the entity. Design C
(canonical coordinate + explicit remap) is only a transitional stage with a closure
plan.**

1. **Make the type distinction real.** Replace the alias `BlockId = usize`
   (`mir.rs:14`) with a distinct newtype (e.g. `struct BlockId(u32)`), and introduce
   a separate `BlockIndex(usize)` for positions. Add accessors on `MirFunction`:
   `block(&self, id: BlockId) -> Option<&BasicBlock>` and
   `block_index(&self, id: BlockId) -> Option<usize>` backed by a maintained
   `id → index` map. Raw `blocks[id]` / `blocks.get(id)` with a `BlockId` becomes a
   type error.
2. **Identity allocation.** `add_block` (`mir.rs:861-864`) is the single allocator;
   it must mint a **never-reused** id (monotone counter, not `blocks.len()`), so a
   removed block's id is never reissued to another block.
3. **No implicit renumber.** `renumber_blocks` (`mir_canonicalize.rs:439`) must be
   removed from the record-bearing path (or restricted to test-only dense form).
   Identity is preserved across canonicalize/merge/DCE.
4. **Explicit migration events.** Each mutating transform (M1, M2, M4, M5, M6, M8)
   must emit a `BlockRewrite` describing: identity removals, identity insertions,
   block reordering, and per-block instruction-index removals/relocations. A single
   `MirFunction::apply_block_rewrite(&mut self, &BlockRewrite)` updates every
   location-keyed structure atomically (generalizing `apply_dce_index_shifts`).
5. **Gate reads identity.** `collect_emitted_moves` (`ownership_gate.rs:797`) must
   key by `block.id` (identity), not `bidx`; `effective_record_location` /
   `effective_drop_location` must resolve the terminal index through
   `block_index(rec.location.block)`, not `blocks.get(rec.location.block)`. This is
   **not** a gate-side re-anchor (prohibited): it is the removal of an index/id
   conflation already in the gate.
6. **Fail-closed unchanged.** A record whose identity block or serving instruction
   is gone is still an orphan (Reject). Retirement is only ever identity-based.

### A.6 Alternatives comparison (impact on MIR interfaces and the gate) `[PROPOSED]`

| Alternative | Principle | Pros | Cons / risks | Gate impact |
|---|---|---|---|---|
| **A-Alt-1 — Unify id == index** | After every block-set/order transform, renumber to dense and migrate everything. | Simple mental model; gate can use either. | Every transform (including lowering) must renumber + update terminators + migrate all records; insert/remove during lowering is frequent; high blast radius; easy to miss a site. | Gate unchanged (index==id) but must be re-audited. |
| **A-Alt-2 — Stable identity (Design B)** *(recommended)* | `BlockId` is an opaque, never-reused identity; positions live in a separate map. | Records never need block migration; matches owner goal; eliminates F1/F2 at the root. | Touches the `BlockId` type and every `blocks[id]` site; needs identity-preserving canonicalize. | Gate switches to identity lookups (removes its own conflation). |
| **A-Alt-3 — Canonical coordinate + explicit remap (Design C)** | Keep numeric ids dense but emit an explicit remap per transform (Stage 1A generalized). | Incremental; reuses 1A mechanism. | Transitional only per owner; must carry a closure plan; still requires every transform to emit a correct map. | Gate unchanged once maps are complete. |

**Recommendation:** adopt **A-Alt-2** as the architectural target, implemented in two
transitional steps: first **A-Alt-3-style** explicit rewrites to stop the bleeding
(covers M1/M2/M4/M5/M6 immediately, including the currently unguarded lowering
path), then promote `BlockId` to an opaque identity and delete `renumber_blocks`
from the record path.

### A.7 State matrix (per transform, desired post-1B behavior) `[PROPOSED]`

| Transform | Block set | Block ids | Records block coord | Records stmt coord | method_origins / opaque / yield | entry/return |
|---|---|---|---|---|---|---|
| M1 lowering DCE | — | unchanged | identity preserved | shifted; removed ⇒ orphan | migrated/retired | migrated |
| M2 lowering/pre-DCE retain | removed | unchanged | orphans if in removed block | — | migrated | migrated |
| M4 loop-opt insert/relocate | +preheader | new identity | relocated via rewrite | relocated via rewrite | migrated | migrated |
| M5 empty-block removal | removed | preserved | preserved | — | migrated | migrated |
| M6 merge | removed | preserved | preserved | offset by `pred_len` via rewrite | migrated | migrated |
| M7 (removed) renumber | — | — | — | — | — | — |
| M8 pipeline DCE | removed | preserved | orphans if block gone | 1A shift/orphan | — | — |

### A.8 Acceptance tests for C1 `[PROPOSED]`

1. **Identity survives merge:** build two blocks `Goto`-linked; put a borrow and a
   move in the target; run `merge_linear_blocks`; assert the records are served by
   the same instructions at their new `(pred, pred_len + s)` coordinates and the
   gate reports Satisfied.
2. **No false Accept after renumber:** construct a record whose old block id equals
   a later block's dense id; assert the gate does **not** match it to the unrelated
   instruction (must be orphan/Reject).
3. **Block-gap detection:** remove a middle block (retain) so ids have gaps; assert
   no consumer indexes `blocks` with an id (`debug_assert`/typed accessor).
4. **Lowering-path migration:** a function whose `optimize_mir` (lowering) removes
   an instruction serving a record; assert the record is shifted/orphaned (not
   stale), with `SHAHIN_NO_MIR_OPT` unset.
5. **loop-opt relocation:** a loop-invariant `Assign` carrying a move record is
   hoisted to a preheader; assert the record's block/statement follow (or the record
   is retired) and the gate does not falsely Reject.
6. **method_origins survival:** record a `MethodOrigin` keyed by block id, merge/
   renumber, assert lookup still resolves.
7. **Terminal re-anchor uses identity:** a terminal move record in a block whose
   identity ≠ index; assert `effective_record_location` resolves the correct block.

### A.9 Proven facts vs. unproven risks (Workstream A)

**Proven `[SRC]`:**
- `BlockId` is `usize`; identity/index are not distinguished by the type.
- `renumber_blocks` does not migrate any location-keyed structure except
  `entry`/`return_block`.
- `merge_linear_blocks` relocates instructions and renumbers without migration.
- `optimize_mir(&mut func.blocks)` at lowering runs by default and structurally
  cannot migrate records; Stage 1A covers only the PassManager DCE.
- The gate itself uses index semantics in `collect_emitted_moves` and the terminal
  re-anchors.

**Unproven risks `[OPEN]`/`[RISK]`:**
- Whether any **corpus** file currently triggers F1/F2 in production (the 1A
  differential found only `array_borrow`, suggesting block-set changes are rare on
  the 459-file corpus — *rarity is not safety*).
- The exact set of lowering-path removals/relocations that fire in the corpus.
- Whether `method_origins` keys are still consulted on the shipping (AST) path
  after canonicalize; only `arena_to_mir` writes them.

### A.10 C1 closure conditions `[PROPOSED]`

C1 may be marked CLOSED when **all** hold:

1. `BlockId` carries identity distinct from index (type-level or equivalent
   enforced accessor), with `add_block` minting never-reused identities.
2. Every shipping block-set/order transform (M1, M2, M4, M5, M6, M8) emits a
   `BlockRewrite` consumed by `apply_block_rewrite`, covering `borrows`,
   `move_records`, `drop_records`, `method_origins`, `opaque_types`,
   `yield_points`, `entry`, `return_block`.
3. The gate derives emitted locations by **identity**, eliminating F1 and F2.
4. Acceptance tests A.8.1–A.8.7 pass, plus the 1A tests remain green and the
   459-file differential shows no new Accept→Reject and no new Reject→Accept.

---

## 3) Workstream B — DCE and Move-record retirement

### B.1 Move-record lifecycle (creation → transforms → gate) `[SRC]`

1. **Recorder (liveness-blind).** `maybe_record_move_fact_ast`
   (`semantic_arena.rs:4230-4261`) records a fact iff the source is a *place*
   (`root_symbol_of_place_ast`, `:4237`), has a span (`:4240`), has a resolvable
   type (`:4246`), and the type class is `Move` or `Unresolved` (`:4249-4252`).
   **It never inspects whether the destination is used.** Hosts: `Bind`
   (`walk_ast_statement` var-decl, `:4052-4060`), `Assign` (RHS of `=` when LHS is a
   field or a bound identifier of a registered type, `:4146-4171`), `StructField`
   (struct-literal field values, `:4177-4187`), `Return` (`:4097-4107`).
2. **Carrier.** `lower_consuming_expression` (`ast_to_mir.rs:2051-2097`) flips to
   `Operand::Move` only when `move_fact_for_span` (`semantic_arena.rs:4037`)
   returns `Some(fact)` (`ast_to_mir.rs:2070`), and emits a `MirMoveRecord` at
   `Location { block: next_block, statement: instructions.len() }` (`:2078-2089`),
   with `terminal = true` for the `Return` host (`ast_to_mir.rs:4299`).
3. **Serving instruction.** `Bind`/`Assign` ⇒ `Assign(dest, Use(ty, Move(src)))`;
   `StructField` ⇒ `Assign(dest, StructConstruct{…, Move(src), …})`; `Return` ⇒
   the block terminator `Return(Some(Move(src)))`.
4. **Transforms.** Lowering `optimize_mir` (M1) → `canonicalize` (M5/M6/M7) →
   pipeline `dce` (M8, Stage 1A shift/orphan). See A.3.
5. **Gate.** `evaluate_move` step (1c) (`ownership_gate.rs:2165-2192`), per A.4.

### B.2 Can a Move instruction carrying a live record be legitimately deleted? `[SRC]`

**Yes — the premise required for C1-style safety is not established; possibility is
constructible.** Argument:

- The recorder is liveness-blind (B.1.1), so a move fact — hence a `MirMoveRecord`
  — can exist for a transfer whose destination is never used.
- DCE Phase-2 removes an `Assign` iff
  `!live_locals.contains(&dest_local) && place.is_simple() && !has_side_effects(rvalue)`
  (`mir_optimize.rs:118-131`).
  `classify_rvalue_side_effect` (`optimizer_contract.rs:36,39`) classifies
  `Rvalue::Use(..)` as `Pure` and `Rvalue::StructConstruct { .. }` as `Pure`.
  Therefore `Assign(dest, Use(_, Move))` and `Assign(dest, StructConstruct{Move,…})`
  are removable when `dest` is a dead simple local.
- Two independent DCE sites perform this: the **lowering** DCE inside
  `optimize_mir` (M1, no migration — `ast_to_mir.rs:6848`) and the **PassManager**
  DCE (M8, Stage 1A shift/orphan).

**Counter-consideration (why it may be rare/absent) `[OPEN]`:** the DCE liveness is
whole-function backward (`compute_cfg_liveness`, `mir_optimize.rs:177`), and
`Instruction::Drop(place, _)` seeds its local live and is always kept
(`mir_optimize.rs:133-137`). A `Move`-class destination typically has a scope-exit
`Drop`, which keeps it live, so its serving `Assign` is usually retained. The
random probes reported in the 1A review (`dead_move.sha`, `dead_move2.sha`) produced
**no** move fact at all (`moves_classified=0`) — i.e. they did not exercise the
liveness-blind recorder with a Move-class source.

**Conclusion.** Impossibility is **not** proven, and the current safety rests on the
unproven premise "a move-carrying destination is never dead." Per the owner ruling,
the severity of `OGA-MOVE` must **not** be lowered, so the correct resolution is
option (2): an explicit, bounded move-record retirement mechanism. A witness that
DCE deletes a *fact-bearing* dead move is a mandatory acceptance artifact of the coming
stage (B.5.1).

### B.3 Proposed bounded, identity-based Move-record retirement `[PROPOSED]`

Mirror the drop model (`mir.rs`), which already separates *identity* from
*coordinate* and uses an explicit, non-circular retirement guard:

- `MirDropRecord` has `id: DropId` and `retired: Option<DropRetireReason>`
  (`mir.rs:370+`); `retire_drops` (`:1017-1023`) retires by identity; the generic
  guard `retire_whole_block_removals` (`:994-1008`) retires a site only when
  **both** its `DropId` vanished **and** its block id vanished. `MirMoveRecord`
  currently has **neither** an id nor a `retired` field.

Proposed changes (design only — not implemented):

1. Add `id: MoveId` and `retired: Option<MoveRetireReason>` to `MirMoveRecord`
   (`mir.rs:325`), with `MoveRetireReason ∈ { DeadInstruction, Unreachable }`.
2. **DeadInstruction retirement (the C2 target).** Extend the DCE reporting path so
   that, alongside the per-block removed-index list, DCE reports the *identity* of
   every removed instruction it is allowed to remove. A new
   `MirFunction::retire_moves_at_removed_sites(&[(BlockId, Vec<usize>)])` retires
   any record whose `(block, statement)` is exactly a removed site (identity,
   non-circular — derived from the removal event, not from the final MIR). This is
   applied at **both** DCE sites (M1 lowering and M8 pipeline).
   - Alternatively/additionally, retire by pre/post identity diff of emitted move
     sites (the pattern already used for drops at `ast_to_mir.rs:6857-6863`).
3. **Whole-block retirement.** Add `MirFunction::retire_moves_in_removed_blocks`
   mirroring `retire_whole_block_removals` (identity of the record's block, not its
   statement). Apply after M1/M2/M5/M6 block removals.
4. **Relocation (M4 / M6).** For loop-opt hoisting and merge, emit an explicit
   `(old_block, old_stmt) → (new_block, new_stmt)` rewrite consumed by
   `apply_block_rewrite` (A.5.4), so a relocated record follows its instruction
   rather than being falsely retired or orphaned.
5. **Gate.** `evaluate_move` (1c) must treat a record with `retired = Some(_)` as
   excluded from the orphan check (analogous to `OGA-DROP-RETIRED`,
   `ownership_gate.rs:204/:2775`). A record that is neither served nor retired stays
   an orphan (Reject) exactly as today. **No verdict-semantics change.**

**Non-circularity (INV-5):** retirement is triggered by the transform's own removal
event (the removed-site list / identity diff), never by scanning the final MIR for
"what looks missing."

**Rejected alternatives:**
- *Refuse to retire; rely on Drop-liveness.* Not proven (B.2); leaves a latent
  false-Reject.
- *Downgrade `OGA-MOVE` orphan to `Unavailable`.* Explicitly rejected by the owner.

### B.4 (N/A — a mechanism is proposed; the gap is not left open)

B.2 establishes constructibility, so B.3 applies rather than "record an explicit
gap." Should the coming stage fail to produce a fact-bearing dead-move witness
(B.5.1), the honest outcome is to record that the *empirical* trigger was not
observed while keeping B.3 in place as defence-in-depth — not to lower severity.

### B.5 Acceptance tests for C2 `[PROPOSED]`

1. **Legitimate dead move (witness).** Construct a function where a fact-bearing
   `Assign(dest, Use(_, Move))` has a dead simple `dest` (no use, no `Drop`). Assert:
   the instruction is removed; the record is `retired = DeadInstruction`; the gate
   does **not** emit `OGA-MOVE-FALSE-MOVE`; the event is not silently accepted as a
   served move.
2. **Illegitimate loss.** Delete a move-serving instruction *without* retirement;
   assert the record stays un-retired and the gate emits `OGA-MOVE-FALSE-MOVE`.
3. **Whole-block loss.** Remove a block containing a move record; assert the record
   is retired by the whole-block guard (not silently matched elsewhere).
4. **Relocation.** Hoist a move-carrying invariant `Assign` to a preheader; assert
   the record follows its instruction (served) and the gate is Satisfied.
5. **No double-claim.** One removed site must not retire two records, and one
   record must not be retired twice; assert idempotence.

### B.6 Proven facts vs. unproven risks (Workstream B)

**Proven `[SRC]`:**
- The recorder is liveness-blind.
- The DCE predicate structurally permits removing move-carrying pure `Assign`s with
  dead simple destinations, at two sites (lowering + pipeline).
- `MirMoveRecord` has no identity and no retirement field (unlike `MirDropRecord`).

**Unproven `[OPEN]`/`[RISK]`:**
- Whether DCE actually deletes a fact-bearing dead move in the corpus (no witness
  yet; the 1A dead-move probes produced no fact).
- The precise interaction of `Drop` liveness with move destinations across all
  host kinds.

### B.7 C2 closure conditions `[PROPOSED]`

C2 may be marked CLOSED when **either**:

- **(a) Impossibility proven:** a proof (with corpus-wide evidence and the
  classification/liveness path) that DCE cannot remove any instruction serving a
  live move record; **or**
- **(b) Bounded retirement implemented:** an identity-based move-record retirement
  mechanism (B.3) covering both DCE sites and whole-block removal, with
  non-circular triggers, tests B.5.1–B.5.5 green, and `OGA-MOVE` severity
  unchanged.

Until then, C2 remains **OPEN**, and `OGA-MOVE` severity stays as-is.

---

## 4) Separation of proven facts from unproven risks (global)

**Proven `[SRC]`:**
1. `BlockId = usize`; identity and index are type-indistinguishable.
2. `renumber_blocks` migrates only `entry`/`return_block`.
3. `merge_linear_blocks` relocates instructions + renumbers without migration.
4. `optimize_mir(&mut func.blocks)` at lowering is default-on and structurally
   cannot migrate records; Stage 1A covers only the PassManager DCE.
5. The gate mixes index and identity for moves and for terminal re-anchoring.
6. The move recorder is liveness-blind; `MirMoveRecord` lacks identity/retirement.

**Unproven `[OPEN]`/`[RISK]`:**
1. Whether the corpus currently triggers F1/F2 or a dead-move deletion.
2. The complete set of lowering-path mutations that fire in the corpus.
3. Whether `method_origins` is consulted post-canonicalize on the AST path.

---

## 5) Staged implementation plan (NOT executed)

**Stage 1B-A — Stop the bleeding with explicit rewrites (transitional, Design C).**
1. Generalize Stage 1A into `BlockRewrite` + `apply_block_rewrite` covering all
   location-keyed structures (A.5.4).
2. Apply it at **M1 lowering** (`ast_to_mir.rs:6848`) and M2/M5/M6/M7, plus M8.
3. Fix the gate's index/id conflation (A.5.5) — moves keyed by identity; terminal
   re-anchor via `block_index`.
4. Tests A.8.1–A.8.7.

**Stage 1B-B — Promote to Design B (recommended target).**
5. `BlockId` → distinct newtype; `add_block` mints never-reused identities;
   introduce `BlockIndex` + `block_index`/`block` accessors; delete
   `renumber_blocks` from the record path.
6. Convert remaining `blocks[id]` sites to accessors (typed enforcement).

**Stage 1B-C — Move-record retirement (C2).**
7. Add `MoveId` + `retired` to `MirMoveRecord`; implement
   `retire_moves_at_removed_sites` and `retire_moves_in_removed_blocks`; wire into
   both DCE sites and block-removing transforms; exclude retired records from the
   1c orphan check.
8. Tests B.5.1–B.5.5, including the fact-bearing dead-move witness.

**Cross-cutting guard.** The 459-file differential must show no new Accept→Reject
and no new Reject→Accept after every stage; the 1A tests remain green; the 29
pre-existing lib-test failures are untouched.

---

## 6) Evidence index

- `mir.rs`: `:14` `BlockId`, `:298` `BorrowData`, `:325` `MirMoveRecord`, `:370`
  `MirDropRecord`, `:405` `Location`, `:414` `ORPHAN_SENTINEL`, `:437`
  `apply_dce_index_shifts`, `:687` `MirFunction`, `:695-740` fields
  (`entry`/`return_block`/`borrows`/`move_records`/`drop_records`/`opaque_types`/
  `borrow_source`/`method_origins`), `:757` `defining_location`, `:796` yield
  location, `:861` `add_block`, `:876` `add_borrow`, `:883` `add_move_record`,
  `:960` `emitted_drop_ids`, `:975` `drop_block_map`, `:994`
  `retire_whole_block_removals`, `:1017` `retire_drops`.
- `mir_canonicalize.rs`: `:6` `canonicalize`, `:29` `remove_empty_blocks`, `:81`
  drain, `:99` `merge_linear_blocks`, `:126` remove, `:133` append, `:145`
  renumber, `:158` `normalize_terminators`, `:439` `renumber_blocks`, `:454`
  entry, `:459` return_block, `:467` `update_block_refs`.
- `mir_optimize.rs`: `:87` retain, `:96-170` DCE Phase 2 + shift map, `:177`
  `compute_cfg_liveness`, `:801` `loop_optimization`, `:868` remove, `:873-874`
  preheader id, `:908` insert, `:916` `is_loop_invariant`, `:1132`
  `simplification`, `:1383` `optimize_mir`, `:1416` `inline_small_functions`,
  `:1595` push.
- `optimizer_contract.rs`: `:31-41` `classify_rvalue_side_effect`
  (`Use`→Pure `:36`, `StructConstruct`→Pure `:39`, `Borrow`→non-pure `:41`).
- `ownership_gate.rs`: `:769` `effective_record_location` (`:773` index), `:785`
  `effective_drop_location` (`:789` index), `:797` `collect_emitted_moves` (`:804`
  enumerate, `:806` `block: bidx`), `:1925` `evaluate_move`, `:2165-2192` step 1c,
  `:2318` `evaluate_borrow`, `:2509-2552` step 1b (`:2522-2524` id lookup, `:2528`
  statement index), `:204/:2775` `OGA-DROP-RETIRED`.
- `ast_to_mir.rs`: `:2051` `lower_consuming_expression`, `:2070`
  `move_fact_for_span`, `:2083` `add_move_record`, `:2086` `Location`, `:4299`
  terminal Return host, `:6844` `SHAHIN_NO_MIR_OPT`, `:6848` `optimize_mir(&mut
  func.blocks)`, `:6857-6863` drop identity retirement.
- `semantic_arena.rs`: `:3524` `record_move_fact`, `:3952`
  `materialize_move_facts_ast`, `:3999` `materialize_borrow_facts_ast`, `:4037`
  `move_fact_for_span`, `:4044` `walk_ast_statement`, `:4097-4107` Return host,
  `:4146-4171` Assign host, `:4177-4187` StructField host, `:4230-4261`
  `maybe_record_move_fact_ast`.
- `main.rs`: `:785` `use_arena`, `:1305` `if use_arena`, `:1495` arena binding,
  `:2116` shipping binding, `:2135/:2140` carriers, `:2142`
  `generate_mir_from_program`, `:2654` `inject_drop_loss_for_test`, `:2709` block
  removal (debug only).

---

**STOP.** This document is the sole deliverable of the order. No implementation, no
source/test/MIR/gate change, and no Git mutation was performed.
