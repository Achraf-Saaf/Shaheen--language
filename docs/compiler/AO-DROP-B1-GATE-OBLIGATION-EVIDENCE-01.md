# AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01

**Audit ID:** AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01
**Subject:** Determine, per witness (W1–W5 + control `t2_str_decl`), **which
ownership-gate obligation produces `Unavailable`** and **why** — with the gate's
objective behaviour held fixed — and deliver the evidence report.
**Authority:** Architecture owner
**Status:** READ-ONLY EVIDENCE COLLECTION — implementation, builds, LLVM runs,
gate/spec/test edits, and temporary instrumentation are **NOT** authorized.
**Reviewer:** Big Pickle (AI Auditor, READ-ONLY)
**Date:** Tue Oct 13 2026
**Repo toplevel:** `A:/wtd` • **CWD:** `A:/wtd/wtd` • **Branch:** `milestone/i9.3`
**HEAD measured this review:** `df1efa21163294ed85ada81906b8ae34d5020691`
**Upstream:** `AO-DROP-B1-PRODUCER-WITNESS-02.md` (W1–W5; U2 = "Unavailable, not
Reject" unresolved); `AO-DROP-B1-REMEDIATION-CONTRACT-01.md` (Options A/B/C; P0);
`AO-DROP-B1-CARRIER-REACHABILITY-01.md`.

> **Revision 2 (scope superseded by owner authorization).** After Revision 1, the
> architecture owner authorized exactly the follow-up this report proposed: the
> **read-only** report exposure (P0/P1) plus a **local rebuild**. Revision 2
> records that authorization, the exact **additive, verdict-neutral** code change,
> and the **now CLI-observed** per-obligation results. It **closes U-a…U-d2** and
> **corrects §4.4 and §4.6**. Sections §0–§7 remain the Revision-1 record
> (read-only, prebuilt exe); **§9 is the Revision-2 addendum and supersedes the
> per-witness/open-item determinations of §4.4, §4.6, §4.7 (W4/t2 rows), §5.2
> (D2), §5.4, and §8's STOP.** No gate rule, verdict, precedence, spec, or test was
> changed; no `Failed` was promoted from an inference.

---

## 0) Scope, authorization, and evidence discipline

### 0.0 What was done

Read-only evidence collection only. Performed this review (all non-mutating
w.r.t. the repository): file reads and `grep` of `src/main.rs`,
`src/ast_to_mir.rs`, `src/borrow_check.rs`, `src/mir_canonicalize.rs`,
`src/mir_optimize.rs`, `src/drop_elaboration.rs`, `src/ownership_gate.rs`,
`src/type_properties.rs`, `src/semantic_arena.rs`, `src/mir.rs`; read-only
`git rev-parse/status`. Execution of the **pre-existing prebuilt**
`target/debug/shahin.exe` on the upstream probes, using only the existing
`--dump-before canonicalize` / `--dump-after <stage>` facilities, with **all
outputs written under the external temp probe dir**
`C:\Users\user\AppData\Local\Temp\opencode\b1w02\` (never the repo). No source,
test, spec, or gate edit; no new flag; no temporary instrumentation; no build;
no LLVM; no staging/commit/reset/stash/cleanup.

**Not authorized / not done:** implementing a diagnostic flag; editing the
gate, spec, or acceptance tests; rebuilding the executable; running LLVM.

### 0.1 Evidence tags

| Tag | Meaning |
|---|---|
| `[SRC]` | **Source-observed** — an exact, quoted source location read this review. |
| `[EXE]` | **Measured on the prebuilt executable** (`target/debug/shahin.exe`, SHA-256 `A2FFC0ECBFC9067CA6DCE925B1DCCED239487D061E329E87EC2FFFB15798A2DD`), using only existing `--dump` flags; outputs under `%TEMP%\opencode\b1w02\`. |
| `[REC]` | **Reconstructed** — the record-time MIR/paths are replayed/inferred because no CLI exposes `drop_records`/`point_states`. |
| `[DED]` | **Deduction** — a conclusion from `[SRC]`+`[EXE]` (stated as such; not an observation). |
| `[HYP]` | **Hypothesis** — source-derived, explicitly not proven. |
| `[OPEN]` | **Unresolved** — requires an observation the CLI does not provide. |
| `[PROPOSED]` | A change this report asks the owner to review (never applied here). |

### 0.1b Explicit non-claims (per the order)

- **No obligation status is inferred from the overall `Unavailable` verdict
  alone.** Where this report states an obligation's fate, it is grounded in an
  exact source rule (`[SRC]`) plus measured MIR (`[EXE]`), and is labelled.
- **`need_drop` is not assumed to be the cause.** §4 shows the class *resolves*
  to `Drop` for both `Str` and the inspectable struct.
- **`Failed` (concrete counter-evidence) and `Unavailable` (missing evidence)
  are kept distinct.** Nothing here claims a runtime invalid free occurred.
- Gate behavior was **not** modified, weakened, or bypassed; no verdict
  precedence, R1/R2/R3 rule, or `Unavailable` definition was changed.

### 0.2 Provenance / staleness (carried, disclosed)

`git status --porcelain` this review: ` M wtd/src/drop_elaboration.rs`,
` M wtd/src/ownership_gate.rs`, plus untracked AO-DROP docs and this file.
`shahin.exe` was built `2026-10-13 04:36:16`; `drop_elaboration.rs` mtime is
`04:37:25` (~1 min newer), so the exe **may predate the final S2/S3 text** of
`drop_elaboration.rs`. `ownership_gate.rs` diff is **test-only** (verified in the
prior review; carried here), so the exe's *gate* logic equals the working tree.
`ast_to_mir.rs`, `borrow_check.rs`, `mir_canonicalize.rs`, `mir_optimize.rs`,
`type_properties.rs`, `semantic_arena.rs` are unmodified (committed) → the exe's
producer/pass/gate-*input* behavior equals the working tree. **No build is
possible or authorized.**

---

## 1) The gate's `Unavailable` machinery — exact producers `[SRC]`

`overall_verdict` (`ownership_gate.rs:996-1010`): any `Failed` → `Reject`; else any
`Unavailable` → `Unavailable`; else `Accept`. The CLI maps this at
`main.rs:2402-2406` (`Accept => {}`, `Reject => exit(1)`, `Unavailable => exit(2)`);
`--force` does **not** bypass this block.

The only obligation-level `Unavailable` producers are:

| Obligation | Site | `Unavailable` trigger |
|---|---|---|
| `OGA-UAM` | `:1834` | `unresolved_count > 0` |
| `OGA-MOVE` | `:2173` | `unresolved_count > 0` |
| `OGA-BORROW` | `:2467` | `unresolved_count > 0` |
| `OGA-NLL` | `:2553` | `emit_gap \|\| uncovered > 0` |
| `OGA-DROP` | `:2796` | `gap_count > 0` |
| `OGA-DBLFREE` | `:2894` | `gap_count > 0` |
| (no-verdict) | `:574`/`:2928` | a mandatory authority input is absent entirely |

`OGA-PROV` cannot be `Unavailable` (only `Satisfied`/`Failed`). For W1–W5 and
`t2`, the mandatory inputs are present: `main.rs:2389-2399` passes
`type_props = sema_arena.type_prop_map.clone()`, `canonical = Some(...)`, and
`canonical_move = Some(...)`. **Therefore none of the witnesses hits `no_verdict`;
the `Unavailable` must come from one of the six obligations above.**

---

## 2) Two structural facts that make the drop evidence ill-posed `[SRC]`

### 2.1 The records describe the *pre-pass* MIR; the gate reads the *post-pass* MIR

- The drop *record snapshot* is taken inside `generate_mir_from_program`
  (`ast_to_mir.rs:584-616`): `insert_automatic_drops` (`:584`) →
  `elaborate_drops` (`:587`) → **snapshot** (`:595-616`). Each record is
  `MirDropRecord { place, ty, location { block: block.id, statement: stmt_idx },
  terminal: false, fact: None }` — i.e. keyed by the **block id at snapshot time**.
- The **PassManager then mutates the same `mir_functions`** (`main.rs:2213-2291`:
  `canonicalize`, `constant-fold`, `dce`, `copy-propagation`, `gvn`, `licm`), and
  the gate consumes that *same, mutated* vector (`main.rs:2400-2401`,
  `gate.evaluate(&mir_functions)`).
- `grep drop_records` across `src/`: the **only** producer-path mutation is
  `func.drop_records.clear()` at `ast_to_mir.rs:595` (the Arena carrier at
  `arena_to_mir.rs:982` is not the default path; `mir_canonicalize.rs:591` is a
  test fixture). **Nothing re-anchors, renumbers, or refreshes the records after
  the snapshot.**
- Additionally, a **second** `elaborate_drops` runs *after* the snapshot, inside
  `borrow_check` (`ast_to_mir.rs:638` → `borrow_check.rs:1672` `check` →
  `:1683` `run_drop_elaboration` → `:889-890` `elaborate_drops`). So between the
  record snapshot and even the pre-pass dump, the MIR can already have moved.

Consequence: the records are a *stale* description of the drop schedule. The
`ast_to_mir.rs:589-594` comment ("the drop schedule is now final … taken AFTER
elaboration precisely so the records describe what the shipping MIR actually
executes") is **inaccurate**: a third drop-rewriting pass and the whole
PassManager run after it.

### 2.2 `OGA-DROP` compares two different coordinate systems; `OGA-DBLFREE` uses block ids

- `collect_emitted_drops` (`ownership_gate.rs:872-882`) enumerates
  `func.blocks.iter().enumerate()` and emits
  `Location { block: bidx, statement: sidx }` — **enumerate index**.
- `evaluate_drop`'s `emitted_map` uses those `(bidx, sidx)` keys, while its
  `record_map` (`:2624-2631`) keys by `effective_drop_location(...) =
  rec.location` = the **snapshot block id** (`:767-776`). The two 1:1 audits
  (`:2632-2665`) compare them directly. **When `block.id != enumerate index`, the
  comparison is invalid.** (Measured: §3.)
- The double-drop rule (`:2716-2746`) filters records by
  `effective_drop_location(...).block == bidx` — again mixing record block id
  against enumeration index.
- `OGA-DBLFREE`'s `drops_at` is keyed by the **snapshot block id**
  (`:1416-1420`), and its walk indexes `func.blocks[bidx]` but looks up
  `drops_at.get(&(b, idx))` where `b` is the **block id** (`:1494-1504`). So on
  the DBLFREE side both ends use block ids: a mismatch happens only if the
  record's block id no longer exists / the drop physically relocated. A miss
  yields `class = None` → `gap_count++` (`:1539-1552`) → `Unavailable`, and
  `judge_drop` (hence R1/R2/R3) is **never reached**.

### 2.3 The pipelined passes that change block ids / indices `[SRC]`

- `canonicalize` (`mir_canonicalize.rs:6`) loops `remove_empty_blocks` +
  `merge_linear_blocks` + …; both call `renumber_blocks` (`:89`, `:145`), which
  sets `block.id = enumerate index` (`:438-464`).
- `dce` (`mir_optimize.rs:46`) removes unreachable blocks via
  `blocks.retain(|b| reachable.contains(&b.id))` **without renumbering**, and its
  Phase 2 removes dead instructions (`:49-74+`), which **shifts statement
  indices**.
- `constant-fold` turns a constant `SwitchInt` (e.g. `1 == 1`) into an
  unconditional `Goto`, making the other arm unreachable; the following `dce`
  then deletes it — leaving **non-contiguous** block ids (measured: `{0,1,3}`).

So both the **block id** and the **enumerate index** of a drop can change after
the record snapshot, by independent mechanisms (renumber, unreachable removal,
instruction removal).

---

## 3) Measured MIR: record-time (pre-pass) vs gate-visible (post-pass) `[EXE]`

Method (read-only, existing flags only): for each witness, `shahin.exe
--dump-before canonicalize <case>` (pre-pass MIR = after `borrow_check`, but
*before* the PassManager) and `shahin.exe --dump-after licm <case>` (post-pass
MIR = what the gate sees). Outputs:
`%TEMP%\opencode\b1w02\gate_oblig\<case>.{before_canonicalize,after_licm}.out.txt`.

Drops are shown as `Place @ (block id, stmt)` for the pre-pass dump (the record's
coordinate is the snapshot block id; `[REC]`, see caveat) and
`(enumerate index | block id, stmt)` for the gate-visible MIR.

| W | program | record-time drop(s) `[REC]` (block.id, stmt) | gate-visible drop(s) `[EXE]` (idx; id, stmt) | block ids pre → post |
|---|---|---|---|---|
| W1 | `a2_decl_branch_unused_extra` | `Drop(1)` (3, 1) | `Drop(1)` (2; id2, 1) | `{0,1,2,3,4}` → `{0,1,2}` |
| W2 | `b4_move_then_early_return2` | `Drop(2)` (3, 1) | `Drop(2)` (2; id2, 1) | `{0,1,2,3,4}` → `{0,1,2}` |
| W3 | `g1_if_move_else_reinit` | `Drop(2)` (1, 2); `Drop(0)` (3, 3) | `Drop(2)` (1; id1, 2); `Drop(0)` (2; id3, 3) | `{0,1,2,3}` → `{0,1,**3**}` (non-contiguous) |
| W4 | `p3_struct_if_move` | `Drop(2)` (1, 2); `Drop(4)` (3, 0); `Drop(0)` (3, 5) | `Drop(2)` (1; id1, 2); `Drop(4)` (2; id3, 0); `Drop(0)` (2; id3, 5) | `{0,1,2,3}` → `{0,1,**3**}` (non-contiguous) |
| W5 | `p5_struct_branch_move` | `Drop(2)` (3, 1) | `Drop(2)` (2; id2, 1) | `{0,1,2,3,4}` → `{0,1,2}` |
| t2 | `t2_str_decl` (control) | `Drop(0)` (0, 2) | `Drop(0)` (0; id0, 2) | `{0}` → `{0}` (unchanged) |

Raw measured MIR (excerpts, gate-visible post-`licm`):

- W1 `a2`: blocks `[id0: Goto 1] [id1: …Call…target=2] [id2: "StorageDead(2)","Drop(1)",… Return]`.
- W3 `g1`: blocks `[id0: …] [id1: "StorageLive(2)","Assign(2, move(0))","Drop(2)","StorageDead(2)" → Goto 3]` `[id3: "…","Drop(0)","…" → Return]` — **id 2 is absent; the array index of the id-3 block is 2**.
- W4 `p3`: same shape — id 3 at array index 2, carrying `Drop(4)` (stmt 0) and `Drop(0)` (stmt 5).
- t2: single block id 0 at index 0, `"StorageLive(0)","Assign(0, use(String))","Drop(0)","StorageDead(0)","StorageDead(0)"` → `Return`. **Identical before and after** the pipeline.

---

### 3.1 What the records *would* have to contain for the audits to pass

`OGA-DROP` needs `record_map` key `==` `emitted_map` key (and same place).
`OGA-DBLFREE` needs `drops_at` key `==` `(post-pass block id, stmt)`.

| W | `OGA-DROP` record key vs emission key | `OGA-DBLFREE` record key vs post-pass `(id, idx)` |
|---|---|---|
| W1 | (3,1) vs (2,1) → **mismatch** | (3,1); drop now in id **2** → **miss** |
| W2 | (3,1) vs (2,1) → **mismatch** | (3,1); drop now in id **2** → **miss** |
| W3 | (3,3) vs (2,3) → **mismatch** (id 3 ≠ index 2) | (3,3); drop still in id **3** → **hit** |
| W4 | (3,0)/(3,5) vs (2,0)/(2,5) → **mismatch** | (3,0)/(3,5); drop still in id **3** → **hit** |
| W5 | (3,1) vs (2,1) → **mismatch** | (3,1); drop now in id **2** → **miss** |
| t2 | (0,2) vs (0,2) → **match** | (0,2); drop still in id/idx **0** → **hit** |

> Caveat (`[REC]`/`[OPEN]`): the "record-time" column is reconstructed from the
> pre-pass MIR. The *actual* `drop_records` were snapshotted **before** the second
> `elaborate_drops` (`borrow_check`) and are not CLI-observable; the snapshot
> *could* differ from the pre-pass dump. This does **not** weaken the W1–W5
> conclusion (their emissions demonstrably use a different coordinate system
> and/or a relocated block), but it is exactly why `t2` cannot be closed (see §4.6).

---

## 4) Per-witness verdict analysis

Class authority (`[SRC]` + `[EXE]`): type ids measured in the dumps are
`Number=0 … Boolean=6, Str=7, struct=17`, matching
`semantic_arena.rs:693-709` (`register_primitive_types`) and `intern_type`
(`:713-732`, which stores `type_properties_for_kind`) . `type_properties_for_kind`
registers `Str` with `is_drop: true` (`:1211-1217`) and a `Struct` as
`copy_type()`/`move_type()` (`:1244-1250`); `move_type()` is `is_drop: true`
(`type_properties.rs:36-44`). Hence `need_drop(7) = Drop` and
`need_drop(17) = Drop` (the struct has a `Str` field → not all-Copy →
`move_type`). `need_drop` is presence-aware (`type_properties.rs:159-171`), so
these are **resolved, not gaps**.

**This refutes the prior `[HYP]`** ("the `Unavailable` is a `need_drop` class
gap"). For **every** witness the dropped type is a registered `is_drop` type, so
the class cannot be the cause. The remaining cause must be a *record↔emission*
gap inside `OGA-DROP` and/or `OGA-DBLFREE`.

### 4.1 W1 `a2_decl_branch_unused_extra` — `Unavailable` (exit 2) `[EXE]`

- Dropped type `Str` (id 7) → `OGA-DROP`/`OGA-DBLFREE` class = `Drop`.
- `OGA-DROP`: emission `(2,1)` vs record `(3,1)` → **no matching record**
  (`OGA-DROP-RECORD-GAP` on both sides) → `gap_count>0` → **`Unavailable`**.
- `OGA-DBLFREE`: record `(3,1)`, but the drop now sits in block id **2** →
  `drops_at.get((2,1)) = None` → `class=None` → gap → **`Unavailable`**;
  `judge_drop` **not reached**.
- `judge_drop`/R3: **not reached** (gap halts before judging). Had the record
  matched, the join at the old block 3 is `{Init (then-path), Uninit
  (fall-through)}` (`[REC]`, V6 of the witness report) → R3 → `Failed` → Reject;
  the observed `Unavailable` is therefore *itself* evidence that the record does
  not match the emission `[DED]`.
- Cause: **record↔emission coordinate mismatch + post-pass relocation** (measured
  emission relocation; source coordinate rule). Confidence: **high** at mechanism
  level; **not obligation-level-observed** (P0).

### 4.2 W2 `b4_move_then_early_return2` — `Unavailable` (exit 2) `[EXE]`

- Same shape as W1 (`Str`, id 7), plus a whole-local move (`Assign(2, move(0))`).
- `OGA-DROP`: `(2,1)` vs `(3,1)` → gap. `OGA-DBLFREE`: drop relocated to id 2,
  record id 3 → miss → gap; `judge_drop` not reached.
- Cause/confidence: same as W1 (**high**, mechanism level).

### 4.3 W3 `g1_if_move_else_reinit` — `Unavailable` (exit 2) `[EXE]`

- `Str` (id 7) both drops.
- `OGA-DROP`: `Drop(2)` record `(1,2)` matches emission `(1,2)`; but `Drop(0)`
  record `(3,3)` vs emission `(2,3)` → **mismatch** → gap → **`Unavailable`**.
- `OGA-DBLFREE`: both records key on block ids `(1,2)` and `(3,3)`; the post-pass
  drop blocks are ids **1** and **3** → both **hit**. `judge_drop(2)` at `(1,2)`
  sees a just-assigned `Init` → Ok. `judge_drop(0)` at `(3,3)` sees the
  whole-local-move path vs the reinit path; per the ratified doctrine a
  whole-local sweep drop is the **legal no-op** (`ownership_gate.rs:2848-2849`) →
  Ok. So `OGA-DBLFREE` is plausibly **`Satisfied`** (no R1/R2/R3).
- Net: the single `Unavailable` is `OGA-DROP`; R3 not reached (the DBLFREE side
  produces no counter-evidence). Cause: **pure id-vs-index coordinate confusion**
  in `OGA-DROP` (the drop's block id `3` never equals its array index `2`).
  Confidence: **high** (measured non-contiguous ids; source key rule).

### 4.4 W4 `p3_struct_if_move` — `Unavailable` (exit 2) `[EXE]`

- `Struct` (id 17, `{اسم: نص}`) → `need_drop(17) = Drop`.
- `OGA-DROP`: `Drop(2)` `(1,2)` matches; `Drop(4)`/`Drop(0)` records `(3,0)/(3,5)`
  vs emissions `(2,0)/(2,5)` → **mismatch** → gap → **`Unavailable`**.
- `OGA-DBLFREE`: records key on ids `(1,2)`,`(3,0)`,`(3,5)`; the had drop blocks
  are ids 1 and 3 → all **hit**; class = `Drop`. `judge_drop(4)` at `(3,0)`
  would see the compiler temp `local4` = `{Uninit (then), Init (else)}` → R3 →
  `Failed` if judged. **Observed `Unavailable`, not `Reject`.** Two readings:
  (i) the DBLFREE `drops_at` record was stale and missed (⇒ the snapshot's ids
  differed), or (ii) the joined state for `local4` is not `{UNINIT,…}` under the
  gate's `MirCfg`. Either way it did not produce `Failed`.
- Cause: **`OGA-DROP` coordinate mismatch** (measured) and, on the DBLFREE side,
  **unresolved at obligation level**. Confidence: `OGA-DROP` high; DBLFREE
  **unresolved** (P0/P1 needed to separate (i)/(ii)).

### 4.5 W5 `p5_struct_branch_move` — `Unavailable` (exit 2) `[EXE]`

- `Struct` (id 17) → `need_drop(17) = Drop`.
- `OGA-DROP`: `(2,1)` vs `(3,1)` → gap. `OGA-DBLFREE`: record `(3,1)`; drop now
  in block id **2** → miss → gap; `judge_drop` not reached.
- Cause: **record↔emission mismatch + relocation** (measured). Confidence:
  **high**, mechanism level.

### 4.6 Control `t2_str_decl` — `Unavailable` (exit 2) `[EXE]` — **UNRESOLVED**

- Single block, single drop; pre-pass MIR **==** post-pass MIR (`[EXE]`): block
  id 0 at index 0, `Drop(0)` at stmt 2, type `Str` (id 7).
- Source model predicts: `OGA-DROP` match `(0,2)==(0,2)`, no orphans, no double,
  classifier `Drop` → `Satisfied`; `OGA-DBLFREE` `drops_at(0,2)` hit, class
  `Drop`, `judge_drop` sees a single-path `Init` → Ok → `Satisfied`. ⇒ `Accept`.
- **Observed `Unavailable` (exit 2).** `t1_trivial` (no drops) is `Accept`, so the
  only difference is the presence of this one scheduled drop — the `Unavailable`
  *must* be `OGA-DROP` or `OGA-DBLFREE` `[DED]`, yet neither should gap under the
  source model.
- Candidate explanations (none provable without the report):
  1. **Stale record relative to the snapshot's own output.** The record is taken
     at `:595`, *before* the second `elaborate_drops` (`borrow_check.rs:1683/889`).
     If that second run alters `t2`'s instruction stream (e.g. shifts the drop's
     statement index or a `StorageDead`), the record no longer matches the
     gate-visible MIR → `OGA-DROP-RECORD-GAP` and/or a DBLFREE miss. This is the
     **only** source-observed mutation capable of affecting a single, non-relocated
     block, so it is the leading candidate.
  2. An obligation path not modeled here (e.g. an OGA-UAM/OGA-MOVE "silent record"
     quirk) — argued unlikely: `t2`'s `String` literal is not an `Operand::Move`
     and `materialize_move_facts_ast` records no fact for it, so
     `collect_emitted_moves`/`move_records` are empty (`[SRC]`), and there are no
     borrows for `OGA-BORROW`/`OGA-NLL`.
  3. **Stale exe**: the exe may not contain the final `drop_elaboration.rs` text
     (§0.2). If the final S2/S3 schedule differs for `t2`, the observed behavior
     could differ from the working-tree source.
- **Status: UNRESOLVED.** The precise missing observation is stated in §6.

### 4.7 Matrix summary

| W | program | verdict / exit | `OGA-DROP` | `OGA-DBLFREE` | `judge_drop` reached? | R3 reached? | cause | confidence |
|---|---|---|---|---|---|---|---|---|
| W1 | `a2` | `Unavailable` / 2 `[EXE]` | `Unavailable` (record gap, `[SRC]`+`[EXE]`) | `Unavailable` (drops_at miss) | **No** | **No** (gap halts) | record↔emission mismatch + relocation | high (mechanism) |
| W2 | `b4` | `Unavailable` / 2 `[EXE]` | `Unavailable` (record gap) | `Unavailable` (miss) | **No** | **No** | same as W1 | high (mechanism) |
| W3 | `g1` | `Unavailable` / 2 `[EXE]` | `Unavailable` (id≠index) | `Satisfied` (plausible) | (only if DBLFREE reached; no R3) | **No** | `OGA-DROP` coordinate confusion | high |
| W4 | `p3` | `Unavailable` / 2 `[EXE]` | `Unavailable` (id≠index) | `[OPEN]` (did not Reject) | **No** | **No** | `OGA-DROP` miscoord; DBLFREE unresolved | DROP high / DBLFREE unresolved |
| W5 | `p5` | `Unavailable` / 2 `[EXE]` | `Unavailable` (record gap) | `Unavailable` (miss) | **No** | **No** | record↔emission mismatch + relocation | high (mechanism) |
| t2 | `t2_str_decl` | `Unavailable` / 2 `[EXE]` | predicted `Satisfied`, unobservable | predicted `Satisfied`, unobservable | **UNRESOLVED** | **UNRESOLVED** | **UNRESOLVED** (§4.6) | — |

Important honesty note: the per-obligation cells marked with a rule/measure are
**mechanism-level determinations** (`[SRC]`+`[EXE]`+`[DED]`), **not** CLI-observed
`report.obligations`. The order's rule — do not promote an inference to a verified
fact — is respected: every such cell is labelled.

---

## 5) Conclusions — Verified / Refuted / Unresolved

### 5.1 Verified `[SRC]`

| # | Claim |
|---|---|
| V1 | The gate reads the **post-PassManager** `mir_functions` (`main.rs:2213-2291`, `:2400-2401`); the CLI discards `report.obligations`/`report.diagnostics` (`:2402-2406`). |
| V2 | `drop_records` are snapshotted pre-pass with `location.block = block.id` (`ast_to_mir.rs:595-616`) and are never refreshed (`grep`; only `clear` at `:595`). |
| V3 | A **second** `elaborate_drops` runs after the snapshot (`ast_to_mir.rs:638` → `borrow_check.rs:1672/1683/889`). |
| V4 | `OGA-DROP` keys emissions by **enumerate index** (`:872-882`) but records by **snapshot block id** (`:2624-2631`); `OGA-DBLFREE` keys both by **block id** (`:1416-1420`, `:1504`). |
| V5 | `canonicalize` renumbers blocks (`mir_canonicalize.rs:89,145,438`); `dce` removes unreachable blocks **without** renumbering and deletes dead instructions (`mir_optimize.rs:46,49+`). |
| V6 | `need_drop(Str=7)=Drop` and `need_drop(struct=17)=Drop` (`semantic_arena.rs:1211-1250`, `type_properties.rs:36-44,159-171`; ids measured in the dumps). |

### 5.2 Verified `[EXE]` / `[DED]`

| # | Claim |
|---|---|
| E1 | For W1–W5 the gate-visible drop location differs from the record-time location (block ids/indices relocated; block sets shrink; `g1`/`p3` become non-contiguous `{0,1,3}`). |
| E2 | For `t2` the gate-visible MIR is **identical** to the pre-pass MIR (single block, `Drop` at `(0,2)`). |
| D1 | Since `need_drop` resolves to `Drop` for all witnesses, none of their `Unavailable`s is a class gap (`[HYP]` refuted). |
| D2 | Since a matching record would drive `OGA-DBLFREE` to `judge_drop`, and the W1/W2/W5 joins are `MaybeInit` (R3 → `Failed` → Reject), the *observed* `Unavailable` proves the records do **not** match the emissions for those witnesses. |

### 5.3 Refuted

| # | Claim | Why |
|---|---|---|
| R1 | The prior `[HYP]` — `Unavailable` is a `need_drop` class gap | `need_drop(7)=need_drop(17)=Drop` (V6/D1). |
| R2 | `OGA-DROP`'s schedule↔emission audit is well-posed | It compares snapshot block ids to post-pass array indices (V4/E1). |
| R3 | The records "describe what the shipping MIR actually executes" (`ast_to_mir.rs:589-594`) | The PassManager and a second `elaborate_drops` run after the snapshot (V2/V3). |

### 5.4 Unresolved `[OPEN]`

| # | Claim | Why |
|---|---|---|
| U-a | The **CLI-observed** per-obligation status/reason for W1–W5 and `t2` | `report.obligations`/`diagnostics` are discarded (`main.rs:2402-2406`); no flag exposes them. |
| U-b | The exact record-time `drop_records` (esp. whether `t2`'s record matches) | `MirFunction::to_json` does not serialize records; the snapshot precedes the second `elaborate_drops`. |
| U-c | W4's `OGA-DBLFREE` fate (stale-record miss vs a non-`{UNINIT}` join) | Requires U-a/U-b. |
| U-d | `t2`'s cause | §4.6; requires U-a/U-b. |
| U-d2 | Which of "stale record" vs "coordinate mismatch" dominates for each W | Both are live; separating them needs U-b. |

---

## 6) The missing observation point, and a minimal owner-reviewable proposal

### 6.1 The precise missing observation point

**`report.obligations` and `report.diagnostics` are computed and then thrown
away.** `ownership_gate.rs` builds a `GateReport` whose `obligations` is a
`Vec<ObligationVerdict { code, name, status, reason }>` and whose `diagnostics`
carry the exact `OGA-DROP-*` / `DBLFREE-*` codes; the CLI consumes only
`report.verdict` (`main.rs:2402-2406`) and exits. There is **no** CLI flag,
subcommand, or `--dump-*` target that prints the obligation list or the
diagnostics, and the `ownership-gate` pass (`ownership_gate.rs:3337-3352`, which
*does* store `ctx.ownership_gate_report`) is **not registered in the default
pipeline** (`pass_manager/manager.rs:223-234`) and is not run by `main.rs`. The
`--dump-before/after` facility prints only `name/entry/param_count/locals/blocks`
from `MirFunction::to_json` — it cannot show `drop_records`, `point_states`, or
`report.obligations`.

That single missing observation decides the last open question (whether `t2`'s
and W4's gaps are stale records or a still-unmodeled path).

### 6.2 (separate proposal) The smallest owner-reviewable change `[PROPOSED]`

> **This is a proposal only; it is NOT applied, and it does not change any
> verdict, rule, or precedence.** Owner approval is required before any edit.

**P0 — expose the report read-only (`main.rs`, ~2 lines + a flag).** Immediately
after `let report = gate.evaluate(&mir_functions);` (`main.rs:2401`), print the
already-computed report to `stderr` behind an existing debug/verbose switch or a
new `--dump-gate-report` flag:

```
for o in &report.obligations { eprintln!("[GATE] {} {} {} {}", o.code, o.name, o.status, o.reason); }
for d in &report.diagnostics { eprintln!("[GATE-DIAG] {} {}", d.code, d.message); }
```

This changes no verdict, precedence, or gate rule; it is a pure observation of a
value the gate already produces. It immediately answers "which obligation is
`Unavailable` and why" for W1–W5 **and** `t2`, closing U-a/U-c/U-d.

**P1 (optional, for root-causing):** a read-only `--dump-records` that prints
`func.drop_records` / `func.move_records` (place, ty, `location{block,statement}`,
`terminal`, `fact`) — and, if cheap, the elaborator's `point_states`/`state_at`.
This replaces the `[REC]` record column with observed data (U-b), discriminating
"stale snapshot" from "coordinate mismatch".

Both are **additive diagnostics**; neither is authorization to edit the gate
policy, the spec, or the tests, and neither is implemented here.

---

## 7) Recommendation (revised for Option A/B/C)

New facts change the sizing of the prior contract's recommendation, without
reopening B2/B3/B4.

1. **The `Unavailable` is an *evidence-plumbing* defect, not a producer/`need_drop`
   gap** (§4/§5). `OGA-DROP` compares a pre-pass scheduling record (block id)
   against a post-pass emission (array index), and the records are snapshotted
   before the PassManager and a second `elaborate_drops`. This breaks the drop
   obligations' evidence for **any** program whose blocks are renumbered/removed or
   whose drops relocate — including the benign `t2`.

2. **Therefore the recommended immediate posture remains Option C (fail closed /
   determinate `Reject` via the existing `R3` rule), but its first mandatory step
   is now an evidence *correctness* fix inside the gate, not a policy change:**
   make the record side and the emission side share one coordinate system and
   ensure the records describe the gate-visible MIR (e.g. key the 1:1 audit by
   ordinal/place, and re-anchor or refresh `drop_records` after the PassManager).
   Only after that can C's "determinate `Failed` vs `Unavailable`" be assessed.
   - Predicted (to be **verified** with P0, not presumed): after the fix, W1/W2/W5
     drop records match → `OGA-DBLFREE` reaches `judge_drop` → R3 → `Failed` →
     `Reject`; `t2` resolves to `OGA-DROP`/`OGA-DBLFREE` `Satisfied` → `Accept`;
     W3's `OGA-DROP` no longer mismatches → determinate.
   - **Soundness caution:** because `OGA-DBLFREE` takes the *class* from the
     record's type but judges the *emitted* place, a stale record that happens to
     key-match a different emission could mis-classify that site (a potential
     fail-open as well as false-halt). This is a reason to fix the evidence, not
     to relax the audit.

3. **Option A remains the durable producer-side fix** (guard the emitted
   `MaybeInit` `Drop` so `R3` need not fire) and becomes **required** if
   architecture decides the pipeline must *accept* conditional-drop programs
   rather than reject them. C can hold the line while A is developed.

4. **Option B remains not the remedy** (does not satisfy INV-P; unreachable under
   the hard-halting gate; would require the gate to consult the runtime lowering,
   which the DBLFREE contract forbids).

5. **Do not** make the hazard disappear by weakening `OGA-DROP`'s 1:1 audit,
   redefining `Unavailable`, or deregistering drop checks. The correct repair is
   to make the evidence *sound*, then let the already-existing rules decide.

6. **Gate the recommendation on P0.** Until the per-obligation report is
   observable, the exact C-vs-A boundary cannot be certified; the fix in (2) is
   the prerequisite for measuring any acceptance criterion.

---

## 8) Exclusions and remaining uncertainty

- No source/test/spec/gate edits; no instrumentation/tests added to the repo; no
  build; no LLVM run; no staging/commits. The only repository artifact is this
  file. Probe scripts/dumps live under `%TEMP%\opencode\b1w02\` (outside the repo).
- B2 (partial-move/`Open`), B3 (unwind/throw), B4 (terminator-operand moves) are
  untouched.
- The exe may predate the final `drop_elaboration.rs` (S2/S3); its gate behavior
  equals the working tree (test-only diff, carried). `[REC]`/inferred evidence is
  labelled; nothing inferred is promoted to verified fact.
- **Not claimed:** that a runtime invalid free occurred; that any option is sound
  because it removes a crash or makes the gate `Accept`; that the obligation-level
  status was observed (it was not — see §4/§5.4).
- ~~**STOP.** This report awaits the owner's review (P0) before any further action.~~
  **Superseded by §9:** the owner authorized P0/P1 and the rebuild; the observed
  results are in §9.

---

## 9) Revision 2 addendum — authorized P0/P1 exposure and observed results

### 9.0 Authorization and the exact change

The owner authorized (a) the **read-only** observation flag and (b) a **local
rebuild**. Both were performed. The change is purely additive and verdict-neutral.

- **File:** `wtd/src/main.rs` (+54 lines; no other file touched for this step).
  - two locals `dump_gate_report` / `dump_gate_records`;
  - parsing for two new flags `--dump-gate-report` / `--dump-gate-records`
    (added to the input-path exclusion filter so they are not read as a source
    file);
  - **after** `let report = gate.evaluate(&mir_functions);` a block that prints,
    to **stderr** only: `report.verdict`, every `report.obligations`
    (`code`, `name`, `status`, `reason`), every `report.diagnostics`
    (`render()`), the report counters; then (records flag) each function's
    `blocks` (`idx`/`id`/instruction count), `drop_records`, `move_records`.
- **Not changed:** the gate itself (`ownership_gate.rs` — its diff remains the
  pre-existing **test-only** change), the pass pipeline, the spec, or the tests.
  The `match report.verdict` block (`Accept`/`Reject`/`Unavailable` →
  `exit(0/1/2)`) is byte-for-byte the same. With neither flag passed, behaviour is
  identical to the prebuilt exe.
- **Build (authorized):** `SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm` +
  `C:\msys64\mingw64\bin` on `PATH` (host `x86_64-pc-windows-gnu`; build.rs needs
  `bin/lld-link.exe`; the MSVC-less link needs `gcc`). Resulting exe SHA-256
  **`CEE848763DD0B4E4480033ABC10F4DC8AC22BDB40A1ACE274DCB77E8AFE79BF2`**, built
  `2026-10-13 06:38:46`, HEAD unchanged `df1efa21163294ed85ada81906b8ae34d5020691`.
  This also removes the Revision-1 "stale exe" caveat (§0.2): the new exe contains
  the working-tree `drop_elaboration.rs`.

### 9.1 Measurement setup

`target/debug/shahin.exe --dump-gate-report --dump-gate-records <case>.sha`, run
from `%TEMP%\opencode\b1w02\cases\`, stderr captured to
`%TEMP%\opencode\b1w02\gate_oblig\<case>.g2.err`. The pre/post-pass block ids were
re-measured with `--dump-before canonicalize` / `--dump-after licm` on the **new**
exe (`<case>.duo.out`). No LLVM is needed: every non-accepting witness exits at
the gate.

### 9.1b `[EXE-2]` evidence tag

| Tag | Meaning |
|---|---|
| `[EXE-2]` | **Measured on the rebuilt executable** (SHA-256 `CEE848763DD0B4E4480033ABC10F4DC8AC22BDB40A1ACE274DCB77E8AFE79BF2`) with the authorized read-only `--dump-gate-report` / `--dump-gate-records`; outputs under `%TEMP%\opencode\b1w02\`. |

### 9.2 Observed per-witness obligation matrix `[EXE-2]`

This is the **CLI-observed** `report.obligations` + `report.diagnostics` — the data
Revision 1 could not obtain. It **supersedes §4.1–§4.6**.

| W | program | exit | overall | `OGA-DROP` | `OGA-DBLFREE` | `judge_drop` reached? | R1/R2/R3? |
|---|---|---|---|---|---|---|---|
| — | `t1_trivial` | 1 | **Accept** | Satisfied (0 sites) | Satisfied (0 sites) | n/a | no |
| control | `t2_str_decl` | 2 | **Unavailable** | **Unavailable (2 gaps)** | **Satisfied (1 site)** | yes (via DBLFREE) → Ok | no |
| W1 | `a2` | 2 | **Unavailable** | **Unavailable (4 gaps)** | **Unavailable (1 gap)** | **No** | **No** |
| W2 | `b4` | 2 | **Unavailable** | **Unavailable (4 gaps)** | **Unavailable (1 gap)** | **No** | **No** |
| W3 | `g1` | 2 | **Unavailable** | **Unavailable (6 gaps)** | **Satisfied (2 sites)** | yes (via DBLFREE) → Ok | no |
| W4 | `p3` | 2 | **Unavailable** | **Unavailable (10 gaps)** | **Satisfied (2 sites)** | yes (via DBLFREE) → Ok | no |
| W5 | `p5` | 2 | **Unavailable** | **Unavailable (4 gaps)** | **Unavailable (1 gap)** | **No** | **No** |

(`t1_trivial` exits `1` **after** the gate returns `Accept`.) `exit 1` here is the
post-gate LLVM codegen abort (no toolchain), not a gate `Reject`; the gate line is
`[GATE-REPORT] verdict=Accept`.

Exact observed reasons/diagnostics:

- **`t2_str_decl`** — `OGA-DROP`: "2 drop-scheduling evidence gap(s) … (3 drop
  site(s) checked)"; diagnostics: `[OGA-DROP-RECORD-GAP] MirDropRecord(Local 0) at
  block 2 stmt 1 has NO emitted Drop` and `… at block 2 stmt 0 …`. `OGA-DBLFREE`:
  "1 destruction site(s) verified".
- **`a2`** — `OGA-DROP`: 4 gaps; `[OGA-DROP-RECORD-GAP] Drop(Local 1) at block 2
  stmt 1 has NO matching MirDropRecord` + three orphan records at `(6,1)`, `(3,1)`,
  `(6,2)`. `OGA-DBLFREE`: 1 gap; `[DBLFREE-EVIDENCE] drop of place Local 1 on an
  unregistered dropped type` (**mislabel** — see §9.4 M-C).
- **`b4`** — identical shape with `Local 2`; plus `OGA-UAM`/`OGA-MOVE` **Satisfied**
  with `uam_checked=1`, `moves_classified=1` (move record `Local 0 @ block 1 stmt
  1, fact FactId(0)`).
- **`g1`** — `OGA-DROP`: 6 gaps; `Drop(Local 0) at block 2 stmt 3 has NO matching
  MirDropRecord` + orphan records at `(5,1)`, `(5,2)`, `(5,5)`, `(5,6)`, `(3,3)`.
  `OGA-DBLFREE`: **Satisfied**, 2 sites.
- **`p3`** — `OGA-DROP`: 10 gaps; `Drop(Local 4) at block 2 stmt 0 …` and
  `Drop(Local 0) at block 2 stmt 5 …` unserved + eight orphan records at
  blocks 3/5. `OGA-DBLFREE`: **Satisfied**, 2 sites.
- **`p5`** — `OGA-DROP`: 4 gaps (`Drop(Local 2) at block 2 stmt 1` unserved +
  orphans `(6,1)`,`(3,1)`,`(6,2)`); `OGA-DBLFREE`: 1 gap (same mislabel as `a2`).

### 9.3 Observed records vs the gate-visible MIR — the staleness proof `[EXE-2]`

`--dump-gate-records` printed the **actual** `drop_records` (Revision 1's `[REC]`
column is now directly observed), alongside each block's `idx` and `id`:

| W | gate-visible blocks (`idx`→`id`) | `drop_records` `(block.id, stmt)` | block ids before→after canonicalize | drops before→after |
|---|---|---|---|---|
| t2 | `0→0` | (0,2),(**2**,0),(**2**,1) | `[0]`→`[0]` | `[0]`→`[0]` |
| a2 | `0→0, 1→1, 2→2` | (**3**,1),(**6**,1),(**6**,2) | `[0,1,2,3,4]`→`[0,1,2]` | `[1]`→`[1]` |
| b4 | `0→0, 1→1, 2→2` | (**3**,1),(**6**,1),(**6**,2) | `[0,1,2,3,4]`→`[0,1,2]` | `[1]`→`[1]` |
| g1 | `0→0, 1→1, 2→**3**` | (1,2),(3,3),(**5**,1),(**5**,2),(**5**,5),(**5**,6) | `[0,1,2,3]`→`[0,1,**3**]` | `[2,0]`→`[2,0]` |
| p3 | `0→0, 1→1, 2→**3**` | (1,2),(3,0),(3,5),(**5**,0),(**5**,1),(**5**,4),(**5**,5),(**5**,8),(**5**,9) | `[0,1,2,3]`→`[0,1,**3**]` | `[2,4,0]`→`[2,4,0]` |
| p5 | `0→0, 1→1, 2→2` | (**3**,1),(**6**,1),(**6**,2) | `[0,1,2,3,4]`→`[0,1,2]` | `[1]`→`[1]` |

Two decisive observations:

1. **Ghost records.** Every witness's records reference **block ids that do not
   exist** in the gate-visible MIR (`t2`→block 2; `a2/b4/p5`→block 6; `g1/p3`→block
   5). They do not exist even in the *pre-canonicalize* dump — so they are stale
   from **before** the second `elaborate_drops` (`borrow_check`), i.e. the
   snapshot at `ast_to_mir.rs:595` predates the schedule-changing pass. `t2` is the
   cleanest case: the snapshot captured **3** `Drop`s (blocks 0,2,2) for a function
   that ultimately has **1** (`block 0 stmt 2`), yet block ids never changed
   (`[0]`→`[0]`). **The records are not "what the shipping MIR executes".**
2. **Index vs id.** For `g1`/`p3` the block list is non-dense (`idx2`→`id3`) and
   `collect_emitted_drops` keys the emission by **index** (reported "block 2"),
   while the record (and `OGA-DBLFREE`) key by **id** ("block 3"). The same
   physical `Drop` is thus *one unserved emission* **and** *one orphan record*.

`drop_sites_checked` in the reason text counts `func.drop_records` (the schedule
side; `ownership_gate.rs:2671-2673`), not emitted drops — e.g. `t2` reports "3
drop site(s)" for a single emitted `Drop`. This is a diagnostics-wording issue, not
a verdict issue, but it obscures the asymmetry.

A pre-gate validator warning was also observed on the two non-contiguous witnesses:
`shahin_main: Block 1 references non-existent block 3` (`g1`, `p3`, stderr before
the gate line). Recorded as an observation; its own coordinate basis is not
adjudicated here.

### 9.4 Root-cause taxonomy (measured)

| # | Mechanism | Evidence | Bites |
|---|---|---|---|
| **M-A** | **Stale schedule** — `drop_records` snapshotted at `ast_to_mir.rs:595`, before the 2nd `elaborate_drops` (`borrow_check.rs:1683/889`) and the PassManager; never refreshed. | Ghost records at non-existent blocks (§9.3); `t2` 3 records vs 1 emission with unchanged block ids. | **all** witnesses |
| **M-B** | **Coordinate mismatch** — `collect_emitted_drops` keys by array **index** (`ownership_gate.rs:877`); records and `OGA-DBLFREE` key by block **id** (`:1418`, `:1504`). | `g1`/`p3`: `idx2≠id3`; emission "block 2" vs record "block 3". | `g1`, `p3` (and latent for any non-dense CFG) |
| **M-C** | **Misleading gap label** — a missing record (`class==None`) is reported as "on an unregistered dropped type" (`:1539-1552`), which reads like a `need_drop`/class fault but is the same record miss. | `a2`/`b4`/`p5` `OGA-DBLFREE` gap despite `ty=7/17` both being `Drop`. | `a2`, `b4`, `p5` |

**The obligation that produces `Unavailable` is `OGA-DROP`** in every case
(M-A and/or M-B). **`OGA-DBLFREE` is a secondary, downstream victim** for
`a2`/`b4`/`p5` only, via M-A/M-B surfacing as M-C — **not** a genuine double-free
and **not** an R1/R2/R3 violation. The refuted `need_drop` hypothesis (§4/§5.3 R1)
stays refuted at obligation level: `need_drop(7)=need_drop(17)=Drop`, and the only
"unregistered type" message is M-C.

### 9.5 Closures and corrections

| Item | Revision-1 state | Revision-2 (observed) |
|---|---|---|
| **U-a** | per-obligation status unobservable | **CLOSED** — §9.2 (both P0/P1 landed). |
| **U-b** | exact `drop_records` unobservable | **CLOSED** — §9.3 (records observed; they are stale). |
| **U-c** | W4 `OGA-DBLFREE` fate open | **CLOSED** — `p3` `OGA-DBLFREE` = **Satisfied** (0 gaps). |
| **U-d** | `t2` cause UNRESOLVED | **CLOSED** — `t2` = `OGA-DROP` Unavailable (2 ghost records), `OGA-DBLFREE` Satisfied; **not** a `need_drop` gap. |
| **U-d2** | stale vs mismatch dominance unknown | **CLOSED** — both are real; per-witness split in §9.3/§9.4. |
| **§4.4 / §5.2 D2 prediction** | "a matching record would drive `OGA-DBLFREE` to R3 → `Failed` → `Reject`" | **CORRECTED.** Measured: where records match by id (`g1`,`p3`) `OGA-DBLFREE` is **Satisfied, no R3**; where they miss (`a2`,`b4`,`p5`) it is a gap (Unavailable), never Reject. |
| **§4.6 (t2)** | UNRESOLVED | **CORRECTED/RESOLVED** per §9.2–§9.3. |
| **§0.2 exe staleness** | exe may predate source | **RESOLVED** — rebuilt from the working tree (§9.0). |

`judge_drop`/R3 summary: reached and passing via `OGA-DBLFREE` for `t1`/`t2`/`g1`/
`p3`; **not reached** for `a2`/`b4`/`p5` (short-circuited by the missing record). R3
is never the cause on any witness.

### 9.6 Effect on the §7 recommendation

The recommendation's **shape is unchanged**, but its first step is now
**evidence-correctness**, and it is no longer blocked on P0:

1. The `Unavailable` is confirmed as an **evidence-plumbing defect** (M-A + M-B),
   not a producer/`need_drop` gap. `OGA-DROP` must compare **one** coordinate
   system and the records must describe the **gate-visible** MIR (e.g. re-anchor /
   refresh records after the PassManager, and key the 1:1 audit by block id + place
   on both sides — or by index on both sides).
2. `OGA-DBLFREE` must stop consuming the same stale map (and M-C's label must be
   corrected so a record miss never masquerades as a class fault).
3. Option A (producer-side `MaybeInit` guard) remains the durable fix **if** the
   architecture wants conditional-drop programs to `Accept`; C's "determinate
   `Failed` vs `Unavailable`" can only be assessed after (1)/(2). Option B remains
   not the remedy.
4. **Do not** weaken the `OGA-DROP` 1:1 audit, redefine `Unavailable`, or
   deregister drop checks to make the symptom disappear.

### 9.7 Residuals and non-claims (Revision 2)

- **Not claimed:** that a runtime invalid free occurred; that the `g1`/`p3`
  `OGA-DBLFREE` `Satisfied` proves their programs are ownership-sound (it shows only
  that the double-free obligation had matching, class-`Drop` records and no R1/R2/R3
  counter-evidence); or that `a2`/`b4`/`p5` *would* `Reject` once records match — that
  remains a **prediction** to be measured after the evidence fix.
- B2/B3/B4 still untouched. No staging/commit.
- **Repository artifacts:** the single report file (this document) and the
  authorized additive `main.rs` flag. Probe outputs remain under
  `%TEMP%\opencode\b1w02\` (outside the repo).
