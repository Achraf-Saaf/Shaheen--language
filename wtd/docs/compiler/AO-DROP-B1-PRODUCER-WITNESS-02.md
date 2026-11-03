# AO-DROP-B1-PRODUCER-WITNESS-02

**Audit ID:** AO-DROP-B1-PRODUCER-WITNESS-02
**Subject:** Resolve B1 §5 U1/U2 with read-only producer evidence — can the
default (shipping) AST pipeline actually emit a `Drop` whose `state_at` is
`MaybeInit`, and if so does the ownership gate `Reject` the program?
**Authority:** Architecture owner
**Status:** READ-ONLY EVIDENCE COLLECTION (implementation NOT authorized)
**Reviewer:** Big Pickle (AI Auditor, READ-ONLY)
**Date:** Tue Oct 13 2026
**Repo toplevel:** `A:/wtd` • **CWD:** `A:/wtd/wtd` • **Branch:** `milestone/i9.3`
**HEAD measured this review:** `df1efa21163294ed85ada81906b8ae34d5020691`

Supersedes the *unresolved* items of `AO-DROP-B1-CARRIER-REACHABILITY-01.md`
(§5 U1, §6.3 U2). Reuses its verified carrier/codegen findings without
re-derivation.

---

## 0) Scope, policy, and what was / was not done

**Authorization (verbatim intent):** READ-ONLY evidence collection; implementation
NOT authorized; source/test/spec/gate edits PROHIBITED; no build; no LLVM run; no
temporary instrumentation or tests added to the repo. Deliver this report and
**STOP** for architectural review.

Performed (all non-mutating w.r.t. the repository):

- File reads and `grep` of `src/main.rs`, `src/ast_to_mir.rs`, `src/nll.rs`,
  `src/drop_elaboration.rs`, `src/ownership_gate.rs`, `src/mir.rs`,
  `src/mir_to_ir.rs`, `src/move_tracking.rs`.
- Read-only git: `rev-parse HEAD`, `status --porcelain`, `diff --stat`,
  `diff -- src/ownership_gate.rs`.
- Execution of the **pre-existing prebuilt** `target/debug/shahin.exe` on
  **externally generated** `.sha` probe programs (under
  `C:\Users\user\AppData\Local\Temp\opencode\b1w02\`), using only the existing
  `--dump-before canonicalize` facility. No repository file was added, edited,
  moved, or removed; no test was added or executed; no build was run.

**Compliance notes:**

- No LLVM end-to-end. The only program that reached code generation (`t1`, which
  has no drops) aborted at the external `gcc` toolchain step
  (`codegen` → missing `gcc`); `SHAHIN_LLVM_PREFIX` / `SHAHIN_W64DEVKIT` unset and
  `llc`/`clang`/`llvm-as` absent from `PATH`. No LLVM was executed.
- The only artifact created in the repository is **this report**.
- B2 (partial-move / `Open`), B3 (unwind/throw drops), B4 (terminator-operand
  moves) are untouched, as in B1.

### 0.1 Provenance and the inspection facility

- HEAD `df1efa2` ("ownership_gate: wire Path B move-carrier into real_main;
  drop-schedule fix (StorageDead is not a move)"). `git status --porcelain`:
  ` M wtd/src/drop_elaboration.rs`, ` M wtd/src/ownership_gate.rs`, and the
  untracked AO-DROP-B1/AO-DROP-SCHEDULE docs (this report adds one more).
- Inspection facility: `A:/wtd/wtd/target/debug/shahin.exe`,
  **136 368 950 bytes**, built `2026-10-13 04:36:16`,
  SHA-256 `A2FFC0ECBFC9067CA6DCE925B1DCCED239487D061E329E87EC2FFFB15798A2DD`.
  **It cannot be rebuilt** (build prohibited).

**Staleness assessment (load-bearing, disclosed):**

| Source file | mtime | Exe mtime | Working-tree diff | Consequence |
|---|---|---|---|---|
| `ownership_gate.rs` | 04:42:32 | 04:36:16 | 36 lines, **test-only** (verified via `git diff`: only `mod tests`, the `path_b_struct…repaired` pin rename/asserts) | Exe gate behaviour **=** working-tree gate behaviour |
| `drop_elaboration.rs` | 04:37:25 | 04:36:16 | S2/S3 (uncommitted) | Exe may predate the final S2/S3 edit — see below |
| `ast_to_mir.rs`, `nll.rs`, `move_tracking.rs` | ≤ 04:33:21 | 04:36:16 | committed (none) | Exe schedule **=** working tree **=** HEAD |

The `drop_elaboration.rs` mtime is ~1 min newer than the exe, so the exe *may*
not contain the exact final S2/S3 text. This does **not** weaken the findings,
because the state reconstruction is validated **empirically against the exe's own
keep/prune behaviour** (§3.4): the exe keeps an `Init` drop, keeps a `MaybeInit`
drop, and prunes an `Uninit` drop at the *same join* in two programs that differ
only by one trailing call. That is exactly `drop_style_at`
(`Init→Static`, `Uninit→Dead`, `MaybeInit→Conditional`) and cannot be produced by
the pre-S2 global-final-state classifier (which would also prune the `Init`
drop). So the exe's elaborator already behaves per-point like the working-tree
source, and the reconstructed `state_at` values below are the values the
working-tree pipeline produces.

---

## 1) Carrier-selection trace — **VERIFIED** (re-confirmed this review)

| Site | Evidence |
|---|---|
| `src/main.rs:785` | `let use_arena = raw_args.iter().any(\|a\| a == "--arena");` |
| `src/main.rs:1283` | `if use_arena {` — the Arena carrier; returns before the legacy gate/codegen |
| `src/main.rs:2113` | `let _ = sema_arena.materialize_move_facts_ast(&all_programs[..]);` |
| `src/main.rs:2115` | `generate_mir_from_program(...)` — legacy AST → MIR producer |
| `src/main.rs:2400` | `let gate = OwnershipForward::new(input);` |
| `src/main.rs:2404` | `GateVerdict::Reject => { eprintln!("[OWNERSHIP GATE] REJECT"); exit(1) }` |
| `src/main.rs:2405` | `GateVerdict::Unavailable => { eprintln!("[OWNERSHIP GATE] UNAVAILABLE"); exit(2) }` |
| `src/main.rs:2412` | `let mir_ir = generate_ir_from_mir(...)` |

- Default invocation (no `--arena`) never enters `use_arena`; it runs
  `generate_mir_from_program` → ownership gate → (codegen). There is no third
  carrier.
- `drop_elaboration` runs **only** in the AST carrier (`ast_to_mir.rs:587,649`;
  no `arena_to_mir` call).
- Entry zero-init of owned slots is emitted **only** when
  `mir.typed_locals_count > 0` (`mir_to_ir.rs:2454-2479`), and
  `typed_locals_count` is set **only** by `ArenaToMir` (`arena_to_mir.rs:916`).
  The AST carrier has `typed_locals_count == 0`; `StorageLive` is a no-op in
  codegen (`mir_to_ir.rs:2553`).
- **Therefore the shipping default carrier is the legacy AST carrier, which runs
  the `Conditional`/`MaybeInit` machinery and has no entry zero-init.** (B1 §2.4,
  re-confirmed.)

---

## 2) Method (read-only, external)

- **Probe:** run the existing exe on each `.sha` with
  `shahin.exe --dump-before canonicalize <case>` from a scratch dir containing a
  copy of `stdlib`. The pass-manager dump prints the **post-elaboration** MIR
  (`MirFunction::to_json`, `mir.rs`) — the exact instruction stream whose `Drop`s
  the elaborator decided to keep.
- **Evaluator (analysis only, outside the repo):** re-implemented the source
  dataflow and replayed it over the emitted MIR: `entry_state` (params `Init`,
  others `Uninit`), `join_point_state` (`drop_elaboration.rs:97`), `transfer_instr`
  (`:241-260`), `apply_rvalue_moves` (`:263-283`), and
  `drop_style_at` (`:197-211`). For each emitted `Instruction::Drop(local)` the
  evaluator reports `state_at := point_states[loc].locals[local]`.
- **No repo instrumentation:** the evaluator is a standalone script under
  `%TEMP%\opencode\b1w02\` (outside the repository). `MirFunction::to_json` is not
  valid JSON (numeric `locals` keys, unescaped quotes inside instruction debug
  strings), so the evaluator parses line-by-line; this is noted only to document
  that no compiler facility exposes these fields (see §5).
- **Corpus:** 45 synthesized programs — `c1–c10`, `a1–a4`, `b1–b4`, `c1–c6`,
  `d1–d4`, `e1–e2`, `f1–f4`, `g1–g2`, `t1–t3`, `p1–p6` — plus pre-existing
  fixtures (`v00a/b/c`, `v02`, `v04`, `v05`, `repro_*`). All are outside the repo.

---

## 3) U1 — can the default pipeline emit a `Drop` with `state_at = MaybeInit`?

### 3.1 The classification rule — **VERIFIED** (source)

```
state_at(loc, local)              drop_elaboration.rs:215
  point_states[loc].locals[local] -> {Init, Uninit, MaybeInit}
drop_style_at(local, loc)         drop_elaboration.rs:197-211
  Init -> Static      (kept)
  Uninit -> Dead      (instruction REMOVED)
  MaybeInit -> Conditional
elaborate_drops_in_mir            drop_elaboration.rs:728-770
  Static/Conditional -> push(instr.clone()) when no flag exists (:768)
drop_flags                        drop_elaboration.rs:410,427 -> ZERO production callers
```

`get_or_create_drop_flag` / `get_or_create_field_drop_flag` have **no production
callers** (repo-wide `grep`: only their definitions). Hence `drop_flags` /
`field_drop_flags` are always empty and **every `Conditional` drop is emitted
unconditionally** (`drop_elaboration.rs:768`). (This matches B1 §3.)

### 3.2 Witnesses — **WITNESS FOUND**

Five programs (default carrier; exe SHA `…98A2DD`) emit a `Drop` at a point the
working-tree pipeline classifies `MaybeInit`. All drops are emitted with **no
guard instructions** around them (no flag init/assign), so even if a flag map
existed these sites are unguarded.

**W1 — `a2_decl_branch_unused_extra`**
`دالة main() -> عدد { إذا (1 == 1) { متغير س = "نص"; اطبع_عدد(1) } ارجع 0 }`

```
locals: 0:bool  1:Str  2:Number
block0: Assign(0,true)                 -> SwitchInt(0)[1,2]
block1: StorageLive(1) Assign(1,"نص") StorageDead(1)  -> Call(...) target=4
block2: (empty)                        -> Goto 3
block3: StorageDead(2) **Drop(1)** StorageDead(1) StorageDead(0)
        StorageDead(2) StorageDead(1) StorageDead(0)  -> Return(0)
block4: (empty)                        -> Goto 3
```

Point state at the drop: block3 `local1 = Init` on the block4 path, `Uninit` on
the block2 path ⇒ **`state_at(block3,stmt1, local1) = MaybeInit`** ⇒
`drop_style_at = Conditional` ⇒ emitted unconditionally. Verdict: **UNAVAILABLE
(exit 2)**.

**W2 — `b4_move_then_early_return2`**
`دالة main() -> عدد { متغير س = "نص"; إذا (1 == 1) { متغير ص = س; اطبع_عدد(1) } ارجع 0 }`

```
block0: StorageLive(0) Assign(0,"نص") Assign(1,true) -> SwitchInt[1,2]
block1: StorageLive(2) Assign(2,move(0)) StorageDead(2) -> Call target=4
block2: (empty) -> Goto 3
block3: StorageDead(3) **Drop(2)** StorageDead(2) StorageDead(1) StorageDead(0) … -> Return(0)
block4: (empty) -> Goto 3
```

`local2 = Init` (block1 assigned it by move) vs `Uninit` (block2 never touched) ⇒
**`state_at(block3,stmt1, local2) = MaybeInit`**. Verdict: **UNAVAILABLE (exit 2)**.

**W3 — `g1_if_move_else_reinit`**
`دالة main() -> عدد { متغير س = "نص"; إذا (1 == 1) { متغير ص = س } وإلا { س = "آخر" } ارجع 0 }`

```
block0: StorageLive(0) Assign(0,"نص") Assign(1,true) -> SwitchInt[1,2]
block1: StorageLive(2) Assign(2,move(0)) Drop(2) StorageDead(2) -> Goto 3
block2: Assign(0,"آخر") -> Goto 3
block3: StorageDead(3) StorageDead(2) StorageDead(1) **Drop(0)** StorageDead(0)
        StorageDead(3) StorageDead(2) StorageDead(1) StorageDead(0) -> Return(0)
```

`local0 = Uninit` (then moved it out) vs `Init` (else reassigned) ⇒
**`state_at(block3,stmt3, local0) = MaybeInit`**. Verdict: **UNAVAILABLE (exit 2)**.

**W4 — `p3_struct_if_move`** (`هيكل شخص { اسم: نص }` inspectable struct)
`متغير ش = شخص{…}; إذا (1==1) { متغير ص = ش } وإلا { ش = شخص{…} } ارجع 0`

```
block0: StorageLive(0) Assign(0,struct) Assign(1,true) -> SwitchInt[1,2]
block1: StorageLive(2) Assign(2,move(0)) **Drop(2)** StorageDead(2) -> Goto 3
block2: Assign(4,struct) Assign(0,copy(4)) -> Goto 3
block3: **Drop(4)** StorageDead(4) StorageDead(3) StorageDead(2) StorageDead(1)
        **Drop(0)** StorageDead(0) … -> Return(0)
```

Two `MaybeInit` drops:
- `state_at(block3,stmt0, local4) = MaybeInit` (compiler temp: `Init` on the else
  path, never written on the then path) ⇒ **Drop(4)**.
- `state_at(block3,stmt5, local0) = MaybeInit` (`Uninit` then / `Init` else) ⇒
  **Drop(0)**.
Verdict: **UNAVAILABLE (exit 2)**.

**W5 — `p5_struct_branch_move`**
`متغير ش = شخص{…}; إذا (1==1) { متغير ص = ش; اطبع_عدد(1) } ارجع 0`

```
block0: StorageLive(0) Assign(0,struct) Assign(1,true) -> SwitchInt[1,2]
block1: StorageLive(2) Assign(2,move(0)) StorageDead(2) -> Call target=4
block2: (empty) -> Goto 3
block3: StorageDead(3) **Drop(2)** StorageDead(2) StorageDead(1) StorageDead(0) … -> Return(0)
block4: (empty) -> Goto 3
```

`state_at(block3,stmt1, local2) = MaybeInit` ⇒
emitted unconditionally. Verdict: **UNAVAILABLE (exit 2)**.

**Conclusion U1: WITNESS FOUND.** The shipping AST pipeline emits `Drop`s whose
reconstructed `state_at` is `MaybeInit`, unguarded, for both user locals (W1–W5)
and a compiler temp (W4 `local4`).

### 3.3 Mechanism (source-cited)

Two schedule producers can place a `Drop` at a branch merge, plus the
elaboration that makes it unconditional:

1. **`drop_all_active_locals`** (`ast_to_mir.rs:6623-6645`), invoked at every
   `Return` (`ast_to_mir.rs:4222`) and cleanup sites (`:916,1036,1168,1643,1810`):
   it emits a `Drop` for **every** local in `0..next_local_id` with
   `needs_drop && !moved_locals.contains(local)` at the return/cleanup block. When
   that block is a branch merge and the local was conditionally initialized (or
   conditionally moved), the drop point is `MaybeInit`.
   - W1/W2/W4/W5: the branch-declared local is `Init` on the declaring branch and
     `Uninit` on the other ⇒ merge is `MaybeInit`.
   - W3 (and `p3` `local0`): the local is moved in one arm (adding it to the
     **global, path-insensitive** `moved_locals`, `ast_to_mir.rs:1977,1988`) but
     **reassigned in the other arm**, which *removes* it from `moved_locals`
     (`ast_to_mir.rs:4130` and siblings `:5068,5166,5210,5964,6128`). The censor
     is therefore cleared globally and the merge drop is scheduled — where the
     moved arm leaves the local `Uninit` ⇒ `MaybeInit`.
2. **`nll::insert_automatic_drops` "no last use" fallback**
   (`nll.rs:1443-1452`): if a `needs_drop` local has no recorded last use, it
   pushes `Drop(local)` at the **end of the first block that returns** — again a
   merge/return block, and it does **not** consult `moved_locals`. This can
   independently produce the same shape. (Which of (1)/(2) emitted a given site is
   **not CLI-observable**; see §5.)

The scope-exit sweep (`ast_to_mir.rs:1861-1888`) is the *suppressor* that makes
the branch-local case non-obvious: it drops a block-declared local **only if the
block did not end in a terminator** (`block_was_terminated`, `:1865,1882`). When
the declaring branch ends in a call/return (`W1,W2,W4,W5`; `اطبع_عدد(...)`), the
branch emits only `StorageDead` and the drop decision is deferred to the merge.

Elaboration then classifies the merge point: `transfer_instr` (`:241-260`) and
`join_point_state` (`:97`) yield `MaybeInit`; `drop_style_at` (`:197-211`) maps it
to `Conditional`; `elaborate_drops_in_mir` (`:728-770`) pushes it unchanged
because `drop_flags` is empty (`:768`).

### 3.4 Differential validation of the reconstruction — **VERIFIED**

`c10_decl_in_branch` is `a2` **minus** the trailing `اطبع_عدد(1)`:
`دالة main() -> عدد { إذا (1 == 1) { متغير س = "نص" } ارجع 0 }`

```
block0: Assign(0,true) -> SwitchInt[1,2]
block1: StorageLive(1) Assign(1,"نص") **Drop(1)** StorageDead(1) -> Goto 3
block2: (empty) -> Goto 3
block3: StorageDead(2) StorageDead(1) StorageDead(0)
        StorageDead(2) StorageDead(1) StorageDead(0) -> Return(0)     # NO Drop(1)
```

- block1 `Drop(1)` is **present** ⇒ the exe did **not** use the pre-S2
  global-final `Uninit` classifier (that would have pruned it, since `local1`'s
  final state is `Uninit`). ⇒ per-point.
- block3 `local1` is `Uninit` on **both** predecessor paths (dropped in block1 /
  never initialized in block2) ⇒ `Dead` ⇒ the exe **pruned** the merge drop (it is
  absent).
- `a2` block3 has the drop **kept** because one path leaves `local1 Init`.

The single trailing call (`اطبع_عدد(1)`) moves the drop decision from the branch
(`Init` → Static, kept) to the merge (`MaybeInit` → Conditional, kept). The exe's
own keep/prune pattern across `c10`/`a2` is exactly `drop_style_at`, so the
reconstruction is trustworthy and the witnesses are not classifier artifacts.

### 3.5 Negative controls — **recorded**

| Case | Shape | Observed |
|---|---|---|
| `c10` | decl in branch (no trailing call) | `Drop(1)` in branch (`Init`); merge drop pruned (`Uninit`) |
| `c2_if_move_both` | move in both arms | `REJECT` (exit 1); all drops `Init` |
| `c3_if_move_useafter` | move in arm, then `اطبع(س)` (terminator use) | `REJECT`; drop skipped (B4: terminator operands untracked) |
| `c4_while_move`, `c5` | conditional move in a loop | `E40001 Use of moved value` → **aborts before MIR** (no dump) |
| `t2_str_decl` | single unused `Str`, no branch | one `Drop`, `Init`; `UNAVAILABLE` |
| `t1_trivial` | no drop-needing local | no drops; `Accept` (codegen attempted, fails at missing `gcc`) |
| `t3_str_two` | `س="نص"; ع=س` | `REJECT` |

No case with a conditionally-declared local was observed to be `Accept`; no case
in which a `MaybeInit` drop reached codegen was observed.

---

## 4) U2 — does the actual ownership gate `Reject` the program?

### 4.1 Observed verdicts (exe, default carrier)

| Program | `MaybeInit` drop? | Gate verdict | Exit |
|---|---|---|---|
| `W1 a2` | yes | **UNAVAILABLE** | 2 |
| `W2 b4` | yes | **UNAVAILABLE** | 2 |
| `W3 g1` | yes | **UNAVAILABLE** | 2 |
| `W4 p3` | yes (×2) | **UNAVAILABLE** | 2 |
| `W5 p5` | yes | **UNAVAILABLE** | 2 |
| `t2_str_decl` | no (drop `Init`) | UNAVAILABLE | 2 |
| `c2`, `c3`, `t3` | no | REJECT | 1 |
| `t1_trivial` | no drop | Accept | (codegen) |

**Result: the gate did NOT `Reject` any `MaybeInit` witness; it returned
`Unavailable` (exit 2).** The producer → records → gate-`Reject` link asserted as
the B1 §6.2 *rule* was **not** exercised by a real producer program in this
corpus. This is the U2 outcome: **Unresolved as "Reject"; observed as
"Unavailable".**

### 4.2 Why `Unavailable` is not "safety"

- `Unavailable` is an **evidence-gap** verdict (`main.rs:2405`), not a
  contradiction of the drop. `main.rs:2402-2406` exits on `Reject` (1) and
  `Unavailable` (2) before codegen (`:2412`), so in the current build these
  witnesses do **not** reach codegen — but that halt is produced by an
  unavailable obligation, not by a demonstrated drop defect.
- A program with a single ordinary unconditional drop and no `MaybeInit` (`t2`)
  is **also** `Unavailable`, so `Unavailable` here is a general drop-evidence gap,
  not a specific detection of the `MaybeInit` shape. Conversely `c2`/`c3`/`t3`
  (`REJECT`) show some drop programs do fail a `Failed` obligation.
- Per the order, I do **not** infer safety from `Accept`, from an empty flag map,
  or from a null check; symmetrically, I do **not** treat `Unavailable` as proof
  that the unguarded `MaybeInit` drop is safe. It is a halt, not a verdict.

### 4.3 Missing capability (exact)

The CLI exposes only the **overall** verdict and exit code:

- no flag prints the gate's per-obligation report (`OGA_DROP`/`OGA_DBLFREE`/
  `OGA_UAM`/`OGA_MOVE` status+reason); `use_metrics_json` /`--metrics-json`
  (`main.rs:795`) is performance metrics only; and
- the `GateVerdict` returned by `OwnershipForward::evaluate` is consumed at
  `main.rs:2403-2405` and discarded.

Therefore the **identity of the `Unavailable` obligation** for W1–W5 could not be
observed without adding instrumentation (prohibited) or building/running the gate
tests (build prohibited). Reported as the exact missing capability.

---

## 5) Required records: `drop_records` / `move_records` — **MISSING CAPABILITY**

The order asks to record, per emitted `Drop`, the corresponding
`drop_records`/`move_records` alongside `state_at`.

- **`state_at` is not CLI-exposed.** No flag prints `point_states`/`state_at`;
  they exist only on `DropElaboration` (`drop_elaboration.rs:215`). Reconstructed
  by replay (§2), validated against the exe's own behaviour (§3.4).
- **`MirFunction::to_json` does not serialize records.** The pass-manager dump
  contains only `name`, `entry`, `param_count`, `locals`, `blocks`
  (observed in every dump; `mir.rs`). Neither `drop_records` nor `move_records`
  appear. (`drop_records` is snapshotted post-elaboration at
  `ast_to_mir.rs:595-616` with `fact: None`, `terminal: false`; `move_records` are
  appended in `lower_consuming_expression`, `ast_to_mir.rs:1967+`).
- **No pre-elaboration MIR dump exists.** Elaboration runs inside
  `generate_mir_from_program`, before the pass manager, so `--dump-before` cannot
  capture the elaborator's input.

**Inferred record contents (not observed):** for W1 the snapshot would contain one
`drop_records` entry `(local = 1, Location { block: 3, statement: 1 }, fact=None,
terminal=false)`; W2 `(local=2, block3 stmt1)`; W3 `(local=0, block3 stmt3)`; W4
`(local=4, block3 stmt0)` and `(local=0, block3 stmt5)`; W5 `(local=2, block3
stmt1)`. `move_records` for W2/W4/W5 would carry the fact-anchored `move` flips of
`س`/`ش` (`Assign(dst, use(move(src)))` in the then-block). These are **inferences
from the emitted MIR**, flagged as such because the CLI cannot expose them.

---

## 6) Conclusions — Verified / Refuted / Unresolved

### 6.1 Verified

| # | Claim | Evidence |
|---|---|---|
| V1 | Shipping default carrier is the legacy AST carrier; `--arena` is opt-in and returns before the legacy gate/codegen. | `main.rs:785,1283,2113,2115,2400,2412`; §1 |
| V2 | `drop_style_at` maps `Init→Static`, `Uninit→Dead` (prune), `MaybeInit→Conditional`; the AST carrier runs it. | `drop_elaboration.rs:197-211,587`; `ast_to_mir.rs:587` |
| V3 | In production no drop flags are created; every `Conditional` drop is emitted unconditionally. | `drop_elaboration.rs:410,427,753-770`; zero production callers (§3.1) |
| V4 | The AST carrier has no entry zero-init and `StorageLive` is a no-op. | `mir_to_ir.rs:2454-2479`; `arena_to_mir.rs:916`; `mir_to_ir.rs:2553` |
| V5 | The exe classifies `Drop` per-point exactly like `drop_style_at` (keeps `Init` and `MaybeInit`; prunes `Uninit` at a merge). | `c10` vs `a2` differential, §3.4 |
| **V6** | **The default AST pipeline emits `Drop`s at points whose `state_at` is `MaybeInit`, unguarded.** Witnesses W1–W5 (§3.2). | exe MIR + reconstructed `state_at`; §3.3 mechanism |
| V7 | Both schedule producers that can reach a merge drop (`drop_all_active_locals` at return; `nll` "no last use" fallback) do not require the local to be unconditional, so branch-conditional shape is reachable. | `ast_to_mir.rs:6623-6645,4222,4130,1977`; `nll.rs:1443-1452` |
| V8 | For all five witnesses the gate returned `Unavailable` (exit 2), not `Reject`. | §4.1 |

### 6.2 Refuted

| # | Claim | Why refuted |
|---|---|---|
| R1 | "A `MaybeInit` drop is unreachable on the shipping AST pipeline (B1 §5 U1)." | **Refuted.** W1–W5 emit exactly such drops (V6). |
| R2 | "The gate observes such a program and `Reject`s it (the B1 §6.2 rule applied to real output)." | **Not observed.** The gate returned `Unavailable` for every witness; the rule remains untested against producer output. |
| R3 | "No drop-flag map ⇒ no `Conditional` hazard." | The empty map is *why* `Conditional` is unconditional (`:768`); it is the hazard. |
| R4 | "The null-free check makes an unguarded `Drop` safe on the AST carrier." | No entry zero-init (V4); a never-written slot can be non-null garbage. (B1 §4.) |

### 6.3 Unresolved

| # | Claim | State | Why |
|---|---|---|---|
| U2 | Whether the gate `Reject`s a real `MaybeInit` producer program | **Unresolved** | Observed `Unavailable`, not `Reject`; the obligation identity is not CLI-exposed (§4.3). |
| U2b | Whether a `MaybeInit` witness can reach codegen at all | **Unresolved** | No witness reached `Accept` in 45 programs; `t2` (ordinary drop) is already `Unavailable`. Not proof of unreachability (report-only). |
| X1 | Which scheduler emitted a given drop site (`drop_all_active_locals` vs `nll` fallback) | **Unresolved** | Not observable without instrumentation (§5). |
| X2 | Whether S2/S3 (per-point) *introduced* vs merely failed to remove the witnesses | **Unresolved** | The exe already behaves per-point (§3.4); the pre-S2 global classifier is not runnable (no build). Inferred (not observed): a global-final classifier would prune W1's `Uninit`-final drop. |

Out of scope, unchanged: **B2** (partial-move/`Open`), **B3** (unwind/throw),
**B4** (terminator-operand moves).

---

## 7) Smallest additional evidence needed

1. **Gate obligation identity (to resolve U2).** The minimal, read-only step is a
   facility that prints the `ObligationStatus` list the gate already computes
   (`report.obligations`): which of `OGA_DROP`/`OGA_DBLFREE`/`OGA_UAM`/`OGA_MOVE`
   is `Unavailable` vs `Failed` for W1–W5. Options (each needs owner approval):
   expose the existing `report` before it is discarded at `main.rs:2403-2405`, or
   run the existing gate tests (requires a build, currently prohibited).
2. **`state_at` / `drop_records` / `move_records` exposure.** The minimal step is
   to extend `MirFunction::to_json` (or add a `--dump-records` flag) so the
   elaborator's `point_states` and the post-elaboration `drop_records` appear in
   the dump. Until then, `state_at` remains **reconstructed** (validated in §3.4)
   and the records remain **inferred**.
3. **Pre-elaboration MIR.** A dump point *before* `elaborate_drops` inside
   `generate_mir_from_program` would let a reviewer read the exact input the
   classifier saw, removing the last reconstruction dependency.

None of these is produced here (instrumentation/build prohibited).

---

## 8) Recommendation — proven defect vs potential hazard

- **Proven (defect, producer-side).** The shipping AST pipeline **actually emits
  unguarded `Drop`s at `MaybeInit` points** (V6, W1–W5), including for a compiler
  temp. On this carrier the two mitigations that would neutralise it are absent:
  no entry zero-init (V4) and no drop flags (V3). B1 §5 U1 is **resolved to
  "reachable"**; the hazard is no longer merely a mechanism.
- **Not proven (gate link, runtime).** The gate did **not** `Reject` these
  programs; it returned `Unavailable`. In the current build the witnesses halt
  before codegen (`main.rs:2405`), so an actual invalid free was **not**
  demonstrated at runtime — but the halt is an evidence gap, **not** a verified
  rejection of the drop defect, and must not be read as safety.
- **Verdict.** This upgrades B1 from "potential hazard with unresolved
  reachability" to **"a demonstrated producer defect with the gate's
  catch-and-reject link still unresolved."** The determination of whether the
  gate is an adequate second line of defence requires §7.1.
- **Recommended next order (do not act yet).** A read-only gate-report exposure
  (§7.1) on W1–W5 to establish whether the `Unavailable` is the drop-shape
  obligation or an unrelated gap. Repair options (guard the `Conditional` drop vs
  entry zero-init on the AST carrier) remain an architecture choice and must wait
  for the owner's ruling. Do not change spec/acceptance/gate policy to make the
  hazard disappear.

---

## 9) Exclusions and remaining uncertainty

- No source/test/spec/gate edits; no instrumentation/tests added to the repo; no
  build; no LLVM run; no staging/commits. The only repo artifact is this report;
  probe scripts/dumps live under `%TEMP%\opencode\b1w02\` (outside the repo).
- The exe is stale w.r.t. `drop_elaboration.rs` (S2/S3, uncommitted) but its
  observed keep/prune behaviour already matches `drop_style_at`; the
  `ownership_gate.rs` working-tree diff is **test-only** (verified), so gate
  behaviour equals the working tree. `state_at` values are therefore considered
  valid but are **reconstructed**, not exported by a compiler facility (§5).
- U2 (gate `Reject` link), U2b (codegen reachability), X1 (scheduler attribution),
  X2 (S2 causality) remain the outstanding uncertainties. B3 (unwind) is not
  exercised; B2/B4 are untouched.
- Provenance: measured at HEAD `df1efa2` with `drop_elaboration.rs` and
  `ownership_gate.rs` as uncommitted working-tree changes. This report is the
  only artifact added to the repository.
