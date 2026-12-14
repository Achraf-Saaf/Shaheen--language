# AO-DROP-B1-REMEDIATION-CONTRACT-01

**Audit ID:** AO-DROP-B1-REMEDIATION-CONTRACT-01
**Subject:** Choose a remediation for the proven B1 producer defect — the shipping AST
pipeline emits an **unguarded `Drop` at a `MaybeInit` join**, and the ownership gate's
catch-and-`Reject` link for it is still unresolved.
**Authority:** Architecture owner
**Status:** CONTRACT-ONLY — implementation, builds, LLVM runs, and gate/spec/test edits
are **NOT** authorized. This document is a proposal for architectural ruling.
**Reviewer:** Big Pickle (AI Auditor, READ-ONLY)
**Date:** Tue Oct 13 2026
**Repo toplevel:** `A:/wtd` • **CWD:** `A:/wtd/wtd` • **Branch:** `milestone/i9.3`
**HEAD measured this review:** `df1efa21163294ed85ada81906b8ae34d5020691`
**Upstream evidence:** `AO-DROP-B1-PRODUCER-WITNESS-02.md` (W1–W5, U1 resolved, U2 unresolved);
`AO-DROP-B1-CARRIER-REACHABILITY-01.md`; `AO-DROP-SCHEDULE-FIX-CONTRACT-01.md` (format precedent).

---

## 0) Scope, policy, and evidence discipline

### 0.0 What this document is / is not

This is a **remediation contract**: it enumerates the exact MIR/codegen/gate invariants each
candidate repair must satisfy and the acceptance criteria that would demonstrate it. It is
**not** an implementation, and it makes **no** source, test, specification, gate, or
build-system change. The only artifact it adds to the repository is this file.

Performed for this contract (all read-only w.r.t. the repository): file reads and `grep` of
`src/main.rs`, `src/ast_to_mir.rs`, `src/nll.rs`, `src/drop_elaboration.rs`,
`src/ownership_gate.rs`, `src/type_properties.rs`, `src/semantic_arena.rs`, `src/mir.rs`,
`src/mir_to_ir.rs`, and read-only `git rev-parse/status/diff`. No program was executed here;
the `[EXE]` facts are carried forward from `AO-DROP-B1-PRODUCER-WITNESS-02.md`, which ran the
prebuilt `target/debug/shahin.exe` on externally generated probes. No build; no LLVM; no
instrumentation or test added; no staging/commits.

### 0.1 Evidence tags (used on every load-bearing claim)

| Tag | Meaning |
|---|---|
| `[SRC]` | **Source-observed** — an exact, quoted source location read this review. |
| `[EXE]` | **Measured on the prebuilt executable** (`shahin.exe`, SHA-256 `A2FFC0…98A2DD`) in `AO-DROP-B1-PRODUCER-WITNESS-02.md`. |
| `[REC]` | **Reconstructed** — derived by replaying the source dataflow over emitted MIR (validated against the exe's own keep/prune behavior in the witness report §3.4). Not exported by any compiler facility. |
| `[HYP]` | **Unverified hypothesis** — source-derived conjecture; explicitly not proven. |
| `[PROPOSED]` | A semantic/implementation requirement this contract asks architecture to adopt. |
| `[OPEN]` | An unresolved assumption or decision requiring an architectural ruling. |

Per the order: witnesses establish **reachability in the inspected executable**. They do
**not** establish an observed invalid free and do **not** prove the exact obligation
responsible for `Unavailable`. Nothing below infers safety from `Accept`, an empty flag map,
or a null check.

### 0.2 Provenance / staleness (carried from the witness report)

- Working tree: `M wtd/src/drop_elaboration.rs` (S2/S3, uncommitted), `M wtd/src/ownership_gate.rs`
  (36 lines; `[SRC]` verified **test-only** in the prior review), plus untracked docs. HEAD `df1efa2`.
- `shahin.exe` (built `2026-10-13 04:36:16`) predates the `drop_elaboration.rs` mtime by ~1 min,
  so the exe *may* not contain the exact final S2/S3 text — but its keep/prune pattern is already
  per-point (`[EXE]`/`[REC]`, `c10` vs `a2` differential), so the reconstructed `state_at` values
  are the values the working-tree pipeline produces. `ownership_gate.rs` behavior of the exe
  **equals** the working tree (diff is test-only). No build is possible or authorized.

---

## 1) Problem statement — what must be repaired, stated as invariants

### 1.1 The proven defect `[SRC]`/`[EXE]`

`AO-DROP-B1-PRODUCER-WITNESS-02.md` §6.1 **V6**: the shipped default (AST) carrier emits
`Instruction::Drop(place)` at program points where the elaborator's own per-point state is
`MaybeInit` (`Init` on one predecessor path, `Uninit` on another). Witnesses W1–W5. The drop is
emitted **unguarded** — no branch, no flag test.

Two producer mechanisms can place the drop at a merge (`[SRC]`, report §3.3):

1. `drop_all_active_locals` (`ast_to_mir.rs:6623`), invoked at every `Return`
   (`ast_to_mir.rs:4222`) and cleanup site; it drops every `needs_drop` local that is **not** in
   the path-insensitive global `moved_locals` set, at the return/cleanup block. If that block is a
   merge and the local was conditionally initialized/moved, the drop point is `MaybeInit`.
2. `nll::insert_automatic_drops` "no last use" fallback (`nll.rs:1443-1452`), which pushes
   `Drop(local)` at the end of the first returning block and does **not** consult `moved_locals`.

The elaborator then classifies the point (`drop_elaboration.rs:197-219`, `[SRC]`):

```
Init      -> DropStyle::Static       -> emit unconditionally            (mir drop_elaboration.rs:749-752)
Uninit    -> DropStyle::Dead         -> prune                           (mir drop_elaboration.rs:746-748)
MaybeInit -> DropStyle::Conditional  -> emit unconditionally TODAY      (mir drop_elaboration.rs:753-769)
```

`[SRC]` In the `Conditional` arm, the guarded sub-branch (`drop_elaboration.rs:755-766`) is
**dead**: `drop_flags` is never populated in production because `get_or_create_drop_flag`
(`:410`) has **zero production callers** (only its definition and unit tests touch it; `[SRC]`
grep). Therefore the `else` at `:767-769` always runs and pushes the drop unchanged. (`V3`.)

### 1.2 The runtime consequence, and why it is currently latent `[SRC]`/`[EXE]`

`[SRC]` The AST carrier has **no entry zero-init** for owned slots: the S6 initialization at
`mir_to_ir.rs:2461-2479` is gated on `mir.typed_locals_count > 0`, and that counter is set only
by `ArenaToMir`. `[SRC]` `StorageLive`/`StorageDead` lower to no-ops (`mir_to_ir.rs:2553-2567`).
So an owned slot that is never written on a path holds uninitialized `alloca` garbage.

`[SRC]` The drop lowering (`mir_to_ir.rs:2575-2605`) does **not** test "was initialized"; it
null-checks the *value* before freeing (`emit_field_drops` leaf `:2667-2729`; `emit_pointer_drop`
`:2864-2954`) and stores `null` after freeing. So a never-written (garbage, non-null) slot is
freed → potential invalid free.

`[EXE]` However, **no witness reaches codegen today**: all of W1–W5 are `Unavailable` (exit 2)
at `main.rs:2405`, before `generate_ir_from_mir` (`main.rs:2412`). The defect is a **proven
producer defect whose runtime realization is gated off by an evidence-gap halt** — not an
observed crash.

### 1.3 The two invariants a remediation must restore

- **INV-P (producer):** For every emitted `Instruction::Drop(p)` at program point `q`, the
  shipping MIR must make the destruction *unconditional-and-valid* (the place is `Init` on every
  path reaching `q`) **or** *genuinely conditional* (the destruction is guarded so it executes
  only on paths where `p` is live). An unguarded `Drop` at a `MaybeInit` point violates INV-P.
- **INV-G (gate):** The ownership gate must return a **determinate** verdict for a program
  containing a `Drop` at a `MaybeInit` point: `Failed` (concrete counter-evidence) or `Satisfied`
  (the drop is provably valid/guarded). It may **not** silently depend on an undetermined
  evidence gap that happens to halt.

`[SRC]` Today INV-G is *not* met for W1–W5: the gate returns `Unavailable`, which per `main.rs:2405`
is a halt, and per `ownership_gate.rs:996-1010` is the "no Failed, some Unavailable" cap — a
generic evidence gap, not a drop-specific verdict.

---

## 2) The actual shipping path (ground truth for all options)

### 2.1 Carrier selection `[SRC]` (re-confirmed)

| Site | Fact |
|---|---|
| `main.rs:785` | `let use_arena = raw_args.iter().any(|a| a == "--arena");` |
| `main.rs:1283` | `if use_arena { … }` — Arena carrier returns before the legacy gate/codegen |
| `main.rs:2113` | `sema_arena.materialize_move_facts_ast(...)` |
| `main.rs:2115` | `generate_mir_from_program(...)` — the AST → MIR producer |
| `ast_to_mir.rs:587,649` | `elaborate_drops(...)` runs **only** in the AST carrier |
| `main.rs:2389-2400` | gate built with `type_props = sema_arena.type_prop_map.clone()` |
| `main.rs:2402-2406` | `Accept => {}`, `Reject => exit(1)`, `Unavailable => exit(2)` — **no `--force` branch** |
| `main.rs:2412` | codegen |

There is no third carrier. The default carrier is the AST carrier with `typed_locals_count == 0`.

### 2.2 Drop production and elaboration `[SRC]`

- Producers: `drop_all_active_locals` (`ast_to_mir.rs:6623`, at `:4222` Return and cleanup sites
  `:916,1036,1168,1643,1810`) and the `nll` fallback (`nll.rs:1443-1452`).
- Elaboration: `drop_elaboration.rs:569-584` = `collect_init_states` → `compute_point_states` (S2)
  → `elaborate_drops_in_mir` → `insert_drop_flag_inits`. Per-point state via
  `transfer_instr` (`:241-260`), `apply_rvalue_moves` (`:263-283`), `join_point_state`
  (`:97-108`, "differ → `MaybeInit`"), `drop_style_at` (`:197-219`).
- `drop_records` snapshot: `ast_to_mir.rs:595-616` — one `MirDropRecord { place, ty, location{block:block.id, statement}, terminal:false, fact:None }` per emitted `Drop`, taken **after** elaboration.
- Flag state: `next_flag_id = mir_local_count + 10000` (`drop_elaboration.rs:155`); **no `LocalDecl`
  is ever added** for a flag, and `drop_flags` is always empty in production (`:410`, zero callers).

### 2.3 Codegen drop protocol `[SRC]`

| Behavior | Location |
|---|---|
| Entry zero-init of owned slots — **Arena only** | `mir_to_ir.rs:2461-2479` |
| `Drop(place)` lowering | `mir_to_ir.rs:2575-2605` |
| Recursive field drop; leaf **null-checks, frees, then stores `null`** | `mir_to_ir.rs:2667-2729` |
| Pointer drop; **null-checks, frees, stores `null`** | `mir_to_ir.rs:2864-2954` |
| `type_needs_null` / `null_owned_value` (recursive initializer) | `mir_to_ir.rs:2958-2988`, `3030-3274` |
| Move source-nulling (`null_moved_place`) | `mir_to_ir.rs:2992-3026`, callers `:3800`, `:4232/4238` |
| `DropAndContinue` terminator lowering | `mir_to_ir.rs:6803-6809` — **emits only a comment; no drop, no branch** |

`[SRC]` So the codegen drop protocol is a **runtime value guard**: "free iff the slot is non-null,
then null it." It is a `mir_to_ir` convention, **not** a MIR-level invariant. `[SRC]`
`local_shahin_types` is populated for **every** local via `resolve_shahin_type(local.ty)`
(`mir_to_ir.rs:2264-2278`), independent of carrier, so the recursive initializer/dropper is
available on the AST carrier too.

### 2.4 The gate's drop evidence `[SRC]`

- Obligations: `OGA-PROV, OGA-UAM, OGA-MOVE, OGA-BORROW, OGA-NLL, OGA-DROP, OGA-DBLFREE`
  (`ownership_gate.rs:980-990`). Verdict precedence `:996-1010`: any `Failed` → `Reject`; else any
  `Unavailable` → `Unavailable`; else `Accept`.
- `OGA-DROP` (`evaluate_drop`, `:2597-2828`) audits schedule↔emission 1:1 (`:2608-2665`) and the
  dropped type's `need_drop` class (`:2667-2699`). Any mismatch or `Unresolved` class →
  `gap_count++` → `Unavailable`.
- `OGA-DBLFREE` (`evaluate_dblfree`, `:2864-2923`; state machine `DblfreeState`, `:1129-1592`):
  seeds params `Init` / others `Uninit` (`:1129-1140`), power-set joins at merges, and judges each
  `Drop` (`:1502-1555`) **only when `need_drop` classifies the dropped type as `Drop`**. `judge_drop`
  (`:1230-1338`): **R3** fires when `state_of(p)` contains `DBL_ST_UNINIT` (`:1310-1318`) — "drop of
  storage never initialized on this path" — which is exactly the `MaybeInit` shape. R1/R2 similarly.
  `Unresolved`/`NoDrop`/absent class → `gap_count++` → `Unavailable` (`:1524-1552`), and `judge_drop`
  is **not** called.
- `need_drop` is tri-state presence-aware (`type_properties.rs:159-171`): absent or all-false
  sentinel → `Unresolved`; `Str` is registered `is_drop:true` (`semantic_arena.rs:1211-1217`).

`[EXE]` All five witnesses (`Str` and `struct` typed drops) → `Unavailable`, e.g. `t2_str_decl`
(an ordinary `Init` drop) is *also* `Unavailable`, while `c2`/`c3`/`t3` (`REJECT`) show other
obligations can be `Failed`.

`[HYP]` **Leading hypothesis for the `Unavailable`:** the drop obligations never call `judge_drop`
because `need_drop` for the `drop_records` type returns `Unresolved` (evidence gap) rather than
`Drop`. If true, `OGA-DROP` emits `OGA-DROP-UNRESOLVED` and `OGA-DBLFREE` emits `DBLFREE-EVIDENCE`,
both `Unavailable`; R3 is never reached. Under this hypothesis the **`MaybeInit` shape is not the
cause of the halt** — a generic type-evidence gap is. `[OPEN]` This is **not proven**
(no CLI exposes `report.obligations`; see §7). It is load-bearing for sizing Options A and C, so it
is the first prerequisite to resolve.

---

## 3) Option A — runtime drop flags

**Definition.** Make the `Conditional` disposition real: allocate a boolean drop flag per
conditional local, maintain its lifecycle across the CFG, and lower a `MaybeInit` `Drop` to a
**guarded** drop that executes only where the flag says live.

### 3.1 Required MIR + code-generation invariants `[PROPOSED]`

- **A1 — flag declarations.** Every flag used by a `Drop` guard must be a declared MIR local with a
  boolean type in `mir.locals` (today `next_flag_id` is a synthetic id with no `LocalDecl`,
  `drop_elaboration.rs:155,410-419`). Undeclared synthetic ids (`cond_reg = next_flag_id+1000+local`,
  `:756`) must not appear in emitted MIR.
- **A2 — a real conditional-drop construct.** MIR must express "drop iff guard." The current
  `Conditional` arm emits a dead `Assign(cond_reg, flag)` with **no branch** (`:755-766`) — the drop
  stays unconditional. `Terminator::DropAndContinue` (`mir.rs:438`) exists but lowers to a
  no-op comment (`mir_to_ir.rs:6803-6809`), so it cannot guard a drop either. Required: either
  (a) block-split the drop site into `SwitchInt(flag)[true → drop-block, false → continue]` with
  the drop-block doing `DropAndContinue` (and **fix** the `DropAndContinue` codegen), or
  (b) a new `DropIf`-style construct with a codegen branch. Either is a backend-visible IR change.
- **A3 — per-point flag initialization.** Flags must be initialized at entry according to
  `point_states` (i.e. `init_states` per point), not the global `init_states` snapshot, and must be
  placed so they dominate every use. Today `insert_drop_flag_inits` (`:849-899`) uses the global
  `init_states` and prepends to `mir.blocks[0]`, which need not dominate all merge drops.
- **A4 — flag transitions.** On every whole-local `Assign` to the local → set flag true
  (reinitialize); on every whole-local **move** out → set `false`; on drop → clear (`false`) after
  the drop; on entering a merge, the flag is the join of the predecessors' flags (implemented by
  the blocks that set it). None of these transitions exist today (`[SRC]` no flag write on
  `Assign`/move; only the dead clear at `:766`).
- **A5 — immutability fix.** `elaborate_drops_in_mir(&self)` (`:728`) must gain `&mut` (or flags must
  be pre-allocated) to call `get_or_create_drop_flag`.

### 3.2 Behavior at joins: `Init` / `Uninit` / `MaybeInit` `[PROPOSED]`

| State at drop point | Required lowering |
|---|---|
| `Init` | unconditional `Drop` (unchanged; `Static`). |
| `Uninit` | prune (unchanged; `Dead`). |
| `MaybeInit` | **guarded** drop: flag is `true` exactly on the paths that assigned the value, `false` otherwise; the drop executes only when `true`. |

### 3.2b Interaction with moves, reinit, duplicate drops, temporaries `[PROPOSED]`

- **Move:** source flag cleared → a merge drop after a whole-local move is a guarded no-op (mirrors
  the current runtime `null_moved_place`). Must match `apply_rvalue_moves` exactly (whole-local
  `Use(Move)` and `StructConstruct`/`FieldAccess` operand moves).
- **Reinit:** a second `Assign` sets the flag `true` again; a drop between the move and the reinit
  must not free the stale value (today the null-store handles this at runtime; the flag must
  reproduce it).
- **Duplicate drops in one block:** the first drop clears the flag, so a second is a no-op
  (matches `OGA-DROP`'s double-drop rule, `:2701-2746`).
- **Compiler temporaries** (W4 `local4`): must be treated identically; flags are per-local, not
  per-user-variable.
- **Partial moves / `Open`:** `[OPEN]` per-point partial-move soundness is explicitly **not**
  claimed by S2 (`drop_elaboration.rs:74-79`); Option A's `Open` handling would remain the existing
  per-field global treatment unless separately specified — it is out of this contract's scope.

### 3.3 Cleanup / unwind paths (B3), terminator moves (B4) `[OPEN]`

- B3 (`Throw` cleanup blocks, `ast_to_mir.rs:1643`) and B4 (terminator-operand moves untracked by
  `nll`) are **excluded** from this contract. Option A does not claim unwind/terminator
  completeness. If a guarded drop is required on an unwind path, the flag transition there is
  **unspecified** by this contract and remains a hazard. Explicitly: **ownership safety stays
  unapproved for B3/B4 under Option A** until separate orders cover them.

### 3.4 How the gate obtains truthful drop evidence; Failed vs Unavailable

- `[HYP]` Today the gate likely gaps (`Unresolved` class) and never reaches `judge_drop`; R3 is the
  *only* existing rule that distinguishes a `MaybeInit` drop (`DBL_ST_UNINIT` in the joined set,
  `ownership_gate.rs:1310-1318`).
- `[PROPOSED]` If Option A makes the drop a genuine `SwitchInt`-guarded site, the gate's static
  model must be extended so that a drop reachable **only on the flag-true branch** is not judged
  `R3` (the value is initialized on every path that can reach it). Concretely: either the gate
  models the flag guard (path-sensitive to the guard), or the guarded drop is expressed as
  cleanup-block placement the state machine already tracks. Otherwise Option A would introduce a
  **false-positive `R3`/`Reject`** on newly-guarded drops.
- The gate must distinguish `Failed` (concrete: an *unguarded* drop of an uninitialized place) from
  `Unavailable` (record/class evidence missing). Option A does not by itself close the type-evidence
  gap of §2.4; that prerequisite applies to A as well.

### 3.5 Regression acceptance criteria (W1–W5 + negatives) `[PROPOSED]`

- **A-AC1:** For W1–W5, no `Instruction::Drop` remains at a point whose per-point state is
  `MaybeInit` **without** an accompanying guard (flag test + two successors). Verified on the
  post-elaboration MIR dump.
- **A-AC2:** W1–W5 gate verdict is **determinate** (`Failed` for any residual unguarded site, or
  `Satisfied` for guarded sites), never a bare generic `Unavailable`.
- **A-AC3 (negatives):** `t2` (ordinary `Init` drop) must not be newly `Reject`ed; `t1` (no drop)
  must remain `Accept`; `c10` (branch drop, merge prune) must keep its keep/prune behavior; `c2`/`c3`/`t3`
  must keep `Reject`.
- **A-AC4 (runtime, post-approval, requires LLVM):** under a sanitizing toolchain, W1–W5 must not
  free an uninitialized pointer, and each live value is freed exactly once on each path.

### 3.5 Risks / unsupported / conditions under which safety stays unapproved `[OPEN]`

High blast radius: new declared locals, a new/ repaired conditional-drop IR construct
(`DropAndContinue` codegen is a no-op today), full flag lifecycle, and **gate modeling changes**
(the gate is an approval authority — changes need explicit architectural sanction). B3/B4 and
partial moves remain unapproved. Risk of *false* `Reject` if the gate is not taught to see the
guard. **Option A is the only option that actually satisfies INV-P by changing the emitted MIR.**

---

## 4) Option B — entry zero-init on the AST carrier

**Definition.** Enable the existing S6 entry initialization (`mir_to_ir.rs:2454-2479`) for the AST
carrier, so every drop-eligible owned slot is zeroed (nulled) at function entry; the existing
null-guarded free then skips never-written slots.

### 4.1 Required MIR + codegen invariants `[PROPOSED]`

- **B1 — initialization completeness.** For every local and every owned sub-representation that
  `emit_field_drops`/`emit_pointer_drop` could free, `null_owned_value` must write `null`/
  falsy at entry. `[SRC]` `type_needs_null` (`:2958-2988`) and `null_owned_value` (`:3030-3274`)
  have matching arms (Str/Pointer/Array/Future/Region/Struct/enum/Optional/Result/Generic), so the
  helper is type-complete for the representations the dropper reaches.
- **B2 — value-guard soundness.** The realization is: *slot null ⇔ representation not live in this
  slot on this path*. This requires **both** (i) every consuming transition nulls the slot — true
  today for whole-local moves (`null_moved_place`) and for the drop itself (`:2723`, `:2948`) — and
  (ii) every initializing transition writes a non-null pointer (or leaves null for a legitimately
  null value, which at worst becomes a leak, not a free). `[OPEN]` Representations where a *live*
  value is legitimately stored as a null pointer (e.g. an empty string) would be *leaked*, not
  freed — acceptable for safety, not for memory.
- **B2b — the initialization must be no-op-preserving.** Entry stores execute on every path; they
  must not overwrite a parameter (the loop already starts at `mir.param_count`) or a value already
  live at entry.
- No MIR change: the `Drop` instruction stays in the MIR exactly as today.

### 4.2 Behavior for `Init` / `Uninit` / `MaybeInit` at joins `[PROPOSED]`

The MIR is unchanged (an unconditional `Drop` at the merge), but at runtime the slot's *value*
already encodes the state: `Init` slot holds the pointer (freed, then nulled), `Uninit`/never-written
slot is `null` (skipped). So the runtime effect of the drop at a join equals the per-point `Init`
condition **without** changing the emitted MIR.

### 4.2b Interaction with moves, reinit, duplicate drops, temporaries `[PROPOSED]`

- **Move:** `null_moved_place` nulls the source (`mir_to_ir.rs:3800`, `4232/4238`); a later merge
  drop skips. ✅
- **Reinit:** `x = new` overwrites a still-live pointer **without freeing** the old value — a
  **leak** (pre-existing; not a crash). Option B does not fix reinit leaks. `[OPEN]`
- **Duplicate drops:** the post-free null store makes the second drop a skip. ✅
- **Temporaries (W4):** handled uniformly; not a special case.

### 4.2b-ii Representational caveats `[SRC]`

- `[SRC]` A local whose `local_shahin_types` entry is absent but whose `local_type` contains `'*'`
  is handled by `null_moved_place`/`null_owned_value`'s fallback (`:3014-3024`), but the **entry**
  initializer at `:2461-2479` only fires when `local_shahin_types.get(&idx)` is `Some`. If any
  owned local lacks a resolved Shahin type, B1 is incomplete for it. This must be verified
  (`[OPEN]`).
- `[SRC]` `ShahinType::Enum` init writes a single `i64 0` at `[1]` (`:3078-3110`) rather than
  per-variant payload nulling; correctness for enums with owned payloads is **not** established.

### 4.3 Cleanup / unwind (B3), terminator moves (B4) `[OPEN]`

- Zero-init provides a value guard on **any** path (including cleanup), so a never-written slot is
  safe on unwind too — *provided* every cleanup drop goes through the null-checked lowering
  (`Drop(place)`), which `[SRC]` it does (`mir_to_ir.rs:2575-2605`). But B4 (terminator-operand
  moves not nulling the source, `nll` skips terminator last-use) means a value moved out **by a
  terminator operand** may leave a non-null stale slot → a subsequent drop could free it again
  (**double free**). `[OPEN]` Option B does **not** address B4; safety for terminator-moved values
  stays unapproved.

### 4.4 How the gate obtains truthful drop evidence; Failed vs Unavailable `[SRC]`

**Option B does not change the gate's evidence at all.** The emitted MIR still has an
unconditional `Drop` at a `MaybeInit` point; `OGA-DBLFREE`'s R3 detector still sees `DBL_ST_UNINIT`
in the join and would still fire (`:1310-1318`) **if** the class resolved to `Drop`. So:
- `[SRC]` Since the gate hard-halts on `Unavailable` (`main.rs:2405`) and no witness is `Accept`,
  **Option B's runtime fix is unreachable in the current pipeline** — W1–W5 still exit 2 before
  codegen. Option B does not enable the programs; it only changes codegen that is not reached.
- If the type-evidence gap (`[HYP]`) is separately closed, the gate would then see the *unconditional*
  drop and fire R3 → `Reject`. Option B does **not** turn that into `Satisfied`; it changes only
  runtime codegen, which the gate does not consult.
- `[PROPOSED]` Therefore, to accept a B-remediated program, the gate would need to be told that the
  AST carrier's null protocol makes the drop safe — i.e. **new gate evidence for a codegen
  convention**, which `[SRC]` the DBLFREE contract explicitly prohibits ("the Gate NEVER consults
  the runtime lowering", `:2860-2863`). This is a direct conflict and must be ruled on by
  architecture.

### 4.5 Acceptance criteria (W1–W5 + negatives) `[PROPOSED]`

- **B-AC1:** The AST carrier emits entry null-stores for every drop-eligible owned local/sub-slot
  (inspect the LLVM IR entry block; requires LLVM, post-approval).
- **B-AC2 (runtime, requires LLVM):** W1–W5 free no uninitialized pointer; each live value freed at
  most once.
- **B-AC3:** `t1`/`t2`/`c10` emit byte-identical **semantics** (extra null stores allowed) and the
  negative controls keep their keep/prune behavior.
- **B-AC4:** No new `Reject` is introduced for any negative control.
- **B-AC5 (gate):** `[OPEN]` a determinate gate verdict is **not** achieved by B alone; B-AC5 is
  therefore deferred to a combined B + evidence fix.

### 4.6 Risks / unsupported / conditions unapproved `[OPEN]`

- Does **not** satisfy INV-P (the MIR still has an unguarded `MaybeInit` drop); it is a
  **runtime containment**, not a producer fix.
- Unreachable under the current hard-halting gate unless the gate is separately satisfied.
- Relies on a codegen **value convention**, which the DBLFREE contract forbids the gate from
  consulting — so it cannot make the gate `Accept` without a policy change.
- Possible leaks on reinit; enums' owned payloads unverified; B4 double-free risk untouched.
- Broad codegen change to **every** AST program (the S6 comment deliberately kept the AST carrier
  byte-identical: `mir_to_ir.rs:2457-2459`).

---

## 5) Option C — reject unsupported uncertainty (fail closed)

**Definition.** Where the pipeline cannot prove that an unconditional `Drop` is valid, it must
**not accept** the program. Concretely: the gate must return a determinate `Failed` (Reject) for a
`Drop` at a point the CFG proves is uninitialized on some path, rather than relying on a generic
`Unavailable`.

### 5.1 Required MIR + codegen invariants `[PROPOSED]`

- **C1 — no MIR/codegen change.** Option C changes only gate evidence/verdict logic; the emitted
  MIR and codegen are untouched (INV-P is **not** restored; the pipeline instead refuses the
  program).
- **C2 — determinate drop evidence.** The gate must actually reach `judge_drop` for a
  `MaybeInit` drop and return `Failed` via the existing R3 rule (`ownership_gate.rs:1310-1318`).
  `[HYP]` This requires closing the class-evidence gap (§2.4): ensure `need_drop` resolves the
  `drop_records` type to `Drop` for AST-carrier drops (or, if the class already resolves, fix
  whatever currently forces `Unavailable`).
- **C3 — no generic halo.** `Failed` must be justified by drop counter-evidence (R3), not by the
  generic `Unavailable` cap. Programs with only *provably valid* drops (all-`Init`) must reach
  `Satisfied` for the drop obligations.

### 5.2 Behavior for Init/Uninit/MaybeInit at joins `[SRC]`

The existing DBLFREE model already yields the right per-shape outcome *if reached*:

- `Init` (join = `{INIT}`): no R1/R2/R3 → `Ok` → `Satisfied`.
- `Uninit` (join = `{UNINIT}`): `own.contains(DBL_ST_UNINIT)` → R3 → `Failed`.
- `MaybeInit` (join = `{INIT, UNINIT}`): R3 → `Failed` (the model treats "some structurally
  reachable path is uninitialized" as counter-evidence; `:1053-1054`).

So Option C is **closer to already-existing behavior than it appears** — the rule exists; only the
evidence plumbing and determinacy are missing.

### 5.3 Moves / reinit / duplicate drops / temporaries `[SRC]`

Handled by the same state machine (R1/R2/R3). `[OPEN]` Partial moves are `Unavailable`
(ambiguous reinit doctrine `:1266-1296`); C would Reject double-drops/ drops-after-move (R2) and
never-initialized drops (R3). Compiler temporaries flow through identically.

### 5.4 Cleanup / unwind (B3), terminator moves (B4) `[OPEN]`

`[SRC]` The DBLFREE machine runs over the shipping `MirCfg` (`MirCfg::build`, `:1408`); cleanup
blocks are reachable blocks, so R3 would apply on unwind paths too — but the *producer* B3 drops
may be malformed/absent, and B4 terminator moves are unmodeled (`:1560-1570` only pays a Call
destination). C does not claim B3/B4 correctness; those remain unapproved.

### 5.5 How the gate obtains truthful drop evidence; Failed vs Unavailable `[PROPOSED]`

- **C's core requirement:** the gate must distinguish, per drop site, (i) `need_drop` class
  resolves to `Drop`, (ii) the place's joined state, and (iii) whether the drop is guarded. If
  (i) fails, the verdict is a real evidence gap; C must either close (i) or treat an unresolved
  class on a *drop-eligible* place as a **hard failure**, not `Unavailable` — **a policy decision**
  requiring explicit approval (`[OPEN]`).
- `Failed` = a concrete uninitialized/duplicate/unproven-valid drop; `Unavailable` = the authority
  genuinely lacks the type class. C's proposal: prefer `Failed` when the drop is *emitted* and its
  place is statically uninitialized on some path, regardless of class ambiguity — because the
  emitter asserting a drop already commits to a destructible type.

### 5.6 Acceptance criteria (W1–W5 + negatives) `[PROPOSED]`

- **C-AC1:** W1–W5 → `Failed` (Reject, exit 1) with an `OGA-DBLFREE-R3` diagnostic naming the drop
  site, **not** a bare `Unavailable`.
- **C-AC2 (the discriminator):** `t2_str_decl` (unconditional `Init` drop) → drop obligations
  `Satisfied` (**not** Reject). This proves C distinguishes the **shape**, not merely "has a drop."
- **C-AC3:** `t1` → `Accept`; `c10` → unchanged; `c2`/`c3`/`t3` → `Reject` unchanged.
- **C-AC4:** No program with a `Drop` at a per-point `MaybeInit` point returns `Accept`.
- **C-AC5:** The overall verdict for W1–W5 identifies a drop obligation as the cause (observable
  via the per-obligation report — prerequisite P0, §7).

### 5.7 Risks / unsupported / conditions unapproved `[OPEN]`

- **Usability:** C rejects *every* AST program with a conditionally-initialized drop (a large
  class). This is a deliberate safety-over-compilation posture and needs architectural sign-off.
- **Does not satisfy INV-P** — the producer still emits the unguarded drop; the defect is only
  contained by the gate.
- **Bypass surfaces:** the gate is reached only on the default path; `--arena` returns first
  (`main.rs:1283`), and other entry points (`ownership_pass.rs`, `lsp/lint.rs`,
  `ownership_guard.rs`) must be audited for the same hard-halt. `[SRC]` the CLI gate has **no**
  `--force` bypass (`main.rs:2402-2406`), but `pipeline_decision` + `--force` (`:1031-1040`)
  exists as a mechanism and is used in tests (`:4100-4114`); any future wiring that consults it
  would demote `Unavailable` to `ContinueForce`.
- **Depends on P0:** if the `[HYP]` is wrong, C's requirements are mis-sized.

---

## 6) Comparative analysis and recommendation

### 6.1 Truth table against the two invariants

| Option | Satisfies INV-P (producer)? | Achieves INV-G (determinate gate)? | MIR/codegen change | Gate change | Reachable today? | Blast radius |
|---|---|---|---|---|---|---|
| **A** runtime flags | **Yes** (guards the emitted drop) | Yes, if the gate is taught to see the guard | Large (new IR construct, flag decls, lifecycle) | Required (guard modeling) | Yes | High |
| **B** entry zero-init | **No** (MIR drop still unguarded) | **No** (gate never consults the runtime convention) | Medium (entry stores for all AST programs) | Would be required (forbidden input) | **No** (gate halts first) | Medium |
| **C** fail closed | **No** (producer unchanged) | **Yes, if evidence is made determinate** | None | Yes (evidence/verdict determinacy) | Yes (already halts) | Low–Medium |

### 6.2 Recommendation

**Recommend Option C — reject unsupported uncertainty — as the immediate remediation,**
implemented as *completing the gate's drop evidence so the existing `OGA-DBLFREE` R3 rule returns a
determinate `Failed` for an unguarded `Drop` whose joined state contains `Uninit`*, with two
binding caveats:

1. **Prerequisite P0 (§7) is mandatory before sizing C.** The identity of the current
   `Unavailable` obligation is unproven (`[HYP]`). If P0 shows the drop evidence already resolves
   but the gate returns `Satisfied`/`Accept` for a `MaybeInit` drop, that is a **gate defect**
   within C's scope (fix the R3 rule binding) — still C, but a policy change needing sign-off. If
   P0 shows the halt is caused by an obligation *unrelated* to drops, resolve that separately and
   re-measure. If P0 shows the emitter's unguarded drop **cannot** be made to produce a determinate
   verdict without changing the emitted MIR, then **Option A becomes required**.
2. **C is a containment, not a producer fix.** INV-P remains violated. Architecture must accept
   that the offending programs are **rejected** (not compiled) until Option A lands.

**Why not Option B as the remedy:** B does not satisfy INV-P, is **unreachable** in the current
pipeline (the hard-halting gate precedes codegen; no witness is `Accept`), and would make the gate
`Accept` only by consulting a codegen value convention that the DBLFREE contract **explicitly
forbids** (`ownership_gate.rs:2860-2863`). Per the order, B is not presumed sound merely because it
would eliminate the crash mechanism. *Option B may still be adopted later as defense-in-depth
alongside A*, but it is not the remediation.

**Option A remains the durable producer-side fix.** If architecture decides the pipeline must
*accept* conditional-drop programs (compilation usability) rather than reject them, or if P0 shows
the gate cannot be made determinate without MIR change, implement A (bounded to whole-local
representations, per §3.3/§3.5). The two are not mutually exclusive: C can hold the line while A is
developed; once A guards the emitted drop, C's Reject rule naturally stops firing on those sites.

**Do not** adopt any option that makes the hazard disappear by weakening the gate, the
specification, or the acceptance tests.

### 6.3 What is a proven defect vs a potential hazard (per the order)

- **Proven defect (producer):** the shipping AST pipeline **emits unguarded `Drop`s at `MaybeInit`
  points** (`[EXE]`/`[SRC]`, V6, W1–W5), driven by path-insensitive `moved_locals` and a
  per-point elaborator that cannot guard. This violates INV-P.
- **Potential hazard (runtime):** the emitted drop *would* free an uninitialized/garbage slot on
  the `Uninit` path (`[SRC]` no entry zero-init; value-based null check). It is **not observed** at
  runtime because the gate halts before codegen.
- **Unresolved (gate link):** whether the gate can be made to `Reject` the shape (`U2`), and which
  obligation currently produces `Unavailable`.

---

## 7) Smallest additional evidence needed (prerequisites)

1. **P0 — expose the gate's per-obligation report.** `[SRC]` the gate computes
   `report.obligations` (`GateReport`, `:453`, `:3290`) and `main.rs:2402-2406` discards everything
   but `report.verdict`; no CLI flag prints the obligations or diagnostics. The minimal read-only
   step is a flag (or a temporary, owner-approved instrumentation) that prints, for W1–W5 and `t2`,
   the status+reason of `OGA-DROP`/`OGA-DBLFREE` and the `OGA-DROP-*` / `DBLFREE-*` diagnostics.
   This alone decides whether the `[HYP]` holds and sizes Options A/C. **This is the single most
   valuable next step.**
2. **P1 — export `state_at` / `point_states` and the `drop_records`/`move_records`.** No CLI
   exposes them (`MirFunction::to_json` emits only `name/entry/param_count/locals/blocks`; report
   §5). A read-only `--dump-records` would replace `[REC]`/inferred evidence with observed data and
   let the acceptance criteria be measured directly.
3. **P1b — a pre-elaboration MIR dump.** Elaboration runs inside `generate_mir_from_program`
   (`ast_to_mir.rs:587`), before the pass manager, so `--dump-before` cannot show its input.

All three are prerequisites to *measuring* the acceptance criteria; none is addable under the
current read-only authorization.

---

## 8) Conclusions — Verified / Refuted / Unresolved

### 8.1 Verified `[SRC]`

| # | Claim |
|---|---|
| V1 | The default carrier is the AST carrier; `--arena` returns before the gate/codegen (`main.rs:785,1283,2115,2400-2412`). |
| V2 | The elaborator classifies per-point (`drop_style_at`, `drop_elaboration.rs:197-219`) and maps `MaybeInit→Conditional`; the `Conditional` arm emits the drop unconditionally because `drop_flags` is never populated (`:755-769`; `get_or_create_drop_flag` `:410` has zero production callers). |
| V3 | The AST carrier has no entry zero-init; `StorageLive`/`StorageDead` are no-ops (`mir_to_ir.rs:2461-2479,2553-2567`). |
| V4 | The codegen drop protocol null-checks the *value* and nulls after free (`mir_to_ir.rs:2667-2729,2864-2954`); moves null their source (`:2992-3026,3800,4232/4238`). |
| V5 | `Terminator::DropAndContinue` lowers to a comment only — no drop, no branch (`mir_to_ir.rs:6803-6809`). |
| V6 | The gate returns `Unavailable` when a drop class is unresolved and `Failed` (R3) when a drop reaches a place whose joined state contains `DBL_ST_UNINIT` (`ownership_gate.rs:1230-1338,1502-1555`). |
| V7 | The gate is built with `sema_arena.type_prop_map` (`main.rs:2389-2390`), where `Str` is `is_drop:true` (`semantic_arena.rs:1211`); `need_drop` is tri-state presence-aware (`type_properties.rs:159-171`). |
| V8 | The CLI gate ignores `--force` and hard-halts (`main.rs:2402-2406`); `pipeline_decision`/`ContinueForce` exists but is test-only today (`ownership_gate.rs:1031-1040`). |

### 8.2 Refuted

| # | Claim | Why |
|---|---|---|
| R1 | "Completing the existing flag scaffolding is a small change." | The `Conditional` arm's flag path is inert (no branch) and `cond_reg`/flag ids are undeclared synthetic locals (`drop_elaboration.rs:155,410-419,755-766`); `DropAndContinue` codegen is a no-op. A real conditional-drop IR construct is required. |
| R2 | "Entry zero-init (B) alone resolves B1." | It neither restores INV-P (the MIR drop stays unguarded) nor achieves INV-G (the gate never consults the runtime null convention), and it is unreachable while the gate halts. |
| R3 | "The gate already safely rejects the shape." | Observed verdict is `Unavailable` (generic) for all witnesses; the same generic gap affects `t2` (an ordinary `Init` drop). Determinacy is not established. |

### 8.3 Unresolved `[OPEN]`

| # | Claim | Why |
|---|---|---|
| U2 | Which obligation produces `Unavailable` for W1–W5, and whether R3 can be reached | Not CLI-observable; needs P0. |
| U-a | Whether Option C's evidence fix is a pure evidence-plumbing change or a policy change | Depends on U2. |
| U-b | Whether B1's entry-initializer covers every owned local (enums, unresolved Shahin types) | Needs P1 / a build. |
| U-c | B3 (unwind) and B4 (terminator moves) safety under any option | Out of scope; explicitly unapproved. |

---

## 9) Exclusions, and remaining uncertainty

- No source/test/spec/gate edits; no build; no LLVM run; no instrumentation/tests added to the repo;
  no staging/commits. The only repository artifact added by this contract is this file. B2, B3, B4
  are untouched.
- The recommendation is **conditional on prerequisite P0**. Until the gate's drop obligation is
  observable, the exact remediation boundary between C and A cannot be certified.
- Even after the recommended remediation, **ownership safety remains unapproved** for: B3 unwind
  drops, B4 terminator-operand moves, partial-move (`Open`) per-point soundness, the `--arena`
  carrier, and any entry point other than the default CLI gate path.
- The exe is stale w.r.t. `drop_elaboration.rs` (S2/S3, uncommitted); its gate behavior equals the
  working tree (test-only diff), and its keep/prune behavior already matches `drop_style_at`. The
  `[EXE]` witnesses are therefore valid; `state_at` remains reconstructed.
- **STOP.** This contract awaits explicit architectural approval before any implementation.
