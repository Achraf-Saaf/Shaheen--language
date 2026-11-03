# AO-MIR-RECORD-LOCATION-SYNC-1B — C2 Read-Only Review (01)

- **Type:** Read-only review. **No** source edits, **no** test edits, **no** Git operations were performed.
- **Scope:** C2 — move-record location synchronisation and the necessity of a move-record retirement mechanism.
- **Tree:** branch `milestone/i9.3`, base `df1efa2` (+ 31 modified `src`, uncommitted).
- **Companion docs:** `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-02.md`, `...-C1-1-REVIEW-RESPONSE-01.md`, `...-C1-4-PREMEASUREMENT-01.md`.

---

## 0. Verdict

> # **RETIREMENT REQUIRED**
>
> A record-maintenance mechanism for `move_records` **is** necessary.
> Owner condition **(a)** — *"all instruction delete/replace paths are shown record-consistent"* —
> is **REFUTED by direct code evidence and by a live, minimal, deterministic witness that
> produces a FALSE REJECT of a valid program.**

**Scope of the verdict (important, so the verdict is not over-read):**

- The **necessary and sufficient minimal form** is the *coordinate re-anchor + fail-closed orphan*
  discipline already used for `drop_records` — and **already implemented for `move_records` in the
  pipeline DCE** (`apply_dce_index_shifts`, `mir.rs:430`). It is **missing in the lowering
  `optimize_mir`** (`ast_to_mir.rs:6858`).
- The additional **identity form** (`MoveId` + `retired`, mirroring `DropId` + `retired`) is **not
  required by any path analysed here**: whole-block removal is already handled (`renumber_blocks`
  orphans the record, `mir_canonicalize.rs:537-555`), and intra-block relocation/removal is already
  handled by the index-shift map. Identity becomes necessary only if a future pass removes a carrier
  **without** removing its block **and without** reporting a shift.

So: **a retirement mechanism is required; the minimal required form is re-anchoring, and it already
exists in-tree — it is simply not wired into the lowering optimiser.**

---

## 1. Method and scope

Read-only verification, two independent legs:

1. **Static:** direct inspection of every mutation site and every record-consuming site
   (byte-verified via `Get-Content` after one `read` tool result was observed to be garbled —
   see §8 *Provenance*).
2. **Empirical:** the shipping binary
   (`A:\opencode_tmp\shahin_t2\debug\shahin.exe`) with
   `--dump-after mir-validate --dump-gate-records --dump-gate-report`, plus the
   `SHAHIN_NO_MIR_OPT=1` A/B lever, plus an in-range checker for `[GATE-REC-MOVE]`
   (`A:\opencode_tmp\c2_move_inrange.ps1`, methodology cloned from the C1-4 drop checker).

No repository file was modified by this review. All artefacts are under `A:\opencode_tmp\`.

---

## 2. Record model and the coordinate contract

### 2.1 The two record kinds are asymmetric

```
MirMoveRecord { place, ty, location, terminal, fact }            // mir.rs:325-342
                                                               //  -> NO id, NO retired
MirDropRecord { place, ty, location, terminal, fact, id, retired } // mir.rs:370-397
```

`MirMoveRecord` has **neither** an identity (`id`) **nor** a `retired` flag.

### 2.2 How the gate binds a record to an instruction

- `collect_emitted_moves` (`ownership_gate.rs:797-840`) walks the shipping MIR and computes the
  **true** position of every executed move from the **array index**:
  `Location { block: bidx, statement: sidx }` (instructions) and
  `Location { block: bidx, statement: instructions.len() }` (terminator moves).
- `evaluate_move` (`ownership_gate.rs:1925-2130`) binds by **exact coordinate equality**:
  `effective_record_location(func, rec) == loc && rec.place == place`.
- `effective_record_location` (`ownership_gate.rs:769-778`) **re-anchors only `terminal` records**
  to `blocks[block].instructions.len()`; for a **non-terminal** record it returns `rec.location`
  **verbatim**.
- A move with **no** matching record ⇒ `false_move` ⇒ `OGA-UAM-FALSE-MOVE` + `OGA-MOVE-FALSE-MOVE`
  ⇒ **Reject**.

### 2.3 Coordinate system

Emitted positions use the **array index**; record positions use `location.block` (a `BlockId`).
These agree only under the Design-C invariant `blocks[i].id == i`, maintained by
`renumber_blocks` (`mir_canonicalize.rs:511`). This is the C1-5 condition and holds in the current
tree.

---

## 3. Commit-point ordering — the structural asymmetry

`generate_mir` (`ast_to_mir.rs:388-673`) lower all bodies first, then, **in the same function**:

| Order | Site | Operation | Affects instruction indices? |
|---|---|---|---|
| 1 | `ast_to_mir.rs:2089-2100` | **move records committed** (`statement = blocks[next].instructions.len()`) | — anchor point |
| 2 | `ast_to_mir.rs:592` → `nll.rs:1411-1453` | `insert_automatic_drops`: `instructions.insert(last_use+1, Drop)` | **YES (insert)** |
| 3 | `ast_to_mir.rs:595` → `drop_elaboration.rs:728` | `elaborate_drops`: rebuilds `new_instructions` (Drop 1→3, or `Dead` ⇒ remove) | **YES (expand/remove)** |
| 4 | `ast_to_mir.rs:624` → `borrow_check.rs:906` | `borrow_check` → `elaborate_drops` **again** | **YES** |
| 5 | `ast_to_mir.rs:636` | `commit_drop_schedule` = **S\*** — commit **drop** records | (drop anchor) |

Then, in `generate_mir_from_program`:

| Order | Site | Operation |
|---|---|---|
| 6 | `ast_to_mir.rs:6858` | `mir_optimize::optimize_mir(&mut func.blocks)` — DCE / const-fold / const-prop / copy-prop / simplification / CSE / `loop_optimization` |
| 7 | `ast_to_mir.rs:6873` | `retire_drops(&removed, Unreachable)` — **drops only** |
| 8 | `ast_to_mir.rs:6880` | `renumber_blocks(func)` |

> **`drop_records` are anchored at S\* (step 5), *after* NLL and elaboration.**
> **`move_records` are anchored at step 1, *before* steps 2-4 *and* step 6.**
> Nothing between step 1 and step 8 re-anchors a `move_record`.

This is the whole defect surface: moves are exposed to every index-mutating pass that drops never
see.

`mir_optimize.rs` header comment at `ast_to_mir.rs:6862-6866` confirms the lowering `optimize_mir`
is a *block-removing* transform, and that only **drops** are retired for it (`emitted_drop_ids` /
`retire_drops`).

---

## 4. §A Inventory — every path that deletes / replaces / rewrites a `Move` or its carrier

| # | Pass / site | Operation on instructions | Rewrites/erases a `Move`? | `move_records` handled? |
|---|---|---|---|---|
| P1 | lowering `optimize_mir` → `dead_code_elimination` (`mir_optimize.rs:18-36`) | **removes** dead instructions | removes carriers classified `Pure` | **NO** — `_index_shifts` discarded (`:32-34`) |
| P2 | lowering `optimize_mir` → `simplification` (`mir_optimize.rs:1209`) | **removes** self-assigns | no (removes whole instr) | **NO** |
| P3 | lowering `optimize_mir` → `loop_optimization` (`mir_optimize.rs:868-1012`) | **removes** invariant instrs (`:935`) + **relocates** to a new preheader (`:943-947`) | can relocate a carrier | **NO** (takes `blocks` only) |
| P4 | `nll::insert_automatic_drops` (`nll.rs:1411-1453`) | **inserts** `Drop` at `last_use+1` | no | **NO** |
| P5 | `drop_elaboration::elaborate_drops_in_mir` (`drop_elaboration.rs:728`) | **rebuilds** instruction list (expand / drop `Dead`) | no | **NO** |
| P6 | `drop_elaboration::insert_drop_flag_inits` (`drop_elaboration.rs:849-908`) | **prepends** flag inits to `blocks[0]` | no | **NO** |
| P7 | pipeline DCE (`pass_manager/mod.rs:98`) | removes dead instrs | yes | **YES** — `apply_dce_index_shifts` (`mir.rs:430`) + `renumber_blocks` (`mod.rs:116`) |
| P8 | `mir_canonicalize::remove_empty_blocks` / `merge_linear_blocks` (`:29`, `:99`, `:155`) | renumber / re-anchor | — | **YES** — re-anchor / orphan (`:537-555`) |
| P9 | `mir_canonicalize::renumber_blocks` (`:511-555`) | renumber ids | — | **YES** — migrate or **orphan** |
| P10 | pipeline `licm` (`mir_optimize.rs:1145`) | — | no | n/a — **NO-OP stub** (`let _=(func,cfg); 0`) |
| P11 | pipeline `gvn` | — | — | operates on `ctx.mir_functions.clone()` ⇒ discarded ⇒ **NO-OP** on shipping MIR |
| P12 | `copy_propagation` rewrites a `Move` place (`mir_optimize.rs:791`) | rewrites operand place | yes (in place, same index) | index-safe; **not reachable** for a fact-carrying carrier (keys are Copy-class locals) |
| P13 | `constant_folding` / `constant_propagation` | in place | no index change | n/a |

**Conclusion of §A:** there are **six live, index-mutating paths** (P1-P6) that run after
`move_records` are committed and that do **not** maintain them. Two of them (P7-P9) *do* maintain
them and prove the maintenance is implementable.

---

## 5. §B Path ↔ record mapping (direct code evidence)

- **P1/P2/P3** — `mir_optimize::optimize_mir` (`mir_optimize.rs:1470`) is called on
  `&mut func.blocks` only (`ast_to_mir.rs:6858`). It has **no access to** `func.move_records`, so it
  *cannot* re-anchor them even in principle. Its `dead_code_elimination` is the **plain** variant
  whose reporting sibling returns `_index_shifts` that are then **discarded**
  (`mir_optimize.rs:20-34`).
- **P4** — `nll.rs:1440-1441` performs `block.instructions.insert(insert_idx, drop_instr)`; the
  enclosing `insert_automatic_drops` (`:1411`) takes `&mut MirFunction` but never touches
  `move_records`.
- **P5/P6** — `drop_elaboration.rs` rebuilds / prepends instruction vectors; the file contains **no**
  reference to `move_records`.
- **Counter-evidence for P4-P6:** `grep` over `nll.rs`, `drop_elaboration.rs`, `borrow_check.rs`,
  `region_inference.rs`, `mir_type_check.rs` returns **no** `move_records` / `MirMoveRecord`
  references and **no** `location =` mutation. None of them re-anchors a move record.
- **P7 (the working exemplar)** — `pass_manager/mod.rs:98` calls `apply_dce_index_shifts(&mut func,
  ...)` and `:116` calls `renumber_blocks(func)` unconditionally. Behaviourally verified: in the
  `SHAHIN_NO_MIR_OPT` run of witness W1 the pipeline DCE removed the **same** instructions and the
  record correctly moved `6 → 4` (see §6).

---

## 6. §C Can stale records remain after modification, even with no Move→Copy downgrade? — **YES**

### 6.1 Witness W1 (minimal, deterministic, live)

File: `A:\opencode_tmp\c2probe_c.sha` (valid program; `ن` is dead, then `س` is moved to `د`):

```shahin
دالة foo(ب: عدد) -> نص {
    متغير ن = ب + 1      // dead: ن is never used  -> removed by the lowering DCE
    متغير س = "س"
    متغير د = س          // move carrier: Assign(4, use(move(3)))
    رجع "تم"
}
```

**Result A — default (lowering `optimize_mir` ON):**

```
[GATE-REPORT]           verdict=Reject
[GATE-STATS]            uam_checked=1 false_move=1 moves_classified=0
[GATE-OBL] OGA-UAM      status=Failed   (false-Move)
[GATE-OBL] OGA-MOVE     status=Failed
[GATE-DIAG] [OGA-UAM-FALSE-MOVE]  Operand::Move(Local{local:3}) at block 0 stmt 4 has NO matching carrier move record
[GATE-DIAG] [OGA-MOVE-FALSE-MOVE] move record (block 0 stmt 6 place Local{local:3}) has NO serving Operand::Move
                                  ... points at a stale/invalid position
[GATE-REC-MOVE]  place=Local{local:3} block=0 stmt=6 terminal=false     <-- STALE
```

**Result B — `SHAHIN_NO_MIR_OPT=1` (skips *only* the lowering `optimize_mir`, `ast_to_mir.rs:6854`):**

```
[GATE-REPORT]           verdict=Accept
[GATE-STATS]            false_move=0
[GATE-REC-MOVE]  place=Local{local:3} block=0 stmt=4 terminal=false     <-- CORRECT
```

**Block 0 (identical in A and B):**

```
["StorageLive(1)", "StorageLive(3)", "Assign(3, use(String("س")))",
 "StorageLive(4)", "Assign(4, use(move(3)))",  <-- carrier at index 4
 "Drop(4)", "StorageDead(4)", ...]
```

### 6.2 Mechanism

1. During lowering the carrier `Assign(4, use(move(3)))` sat at index **6**; the record was
   committed as `stmt=6`.
2. The lowering `optimize_mir` DCE removed the dead `ن = ب + 1` (and its scope ops) **before** the
   carrier, moving it to index **4**. The plain `dead_code_elimination` **discards `_index_shifts`**
   (`mir_optimize.rs:32-34`) and nothing re-anchors the record → record stays `6`.
3. The gate binds by exact coordinate; the emitted move is at `4`, the record is at `6`
   ⇒ `false_move` ⇒ **Reject of a valid program.**
4. With `SHAHIN_NO_MIR_OPT=1` the lowering optimiser is skipped; the **pipeline** DCE removes the
   same instructions **and shifts the record `6 → 4`** (`apply_dce_index_shifts`) ⇒ consistent ⇒
   **Accept**.

W1 therefore proves, in one shot:

- the stale-record class is **reachable** and produces a **false reject**;
- the responsible path is the **lowering `optimize_mir`**;
- the required mechanism **already exists and works** (pipeline DCE), i.e. the fix is bounded and
  does **not** require a new identity design.

`false_move=0` on the wider corpus is therefore uninformative, exactly as the owner cautioned: the
corpus's move coverage is thin (§6.4), and the defect needs a *dead instruction before a carrier*
which hand-written witnesses happen not to contain.

### 6.3 The other five live paths (structurally live, not yet triggered)

P2-P6 are the same class. They are **not** exercised by the current corpus (see §6.4), but each can
shift a non-terminal record without re-anchoring it:

- **P2** `simplification` removes a self-assign before a carrier.
- **P3** `loop_optimization` hoists a carrier out of a loop (record stays in the old block; the new
  preheader has no record) — a pure relocation.
- **P4** `insert_automatic_drops` inserts a `Drop` before a carrier whenever another drop-needing
  local's last use precedes the move in the same block.
- **P5** `elaborate_drops` expands a `Drop` (1→3) before a carrier.
- **P6** `insert_drop_flag_inits` prepends to `blocks[0]`, shifting any block-0 carrier.

### 6.4 Empirical measurements (in-range checker, `c2_move_inrange.ps1`)

| Population | files with move records | records | non-terminal | terminal | **stale** | OOR |
|---|---|---|---|---|---|---|
| Witness set (29) | 29 | 44 | 25 | 19 | 0 | 0 |
| Repo corpus (459 `*.sha`) | **1** | 1 | 0 | 1 | 0 | 0 |
| `A:\opencode_tmp` probes | 8 | 13 | 13 | 0 | 0 | 0 |

Reading: **terminal** records carry a *provisional* statement by design and are re-anchored by
`effective_record_location`, so they are always consistent. **Non-terminal** records are consistent
on all 38 sampled instances — but the corpus contains only **one** move record, so the corpus check
is near-vacuous. W1 is the first programme found that drives a **dead instruction before a carrier**
and thereby exhibits the stale class.

---

## 7. §D Reconciliation of the 28 failing lib tests against baseline

- **Current** (`cargo test --lib`, host `x86_64-pc-windows-gnu`, gcc from `C:\msys64\mingw64\bin`):
  **1713 passed / 28 failed / 7 ignored.**
- **Baseline** recorded in `AO-MIR-RECORD-LOCATION-SYNC-1B-C1-1-REVIEW-RESPONSE-01.md:287`:
  **29** failures = the same 28 **plus** `compiler_lexer::…::test_compiler_lexer_sha_mir`.
- The saved baseline log `A:\opencode_tmp\libtest_reprfix.log` (1699 / 29) contains a concrete
  29-name list whose **only** delta from the current 28 is `test_compiler_lexer_sha_mir`
  ⇒ exactly one Fail→Pass, **zero new failures**.

Current 28 families: 25 × `ownership_gate::tests::*`, 2 × `lexer_audit::*`,
1 × `arena_to_mir::tests::test_i8_3_trait_bound_accepts_valid_impl`.

No baseline test *binary* exists (`baseline_target` was built with `cargo build` only), so a
pristine re-run is impossible without the forbidden Git operations; the reconciliation therefore
rests on the recorded doc + the saved log.

---

## 8. §E Verdict, conditions, and the minimal necessary mechanism

**Verdict: RETIREMENT REQUIRED.**

**Refutation of condition (a):** §5 demonstrates six live paths (P1-P6) that mutate instruction
indices after `move_records` are committed without maintaining them; §6.1 gives a **live false
reject** caused by one of them. Therefore "all instruction delete/replace paths preserve
move-record consistency" is **false**.

**Necessary and sufficient minimal mechanism (bounded):**

1. Route the **lowering `optimize_mir`** removals/relocations through the *reporting* DCE and the
   **existing** `apply_dce_index_shifts` (or otherwise re-anchor `move_records` after it), so P1-P3
   behave like the pipeline DCE (P7).
2. Make P4-P6 report/adjust index shifts for `move_records` (insert/expand/prepend), or re-anchor
   immediately after each.
3. Ensure a record whose block **or** carrier disappears becomes a **fail-closed orphan** rather than
   a silent no-op, and that an orphan is **reported** (today `ownership_gate.rs` never references
   `ORPHAN_SENTINEL`, so an orphaned move record is silently ignored — an evidence gap).

**On identity (`MoveId` + `retired`):** **not required** by any path analysed here. Whole-block
removal is already orphaned by `renumber_blocks` (`mir_canonicalize.rs:537-555`); intra-block
removal/relocation is covered by an index-shift map. Identity should be reserved for a future pass
that removes a carrier **without** removing its block **and without** reporting a shift.

**Conditions to close C2:**

- (C1) A regression test reproducing W1 must exist and must be green after the fix.
- (C2) The A/B lever (`SHAHIN_NO_MIR_OPT`) must no longer change the verdict for W1.
- (C3) The in-range checker must be run over the full corpus + witness set with `stale = 0`,
  **and** the corpus must be extended so meaningful move coverage exists (currently 1 record).
- (C4) Orphaned move records must be reported (close the `ORPHAN_SENTINEL` evidence gap).

> This review issues **no** implementation. C2 remains open pending owner adjudication and an
> independent authorisation before any C1-4 / P1-P6 code change.
>
> **UPDATE (2026-10-17).** Several claims here are now superseded by later work: the gate
> **does** consume `ORPHAN_SENTINEL` (section 8 item 3 is stale - an orphaned move/borrow
> record is reported `OGA_MOVE_FALSE_MOVE`, fail-closed); P1-P6 are now maintained
> (`optimize_mir_maintaining_records`; `apply_statement_remap` in NLL / drop-elaboration);
> and W1 is fixed (`Accept` on both the default path and `SHAHIN_NO_MIR_OPT`). The
> remaining closure conditions (C1 regression test, C3 corpus sweep) are scoped in
> `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-SCOPE-01.md`.

---

## 9. Provenance

- Binary: `A:\opencode_tmp\shahin_t2\debug\shahin.exe` (`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`).
- A/B lever: `SHAHIN_NO_MIR_OPT=1` disables **only** the lowering `optimize_mir` loop
  (`ast_to_mir.rs:6854`).
- Gate flags: `--dump-gate-report`, `--dump-gate-records`; MIR via `--dump-after mir-validate`.
- Witness sources: `A:\opencode_tmp\c2probe_a.sha`, `c2probe_b.sha`, `c2probe_c.sha`,
  `c2probe_d.sha`. Evidence bundle: `A:\opencode_tmp\C2_STALE_MOVE_WITNESS.txt`.
- In-range checker: `A:\opencode_tmp\c2_move_inrange.ps1`.
- Note: one `read` tool result (`ast_to_mir.rs:588-677`) and some `Get-Content` spans were observed
  to be **garbled** during this review; every load-bearing line quoted above was re-verified via a
  second, independent extraction.
