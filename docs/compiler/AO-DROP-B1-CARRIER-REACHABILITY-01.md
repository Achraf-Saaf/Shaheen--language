# AO-DROP-B1-CARRIER-REACHABILITY-01

**Audit ID:** AO-DROP-B1-CARRIER-REACHABILITY-01
**Subject:** B1 — can the *shipping* pipeline produce an unguarded `Drop` at a
`MaybeInit` whole-local point, and is the code-generation null check valid for
every relevant carrier?
**Authority:** Architecture owner
**Status:** READ-ONLY EVIDENCE INVESTIGATION (implementation NOT authorized)
**Reviewer:** Big Pickle (AI Auditor, READ-ONLY)
**Date:** Tue Oct 13 2026
**Repo toplevel:** `A:/wtd` • **CWD:** `A:/wtd/wtd` • **Branch:** `milestone/i9.3`
**HEAD measured this review:** `df1efa21163294ed85ada81906b8ae34d5020691`

---

## 0) Scope, policy, and what was / was not done

Policy: read-only. No source/test/spec/gate change; no probe or instrumentation
implementation; no build; no test execution; no LLVM end-to-end; no staging,
commits, reset, clean, restore, or stash; no change to B2/B3/B4. The only file
created by this investigation is this report.

Performed (all non-mutating):

- File reads and `grep` of `src/main.rs`, `src/ast_to_mir.rs`,
  `src/nll.rs`, `src/drop_elaboration.rs`, `src/move_tracking.rs`,
  `src/mir_to_ir.rs`, `src/arena_to_mir.rs`, `src/ownership_gate.rs`,
  `src/parser.rs`, `src/normalizer.rs`, `src/semantic/mod.rs`.
- Read-only git: `rev-parse HEAD`, `rev-parse --abbrev-ref HEAD`,
  `status --porcelain`, `log --oneline`, `diff --stat`, `show HEAD:<file>`.

### 0.1 Provenance note (repository state has advanced since the closure review)

The earlier closure review recorded HEAD `7642a68` with a large uncommitted
working tree. This review measures a **different** state:

- HEAD is now `df1efa2` ("ownership_gate: wire Path B move-carrier into
  real_main; drop-schedule fix (StorageDead is not a move)").
- `git status --porcelain` is **4 entries**, not 217:

  | Entry | Path |
  |---|---|
  | ` M` | `wtd/src/drop_elaboration.rs` |
  | ` M` | `wtd/src/ownership_gate.rs` |
  | `??` | `wtd/docs/compiler/AO-DROP-SCHEDULE-FIX-01-CLOSURE-REPORT.md` |
  | `??` | `wtd/docs/compiler/AO-DROP-SCHEDULE-FIX-01-CLOSURE-REVIEW.md` |

- `git show HEAD:wtd/src/move_tracking.rs` confirms **S1 is committed** in
  `df1efa2` (the `StorageDead` arm carries the `AO-DROP-SCHEDULE-FIX-01 (S1)`
  comment and leaves `is_moved` untouched).
- The S2/S3 per-point dataflow (`drop_style_at`, `compute_point_states`) in
  `drop_elaboration.rs` and the `ownership_gate.rs` test flip are **working-tree
  modifications** (`git diff --stat`: `drop_elaboration.rs 431`, `ownership_gate.rs 36`).

All conclusions below describe the **working tree** (S1 committed + S2/S3
uncommitted), which is the code that would ship if the working tree is built.

---

## 0.2) Claims under test

1. The actual production carrier and the conditions that select it.
2. Whether AST-produced MIR can reach a `Drop` with `MaybeInit` whole-local state.
3. The initialization guarantees for owned local storage on each reachable carrier.
4. Whether code generation can execute `Drop` against indeterminate storage.
5. Whether the ownership gate observes sufficient, correctly anchored records to
   reject unsafe cases.

---

## 1) Carrier selection trace — **VERIFIED**

### 1.1 Selection

| Site | Evidence |
|---|---|
| `src/main.rs:785` | `let use_arena = raw_args.iter().any(|a| a == "--arena");` |
| `src/main.rs:1283` | `if use_arena {` — Arena AST → MIR → codegen branch |
| `src/main.rs:1996` | `return;` and `:1998` `}` — the Arena branch **returns before** the gate/codegen section |
| `src/main.rs:2115` | `generate_mir_from_program(...)` — the legacy AST → MIR producer |
| `src/main.rs:2400` | `let gate = OwnershipForward::new(input);` |
| `src/main.rs:2401` | `let report = gate.evaluate(&mir_functions);` |
| `src/main.rs:2412` | `let mir_ir = generate_ir_from_mir(...)` |

There is no third carrier. The default invocation (no `--arena`) never enters the
`if use_arena` block, falls through to the legacy section at `~2000+`, runs
`generate_mir_from_program`, then the ownership gate, then `generate_ir_from_mir`.

### 1.2 Call chain (shipping default)

```
main()
  └─ analyze_with_arena                      (semantic)
  └─ sema_arena.materialize_move_facts_ast   (main.rs:2113)
  └─ generate_mir_from_program               (main.rs:2115 → ast_to_mir.rs:6726)
       └─ AstToMir::generate_mir
            ├─ nll::insert_automatic_drops            (ast_to_mir.rs:584)
            ├─ drop_elaboration::elaborate_drops      (ast_to_mir.rs:587)
            │    ├─ collect_init_states               (drop_elaboration.rs:587)
            │    ├─ compute_point_states              (drop_elaboration.rs:324)
            │    ├─ elaborate_drops_in_mir            (drop_elaboration.rs:728)
            │    └─ insert_drop_flag_inits            (drop_elaboration.rs:849)
            └─ drop_records snapshot                  (ast_to_mir.rs:595-616)
  └─ OwnershipForward::evaluate              (main.rs:2401)
  └─ generate_ir_from_mir                    (main.rs:2412)
```

### 1.3 Conclusion

**The shipping carrier is the legacy AST carrier** (`generate_mir_from_program`).
`--arena` is opt-in and, in the current tree, `return`s at `main.rs:1996` before
the legacy ownership gate and legacy codegen. All B1 reasoning about "shipping"
therefore applies to the AST carrier.

---

## 2) Initialization guarantees per carrier

### 2.1 `typed_locals_count` is set only by the Arena carrier — **VERIFIED**

`grep typed_locals_count src/*.rs`:

- `src/arena_to_mir.rs:916` → `mir.typed_locals_count += 1;` inside
  `fresh_local_typed` — the **only** producer that can make it non-zero.
- `src/mir.rs:713` → default `0` in `MirFunction::new`.
- `src/alias_analysis.rs:137,184`, `src/mir_canonicalize.rs:599`,
  `src/mir_cfg.rs:374`, `src/ownership_gate.rs:6106` → test/hand fixtures set `0`.
- `src/mir_to_ir.rs:2458` documents the same invariant.

`generate_mir_from_program` (`ast_to_mir.rs:6726-6746`) constructs an `AstToMir`
and never touches `typed_locals_count`. Therefore **AST-carrier MIR has
`typed_locals_count == 0`**.

### 2.2 Entry zero-init is emitted only for `typed_locals_count > 0` — **VERIFIED**

`src/mir_to_ir.rs:2454-2479`:

```text
// S6 (AO-SH-OWNSEC-S6): the Arena carrier zero-initialises every
// drop-eligible local slot at function entry so the null-checked
// scope-exit drop sweep can never free an as-yet-unwritten slot
// (branch-conditional and other uninitialised paths). Gated on the
// Arena carrier (`typed_locals_count` is set only by `ArenaToMir`),
// so the legacy AST carrier's codegen is byte-identical.
if mir.typed_locals_count > 0 {
    for idx in mir.param_count..mir.locals.len() {
        if self.type_needs_null(&shahin_ty) { self.null_owned_value(...); }
    }
}
```

- Arena carrier (`typed_locals_count > 0`): every non-param drop-eligible slot is
  set to `null` at entry.
- **AST carrier (`typed_locals_count == 0`): the prologue is compiled out; the
  `alloca` is never initialized at entry.**

`Instruction::StorageLive` emits **no** IR (`src/mir_to_ir.rs:2553`), so nothing
else nulls the slot between `alloca` and the first `Assign`.

### 2.3 `drop_elaboration` (the `Conditional` machinery) is integrated **only** in the AST carrier — **VERIFIED**

`grep elaborate_drops|drop_elaboration:: src/*.rs`:

- `src/ast_to_mir.rs:587` (main functions) and `:649` (closures) — **AST carrier**.
- `src/borrow_check.rs:890` — unified borrow checker (legacy/AST).
- **No `arena_to_mir.rs` call site.** `SH-OWNSEC-S6-CLOSURE-EVIDENCE-03.md:134`
  confirms: "`elaborate_drops` was **not** integrated … the Conditional machinery
  is dead on the main path."

### 2.4 Cross-carrier safety mismatch — **VERIFIED** (this is the core of B1)

| Property | Arena carrier (`--arena`) | AST carrier (shipping default) |
|---|---|---|
| Entry zero-init of owned slots | **yes** (`typed_locals_count > 0`) | **no** (`typed_locals_count == 0`) |
| `drop_elaboration` / `Conditional` drops | **not run** | **run** (`ast_to_mir.rs:587`) |
| Null-checked free in codegen | yes | yes |

The only entry zero-init guard in the tree protects the carrier that does **not**
run the `Conditional` machinery; the carrier that runs it has the guard compiled
out. The two protections never coincide.

---

## 3) `Conditional` drops are emitted **unconditionally** in production — **VERIFIED**

`src/drop_elaboration.rs:753-770`:

```rust
DropStyle::Conditional => {
    if let Some(&flag_id) = self.drop_flags.get(&local) {
        ... guarded ...
    } else {
        new_instructions.push(instr.clone());   // <-- unconditional Drop
    }
}
```

- `drop_flags` / `field_drop_flags` are populated only by
  `get_or_create_drop_flag` (`:410`) and `get_or_create_field_drop_flag` (`:427`).
- `grep get_or_create_drop_flag|get_or_create_field_drop_flag|needs_drop_flag src/*.rs`
  finds the two definitions and two **test** uses (`drop_elaboration.rs:950,997`).
  **Zero production callers.**
- `elaborate_function` (`:569-584`) never calls them; `collect_init_states`
  populates `needs_flag` but never creates a flag; `insert_drop_flag_inits`
  (`:849`) iterates the empty `drop_flags` and is a no-op.

Therefore, in the shipping AST carrier, **every `Conditional` drop is emitted as
an unconditional `Instruction::Drop`** (`drop_elaboration.rs:768`). This matches
the closure review's finding (zero flag getters ⇒ empty maps).

Note (steelman): the empty-map fact is **not** an argument of safety. It is
precisely the mechanism by which a `MaybeInit` drop becomes unconditional.

---

## 4) Code generation executes `Drop` against whatever the slot holds — **VERIFIED**

`src/mir_to_ir.rs:2575-2605` (`Instruction::Drop`) → `emit_field_drops`
(`:2593`) → for `Str`/`Pointer`/`Array`/`Future`/`Region` (`:2635-2728`):

```text
%gep  = getelementptr ...
%load = load <T>, <T>* %gep          ; reads the slot (possibly never written)
%p    = ...bitcast... to i8*
%n    = icmp eq i8* %p, null
       br i1 %n, label %fdrop_skip, label %fdrop_free
fdrop_free:
       call void @shahin_free(i8* %p)
       br label %fdrop_skip
fdrop_skip:
       store <T> null, <T>* %gep
```

(`emit_pointer_drop` at `:2864-2942` is the pointer-typed sibling with the same
`icmp eq ... null` guard.)

- The guard is sound **iff** the slot is `null` (entry-zero-init, or previously
  freed/moved) or holds a valid owned pointer.
- On the **shipping AST carrier** neither is guaranteed for a never-written slot:
  the prologue is off (`§2.2`) and `StorageLive` is a no-op (`:2553`). An
  uninitialized `alloca` can hold an arbitrary non-null bit pattern, and the
  guard would then pass and call `shahin_free` on indeterminate storage.
- `null_moved_place` (`:2992-3034`) nulls a slot on an ownership *move*; that
  covers moved-out slots only, not never-written slots.

**Conclusion (capability): verified.** On the shipping carrier, an unconditional
`Drop` on a never-written owned slot can free indeterminate storage. This is a
mechanism-level unsoundness, independent of whether the producer actually emits
such a drop.

---

## 5) Can AST-produced MIR actually reach a `Drop` at `MaybeInit`? — **UNRESOLVED**

### 5.1 The dataflow that defines the question — **VERIFIED**

`compute_point_states` (`drop_elaboration.rs:324-384`) is a forward CFG worklist
over `mir.build_cfg()`; `entry_state` (`:227-238`) sets parameters `Init` and all
non-parameter locals `Uninit`; `transfer_instr` (`:241-260`) sets `Init` on
`Assign`, `Uninit` on a moved source and on `Drop`, and leaves `StorageLive/Dead`
unchanged; block-in is the pointwise `join_point_state`. `drop_style_at`
(`:197-211`) maps `Init→Static`, `Uninit→Dead` (**drops the instruction**),
`MaybeInit→Conditional`. With no drop flags (`§3`), `Conditional` emits the drop
unconditionally.

So a **`MaybeInit` drop** requires a `Drop(local)` at a point where one incoming
path initialized the local and another left it `Uninit`, and the local's MIR type
`needs_drop`s.

### 5.2 Producer-side structural analysis (why a witness is hard to construct)

`needs_drop` (`ast_to_mir.rs:6594-6619`) is true only for `Str`, `Array`,
drop-bearing `Struct`/`Enum`/`Optional`/`Generic` — i.e. it ultimately depends on
the **MIR local's type**, which is fixed at lowering time.

1. **Declaration with initializer** (`lower_variable`, `ast_to_mir.rs:2016`):
   the local is assigned unconditionally at its declaration statement and is
   therefore `Init` on every path that reaches a later drop.
2. **Declaration without initializer**: `lower_variable` infers the type from the
   initializer **else defaults to `Number`** (`ast_to_mir.rs:2025-2027`); it does
   not consult `var.var_type`. A `Number` local is `needs_drop == false`, so no
   `Drop` is ever scheduled for a declaration-without-initializer.
2b. Parser/normalizer accept annotated-no-init (`parser.rs:694-713`,
   `normalizer.rs:183-190`), and semantic analysis accepts it
   (`semantic/mod.rs:4266-4273`), but the AST → MIR type default (`Number`) makes
   it drop-inert.
2. **Conditional move**: when a move is lowered, the source local is inserted
   into the **global, path-insensitive** `moved_locals` set
   (`ast_to_mir.rs:1977,1987-1988`; no save/restore around `if`/branches — the
   only snapshots are for closures at `:3484/:3659`). `drop_all_active_locals`
   (`:6630-6632`) filters `!self.moved_locals.contains(&local_id)`, so the drop is
   censored **globally**. The schedule therefore *leaks* a conditionally-moved
   value rather than dropping it on an uninitialized path.
2. **Reassignment after a move** removes the local from `moved_locals`
   (`:4130, 5068, 5166, …`) and emits an `Assign`, which sets the point state back
   to `Init` on that path.
3. **Scope-exit sweep** (`lower_block_statement`, `ast_to_mir.rs:1861-1890`) drops
   every block-declared local at block end, so a locally-declared owned local is
   `Uninit` before any downstream merge.
4. **`drop_all_active_locals`** at return/cleanup (`:916, 1036, 1168, 1643, 1810,
   4222`, `:6623-6669`) drops all `needs_drop` locals `0..next_local_id` not in the
   global `moved_locals`. On a path that already dropped a block-scoped local, the
   state is `Uninit` → `Dead` (pruned); on a path that assigned it, `Init`.

Static inspection **did not yield a witness** of a `Drop` whose point state is
`MaybeInit`. The two obvious candidates are structurally suppressed by (1) the
`Number` default for initializer-less declarations and (2) the global
`moved_locals` censor for conditionally-moved locals.

### 5.3 Counter-consideration (why the negative is not proven)

- The S6 authors' own rationale for the Arena entry zero-init explicitly names
  **"branch-conditional and other uninitialised paths"** at the scope-exit drop
  sweep (`mir_to_ir.rs:2454-2459`). That is a first-party statement that
  uninitialised-path drops are a *recognized class* — mitigated on the Arena
  carrier by zero-init, and **not** mitigated on the shipping AST carrier.
- The producer has several bookkeeping knobs that static inspection cannot fully
  enumerate/prove: the global `moved_locals` set is mutated in lowering order
  across branches (`ast_to_mir.rs:4130,5068,5166,5210,5964,6128`), the
  `block_was_terminated` scope-sweep rule (`:1865`), `nll::insert_automatic_drops`
  (`nll.rs:1411-1460`, including its "no last use → drop at the first returning
  block" branch), the try/cleanup sweeps (`:1643,1810,3206`), and destructuring
  drops (`:5156,5179`). A witness could in principle arise from any of these.
- No existing artifact demonstrates the shipping producer emitting a `MaybeInit`
  drop. The R3 evidence is **hand-built**: `build_branch_init_join_fn`
  (`ownership_gate.rs:5942-5991`) constructs the diamond by hand, and
  `dblfree_drop_of_possibly_uninitialized_place_at_join_is_r3` (`:6029`) sets
  `f.drop_records` by hand.

### 5.4 Verdict

- "The shipping pipeline **can** produce an unguarded `Drop` at a `MaybeInit`
  point" → **UNRESOLVED** (no witness; no non-reachability proof).
- "The shipping AST carrier **lacks the guard** that would make an unguarded
  `Drop` safe" → **VERIFIED** (`§2.2`, `§3`, `§4`).
- The hazard is therefore a **verified mechanism** with **unresolved
  reachability**.

### 5.4.1 Smallest additional evidence that would resolve it

A read-only producer probe (no source/test edits to the repo; run externally):

1. Drive `path_b_drive`-equivalent wiring (`parse → normalize → analyze_with_arena
   → materialize_move_facts_ast → generate_mir_from_program`) on a small corpus of
   branch + drop programs, including at minimum:
   - `متغير س = "..."` then a conditional move/branch;
   - a drop-needing declaration inside `اذا`/`والا`, with and without `ارجع`;
   - a `طالما` loop body with a move + reinit;
   - a `جرب`/cleanup (unwind) case.
2. For every emitted `Instruction::Drop` at `Location{block, statement}`,
   evaluate `DropElaboration::state_at(loc, local)` and assert whether any point is
   `MaybeInit`.
2b. Run `OwnershipForward::evaluate` on the produced MIR and record the verdict
   and the `OGA_DROP`/`OGA_DBLFREE` statuses.

If the probe finds **no** `MaybeInit` drop, C9 is refuted and B1 closes as a
non-reachable capability. If it finds one **and** the gate `Accept`s, B1 is a
confirmed defect (`§6` explains why the gate should instead Reject).

---

## 6) Does the ownership gate observe enough to reject? — **PARTIALLY VERIFIED**

### 6.1 Gate wiring and inputs

- Shipping wiring is `main.rs:2389-2406`: `OwnershipInput` built from
  `sema_arena` (`type_props`, symbol strings, `node_type_ids`, canonical borrow
  and move tables, `materialized` flag), then `OwnershipForward::new(input)
  .evaluate(&mir_functions)`.
- `path_b_drive` (`ownership_gate.rs:7163-7222`) reproduces this wiring exactly
  (`ast_to_mir::generate_mir_from_program` at `:7186`) — so the gate tests judge
  the same shipping MIR/carrier as `main.rs`.
- `drop_records` are snapshotted **after** drop elaboration, from the real
  instructions (`ast_to_mir.rs:595-616`, `fact: None`, `terminal: false`).
  Therefore the unconditional `Conditional` drop from `§3` **is** visible to the
  gate as an unconditional `Drop` record.

### 6.2 Gate rule for this exact shape — **VERIFIED (as a rule)**

`build_branch_init_join_fn` (`ownership_gate.rs:5942-5991`) builds a diamond whose
join carries a `Drop`/`Move` of a needs-drop local that only one arm initializes.
`dblfree_drop_of_possibly_uninitialized_place_at_join_is_r3` (`:6029`) asserts the
drop of a possibly-uninitialized cell at a join is R3 (`OGA_DB_FREE_R3`,
`OGA_DBLFREE` Failed ⇒ Reject). The seeded state machine treats needs-drop locals
as `Uninitialized` and computes the branch-dependent join set; an unconditional
drop record at such a join is counter-evidence.

### 6.3 The unresolved link — **UNRESOLVED**

The R3 evidence is a **hand-built function with a hand-set `drop_records`**. There
is no producer-driven test demonstrating that a real branch+drop program yields
`MaybeInit` records and is Rejected. So:

- "The gate **has** a rule that rejects this shape" → **VERIFIED**.
- "The shipping producer's output for such a program **is** observed and
  Rejected" → **UNRESOLVED** (same root as `§5`: reachability).

Fail-closed status: `main.rs:2402-2406` exits 1 on `Reject` and 2 on `Unavailable`,
both before codegen (`:2412`). So the gate is a genuine second line of defense
**provided** it returns a definite verdict on the program.

---

## 7) Conclusions — Verified / Refuted / Unresolved

### 7.1 Verified

| # | Claim | Evidence |
|---|---|---|
| V1 | Shipping default carrier is the legacy AST carrier; `--arena` is opt-in and returns before the legacy gate/codegen. | `main.rs:785,1283,1996,2115,2400,2412` |
| V2 | `typed_locals_count` is set only by `ArenaToMir::fresh_local_typed`. | `arena_to_mir.rs:916`; `mir.rs:713` |
| V3 | AST-carrier MIR has `typed_locals_count == 0`; Arena has `> 0`. | `§2.1` |
| V4 | Entry zero-init of owned slots is emitted only when `typed_locals_count > 0`. | `mir_to_ir.rs:2461-2479` |
| V5 | `drop_elaboration`/`Conditional` runs only in the AST/legacy carrier. | `ast_to_mir.rs:587,649`; `borrow_check.rs:890`; no `arena_to_mir` call |
| V6 | In production no drop flags are created; every `Conditional` drop is emitted unconditionally. | `drop_elaboration.rs:410,427,753-770`; zero production callers |
| V7 | Codegen `Drop` loads the slot and frees only if non-null; `StorageLive` emits no IR. | `mir_to_ir.rs:2553,2575-2605,2635-2728,2864-2942` |
| V8 | On the shipping carrier a `Drop` on a never-written slot can free indeterminate storage (mechanism). | V3+V4+V5+V6+V7 |
| V9 | The ownership gate runs on the shipping carrier and has an explicit R3 rule for drop-of-possibly-uninitialized-at-join. | `main.rs:2400-2406`; `ownership_gate.rs:5942,6029`; `path_b_drive:7163` |

### 7.2 Refuted

| # | Claim (as an inference) | Why refuted |
|---|---|---|
| R1 | "An empty drop-flag map means there is no `Conditional` hazard." | The empty map is *why* `Conditional` emits unconditionally (`drop_elaboration.rs:768`). It is the hazard, not its absence. |
| R2 | "The `Accept` verdict means the program is safe." | The gate is a second line of defense; reachability of the unguarded drop is independent of the gate's verdict, and no producer-driven evidence links the shape to a verdict (`§6.3`). |
| R3 | "The code-generation null check makes an unguarded `Drop` safe on the shipping carrier." | The null check tests the *loaded slot*; with no entry zero-init (`§2.2`) and a no-op `StorageLive` (`§4`), a never-written slot can be non-null garbage. |
| R4 | "The legacy and Arena carriers share the same entry initialization." | The zero-init is gated on `typed_locals_count > 0` and is compiled out for the AST carrier (`mir_to_ir.rs:2454-2479`). |
| R5 | "`StorageDead` still causes the drop mis-schedule (the original FIX-01 defect) on the shipping carrier." | S1 is present at HEAD `df1efa2`: `StorageDead` no longer sets `is_moved` (`move_tracking.rs`, `show HEAD`). Out of B1 scope; recorded only to avoid conflation. |

### 7.3 Unresolved

| # | Claim | State | Why |
|---|---|---|---|
| U1 | The shipping AST pipeline **actually emits** a `Drop` at a point whose `state_at` is `MaybeInit`. | Unresolved | Structural biases suppress the obvious witnesses; no witness found; no non-reachability proof; existing R3 evidence is hand-built (`§5`). |
| U2 | If it does, the ownership gate observes it and `Reject`s before codegen. | Unresolved | The rule is verified (V9) but the producer→records→verdict link is untested (`§6.3`). |
| U3 | Unwind/cleanup drops (`nll`/`try`) at a possibly-uninit join. | Unresolved | No `Call`/`Throw`/`Yield` fixtures in the shipping producer; `build_cfg` edges exist but are unexercised. Carried as B3. |

### 7.4 Excluded (not investigated / not authorized)

Spec and acceptance policy; gate policy; borrow-table; closure capture; loops
beyond the branch argument; LLVM end-to-end; move-record/`optimize_mir` desync;
partial-move per-point refinement (B2); terminator-operand moves (B4).

---

## 8) Recommendation

### 8.1 Proven defect vs potential hazard

- **Proven (mechanism):** the shipping AST carrier runs `drop_elaboration`, emits
  `Conditional` drops unconditionally, and has **no** entry zero-init; the only
  entry zero-init in the tree is compiled out for that carrier (`V3-V8`). The
  codegen null check does not convert this into a safe operation for a
  never-written slot (`R3`).
- **Not proven (reachability):** that any program reaches a `MaybeInit` drop
  (U1). The two obvious producers are structurally suppressed.
- **Verdict:** **potential hazard on the shipping carrier, not a demonstrated
  defect.** Do not conflate "FIX-01 repaired the tested case" with "the ownership
  system is production-safe"; this instrument independently confirms the closure
  review's framing of B1 as a blocking safety question, not a fixed one.

### 8.2 Recommendation

1. **Do not** grant full ownership-safety approval on the basis of this
   instrument. B1 remains open as a *potential* hazard with a verified mechanism.
2. **Resolve U1 first** with the read-only producer probe of `§5.4.1`. This is the
   smallest decisive step and requires no production change.
3. If U1 is confirmed reachable, the repair decision (a guard vs. entry
   initialization on the shipping carrier) is an architecture choice; do not
   attempt it before the owner rules, and do not modify spec/acceptance/gate
   policy to make the hazard disappear.
4. Regardless of U1, record the verified cross-carrier mismatch: the only
   zero-init guard is compiled out of the carrier that runs the `Conditional`
   machinery (`§2.4`). That mismatch is a latent trap for any future change that
   makes a `MaybeInit` drop reachable.

---

## 9) Exclusions and remaining uncertainty

- No source/test/spec/gate edits; no probe/instrumentation implemented; no build;
  no test run; no LLVM end-to-end; no staging/commits (per authorization).
- Reachability of an actual `MaybeInit` drop (U1) and the producer→gate rejection
  link (U2) remain the outstanding uncertainties; both require the probe in
  `§5.4.1`.
- Unwind/cleanup semantics (U3) are explicitly untouched (B3).
- Partial-move per-point refinement (B2) and terminator operand moves (B4) are
  untouched.
- Provenance: measured at HEAD `df1efa2`; the two ` M` source files
  (`drop_elaboration.rs`, `ownership_gate.rs`) are uncommitted work on top of it.
  This report itself is the only artifact created.
