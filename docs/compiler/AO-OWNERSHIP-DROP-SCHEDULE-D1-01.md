# AO-OWNERSHIP-DROP-SCHEDULE-D1 — Defect cluster: legal loop programs rejected

*Programme:* SHAHIN Ownership & Language Security Completion Mandate.
*Package:* `AO-OWNERSHIP-DROP-SCHEDULE-D1` (new).
*Status:* **D1, D2-A, D2-C, D3 and D4 FIXED + verified**.
**D2-B** (real conditional destruction) remains an optional architecture item.
See §8 for the open-items queue.
*Prepared:* 2026-10-17.
*Repo:* `A:/wtd` · **CWD** `A:/wtd/wtd` · branch `milestone/i9.3` · HEAD
`df1efa21163294ed85ada81906b8ae34d5020691` (working tree uncommitted by design; no
git mutation was performed).
*Predecessors:* `AO-DROP-B1-CARRIER-REACHABILITY-01.md` (U1/U2 unresolved),
`AO-OWNERSHIP-PROGRAM-01-WP-HPP-LICM-SOUNDNESS-CLOSURE-01.md`,
`AO-OWNERSHIP-PROGRAM-01-WP-PMF-PROPERTY-METAMORPHIC-FUZZ-CLOSURE-01.md`,
`AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md`.

---

## 1. Objective and method

The mandate's remaining question was whether the ownership system is *safe and
usable* on the shipping path. This package answers it with execution evidence
rather than inspection:

1. build the shipping compiler (`cargo build --bin shahin`, env from
   `setup_env.ps1`), run real programs through the production driver, and read
   the gate's own report (`--dump-gate-report`);
2. drive the production lowering in-process (integration probes) to obtain the
   **emitted MIR** and the per-point drop analysis (`DropElaboration::state_at`);
3. isolate the responsible pass by the existing A/B lever
   (`SHAHIN_NO_MIR_OPT=1`);
4. fix, then re-measure with a negative control (the guard disabled) and the
   full `--lib` regression gate.

All measurements below are reproducible from the two test files and the two
driver scripts added by this package (section 7).

### 1.1 Baseline (measured this pass)

| gate | result |
|---|---|
| `cargo test --lib` (before) | **1766 passed / 28 failed / 7 ignored** |
| `cargo test --lib` (after D1) | **1767 passed / 28 failed / 7 ignored** |
| `cargo test --lib` (after D4, final) | **1769 passed / 28 failed / 7 ignored** (+2 D4 unit cells) |
| failing names | **byte-identical** (diff = 0); the 28 are the documented
`ownership_gate::tests::*` arena-carrier cluster + `lexer_audit` + `arena_to_mir`
items |

---

## 2. D1 — `INV-HOIST-DROP` (FIXED)

### 2.1 Symptom

This ordinary, legal program is **rejected**:

```shahin
دالة foo() {
    لكل i من 0 الى 2 {
        متغير س = "أ"
        اطبع_نص(س)
    }
}
```

```
[GATE-REPORT] verdict=Reject
[GATE-OBL] code=OGA-DBLFREE ... status=Failed
[GATE-DIAG] [DBLFREE-R1] drop of place Local { local: 2 } re-destroys a
            representation already destroyed on this path (repeated destruction, R1)
[OWNERSHIP GATE] REJECT
```

The same source is `verdict=Accept` under `SHAHIN_NO_MIR_OPT=1`. The writer is an
optimizer, not the lowering.

### 2.2 Mechanism (proven)

Pre-optimizer MIR (correct schedule — the definition and the destructor are both
inside the loop body):

```
block1 (header):  _1 = i <= 2            SwitchInt -> 2 (body) / 4 (exit)
block2 (body):    StorageLive(2)
                  س(2) = "أ"             <-- definition, inside the loop
                  call print_str(س)
block5 (latch):   Drop(2)                 <-- destructor, inside the loop
                  Goto(3)
```

Post-optimizer MIR (`loop_optimization`, the LICM pass, `mir_optimize.rs`):

```
block1 (preheader): س(2) = "أ"           <-- definition HOISTED out of the loop
                    Goto(2)
block2 (header):    _1 = i <= 2          SwitchInt -> 3 (body) / 5 (exit)
block3 (body):      StorageLive(2)
                    call print_str(س)
block6 (latch):     Drop(2)               <-- destructor still runs per iteration
                    Goto(4)
```

The definition executes **once**, the destruction executes **once per iteration**.
From iteration 2 the loop reads, and re-destroys, a representation that iteration
1 already destroyed.

Two consequences, both real:

* **Ownership-visible:** the emitted MIR carries `OGA-DBLFREE` R1/R3
  counter-evidence, so the gate **rejects a legal program** (the user-visible
  bug);
* **Latent miscompile:** without the gate the same MIR prints a freed pointer on
  iteration ≥ 2 (use-after-free).

The gate did its job — it is the reason this surfaced as a rejection and not as a
crash / memory-corruption report. The defect is in the optimizer's hoistability
predicate, which modelled a move (`loop_moved_from`) and a borrow
(`loop_borrowed`) as ownership-relevant events invisible to `loop_defined`, but
**not destruction**.

### 2.3 Root cause

`mir_optimize::loop_optimization_reporting_indexed` hoists a pure,
loop-invariant `Assign(simple_dest, rvalue)` into a true preheader. Its guards
were: pure rvalue, loop-invariant, simple destination, destination/reads not
moved-from or borrowed inside the loop, read definitions hoistable, destination
uses dominated. Nothing excluded a destination whose **destructor runs inside the
loop**.

### 2.4 Fix (shipped in this package, `src/mir_optimize.rs`)

`INV-HOIST-DROP`: *a definition whose destructor runs inside the loop must stay
inside the loop.*

* new loop-body scan `loop_dropped` (locals whose whole place is destroyed inside
  the loop, collected exactly like `loop_moved_from` / `loop_borrowed`);
* new hoistability guard `if loop_dropped.contains(&dest) { continue; }`.

The guard is unconditional (a destructor is a transfer, not a read): a
drop-owning destination whose destructor runs in the loop is never hoistable.

### 2.5 Verification

| evidence | result |
|---|---|
| new unit test `mir_optimize::wph_optimizer_soundness_tests::d1_inv_hoist_drop_does_not_hoist_a_definition_destroyed_in_the_loop` | **passes** |
| **negative control A** (unit test, guard disabled → `if false && loop_dropped…`) | the new test **FAILS** at `changes == 2` (`only the control invariant is hoistable`) — the cell is discriminating, not vacuous |
| **negative control B** (CLI cells, guard disabled) | `tests/cli_ownership_loop_cells::d1_*` **FAILS** with `verdict=Reject` (recorded in `A:\wtd\wtd\target\d1-evidence\control_cells.log`; the run exits 101) |
| **instrument-scope note** | `tests/b1_drop_uninit_probe.rs` still *passes* with the guard disabled — by design: that instrument asks "is a drop reachable with **no** initialisation of its place?", while `D1` initialises the place **once** and then destroys it **per iteration**. `D1` is therefore detected by the gate's `R1`/`R3` rules and by `DropElaboration::state_at`, not by the never-initialised instrument. This is recorded so the two instruments are never conflated |
| `cargo test --lib mir_optimize` | **113 passed / 0 failed** |
| `cargo test --lib` | **1767 passed / 28 failed / 7 ignored**; the 28 names diff = 0 vs baseline |
| `cargo test --test cli_ownership_loop_cells` | **2 passed / 0 failed / 2 ignored** (the two `d1_*` cells) |
| `cargo test --test b1_drop_uninit_probe` | **1 passed / 0 failed / 1 ignored** (the `D2` measurement cell) |
| end-to-end verdict flip | the program of §2.1: **Reject → Accept**; the `طالما` analogue likewise |
| corpus A/B (30 loop-bearing corpus files) | see section 6 |
| encoding integrity | `mir_optimize.rs`: CRLF only (LF == CRLF == 6124), no BOM, U+FFFD = 0 |

The control instruction in the unit test (a local that is *not* destroyed in the
loop) is still hoisted, so the test also pins that the fix does not disable LICM
wholesale.

---

## 3. D2 — `break` / `continue` control flow + scope-exit drops (FIXED)

### 3.1 Symptom

```shahin
دالة foo(ش: منطقي) {
    لكل i من 0 الى 2 {
        متغير س = "أ"
        اذا (ش) { اكسر }
        اطبع_نص(س)
    }
}
```

`verdict=Reject` **both** with and without `SHAHIN_NO_MIR_OPT=1` — i.e. this one
is in the **lowering**, not the optimizer.

```
[GATE-DIAG] [DBLFREE-R3] drop of Local { local: 3 } executes on storage the CFG
            proves was never initialized on this path (never-initialized destruction)
[GATE-DIAG] [DBLFREE-R1] drop of Local { local: 3 } re-destroys a representation
            already destroyed on this path
```

### 3.2 Emitted MIR (post-lowering, pre-optimizer; `for` + `اكسر`)

```
block1 (header):   _2 = i <= 2            SwitchInt -> 2 (body) / 4 (exit)
block2 (body):     StorageLive(3)
                   س(3) = "أ"
                   SwitchInt -> 5 (break) / 6 (fall-through)
block4 (EXIT):     StorageDead(4); Drop(3); StorageDead(3); StorageDead(2); ... 
block5 (break):    Break { target: 4 }     <-- jumps to the loop-exit block
block8 (latch):    StorageDead(4); Drop(3); StorageDead(3); Goto(3)
```

Two distinct problems:

1. **`Drop(3)` is placed in the loop-exit block (block4).** That block is the
   header's *false* edge, so it is reachable with **zero iterations**, i.e. with
   `س` never initialized (`DBLFREE-R3`). It is also reached **after** the latch
   already dropped the same local (`DBLFREE-R1`). The `Drop` has no guard, because
   in the shipping (AST) carrier `DropStyle::Conditional` is emitted
   **unconditionally** (`drop_elaboration.rs` — `drop_flags` is empty in
   production, and even the flag branch emits the drop unconditionally) and the
   entry zero-init of owned slots is compiled out for that carrier
   (`typed_local_count == 0`, `mir_to_ir.rs`).
2. **The `break` path has no scope-exit drop of its own**: `لو` the exit-block
   drop were removed (fix for 1), the value would **leak** on `اكسر`. Leaving the
   body scope must destroy the body's locals *at the jump*, not at the join.

The enclosing block's scope-exit sweep (`lower_block_statement`) and the
`drop_all_active_locals` sweep both iterate **every** local created since the
block started, including locals of nested scopes, which is why the loop-exit
block receives a drop it must not have.

### 3.3 Decision taken: D2-A shipped (security floor)

The owner selected **D2-A** as the first step. It is now implemented and verified
in `src/mir_to_ir.rs`:

* the S6 gate (`typed_locals_count > 0`, i.e. arena carrier only) is kept **as is**
  for the arena path, so that carrier's codegen is unchanged;
* for the **legacy AST carrier** (`typed_locals_count == 0`) the prologue now
  null-initialises exactly the locals the function actually destroys
  (`Instruction::Drop(place, ..)` places), **excluding parameters** (a parameter
  slot already holds its argument and must never be clobbered);
* nothing else changes: the MIR, the schedule and the verdicts are untouched.

Why this is sound and complete for the *memory-safety* half: with the slot starting
null, the existing null-checked free
(`load` → `icmp eq null` → `shahin_free` → `store null`) turns every drop of a
never-written, moved-from or already-destroyed slot into a defined no-op,
independently of how the schedule placed that drop.

Evidence (measured, not asserted):

| evidence | result |
|---|---|
| `tests/codegen_entry_null_init.rs` cell 1 (loop + owned local destroyed in the loop) | prologue contains a `store i8* null` — **passes** |
| `tests/codegen_entry_null_init.rs` cell 2 (loop that destroys nothing) | prologue has **0** null stores — the guard is scoped, not blanket |
| before/after on the same source (`p11`, binaries `shahin_after.exe` = pre-D2-A vs the D2-A build) | prologue null stores **0 → 1** (`frees` stays 2); raw IR in `target/d1-evidence/p11_preD2A.txt` / `p11_postD2A.txt` |
| emitted prologue now | `%3 = getelementptr i8*, i8** %2, i32 0` / `store i8* null, i8** %3` / `br label %block_0` |
| `cargo test --lib` | **1767 passed / 28 failed / 7 ignored**, 28 names diff = 0 (no IR-golden regressions) |
| `cargo test --test cli_ownership_loop_cells --test b1_drop_uninit_probe` | **3 passed / 0 failed / 3 ignored** |
| verdicts | **unchanged** — D2-A is a codegen guard, it does not touch the schedule, so the D2 false rejects remain (that is D2-C's job) |

### 3.4 D2-C shipped: control flow + scope-exit-at-jump

The owner picked D2-A first (shipped, §3.3) and the remaining two parts were then
executed as **D2-C**, in three steps, each measured independently.

#### 3.4.1 D2-C1 — a jump target is not a continuation (control-flow miscompile)

This step turned out to be a *shipped miscompile* on programs the gate ACCEPTS, and
it is the root cause of D2: `lower_statement` / `lower_block_statement` return the
block the caller should **continue** in, but when the construct hard-terminates
(`ارجع` / `رمّ` / `اكسر` / `أكمل`) they return its **jump target**. Callers that
treated that block as a fallthrough continuation appended their result assignment
and **overwrote the target's own terminator**:

| shape | pre-fix MIR | consequence |
|---|---|---|
| `اذا (ش) { اكسر }` in a loop | the `if` wrote `Assign(result,0)` + `Goto(<body continuation>)` into the loop-exit block | the `اكسر` "exit" re-entered the body; the function materialised **no `Return` block at all** |
| loop whose last body statement is `اكسر` | `body_end -> Goto(<condition>)` where `body_end` *was* the exit block | the loop exit became a back edge — **infinite loop** |

Both were reachable for a number-only loop body, i.e. a program the gate accepts: a
silent miscompile, not a false reject.

Fix: a `last_block_terminated` signal on the lowering context, set by
`lower_statement` (return / break / continue) and propagated by
`lower_block_statement`; every caller that writes into a lowered construct's block
now consults it — `lower_if_expression` (both arms), the three loop-body
continuations (`طالما`, `لكل`, C-style `لكل`) and `طالما … دع`. The `if` itself
clears the flag because it falls through at its merge block.

#### 3.4.2 D2-C2 — the block-exit sweep destroys only what its own scope owns

`lower_block_statement`'s drop half swept `locals_before..locals_after`, i.e. **every
local created while the block was lowered**, including locals of nested blocks that
had already been destroyed at their own exit. When the enclosing block was a loop's
exit block this produced both `DBLFREE-R3` (drop of a never-initialised slot, on the
zero-iteration path) and `DBLFREE-R1` (repeated destruction).

Fix: a `scope_dropped` set records every local a scope-exit sweep has already
destroyed; both the block-exit sweep and `drop_all_active_locals` skip those. The
exclusion is keyed on **"already destroyed"**, *not* on "declared directly here":
the first attempt used the declaration set and silently pushed compiler temporaries
down into `drop_all_active_locals` (the function cleanup block), reproducing the very
defect for struct/array temporaries — caught by the `p18_while_struct` invariant cell
and corrected.

#### 3.4.3 D2-C3 — `اكسر` / `أكمل` destroy the body scope at the jump

With C2 the exit block no longer destroys the body local, so the `break` path would
have **leaked** it. `emit_jump_scope_drops` now emits, into the jumping block, the
`Drop`s for the owned locals of the loop-body scope and of every block nested inside
it (tracked by `loop_scope_base`, one depth per active loop), in reverse declaration
order, skipping moved-from locals. Because the jump is inside the body, the place is
provably initialised there.

#### 3.4.4 Result: exactly-once destruction on every path

`p15` (`لكل` + `اذا … اكسر` + a `نص` in the body), pre-optimizer MIR, after D2-C:

```
block2 (body):   StorageLive(3); س(3) = "أ";        if → 5 (break) / 6
block5 (break):  Drop(3)  state_at = Init           Break { target: 4 }   <-- C3
block4 (exit):   (StorageDead only, NO Drop)        Goto(9)               <-- C2
block8 (latch):  Drop(3)  state_at = Init           Goto(3)               <-- per iteration
block9 (ret):    (StorageDead only, Return)                                <-- C2
```

* zero iterations → `4 → 9 → Return`: nothing destroyed, nothing leaked;
* one iteration, then exit → latch `Drop` (initialised);
* `اكسر` → break-site `Drop` (initialised);
* no path destroys twice.

#### 3.4.5 Verification

| evidence | result |
|---|---|
| `tests/mir_break_control_flow.rs` (3 cells: break-in-if, break-as-last-statement, continue-as-last-statement) | **3 passed** — each asserts a `Return` exists and the break target's `Goto`-walk reaches it without revisiting a block (the pre-fix tree had **no** `Return`) |
| `tests/cli_ownership_loop_cells.rs::d2_break_with_owned_local_is_accepted` | **passes** (`Accept`, `dblfree_violation=0`, `drop_violation=0`); the cell was `#[ignore]`d with the opposite assertion while D2 was open |
| `tests/b1_drop_uninit_probe.rs` — `CLEAN` + `CLEAN_D2_SHAPES` (11 shapes incl. `اكسر`/`أكمل`/struct/array) | **both cells pass**: no `Drop` reachable on a path that never initialises its place |
| end-to-end verdicts | `p15`, `p12`, `c19`-style array loops and `c08` (numbers only) all **Accept** (pre-fix: `Reject` with `DBLFREE-R1/R3`) |
| `cargo test --lib` | **1767 passed / 28 failed / 7 ignored**, 28 names diff = 0 |
| `cargo test --test {b1_drop_uninit_probe, cli_ownership_loop_cells, mir_break_control_flow, codegen_entry_null_init}` | **10 passed / 0 failed / 1 ignored** (the ignored one is the D3 cell) |
| full-corpus A/B (648 files, pre-D2-C binary vs post) | see §6.1 |
| encoding | `ast_to_mir.rs`: CRLF only (LF == CRLF == 7204), no BOM, U+FFFD = 0 |

One further correctness point found while wiring C2/C3: `lower_closure` saved and
restored `var_map_stack` around the closure body but reset the new scope bookkeeping,
which would have silently erased the enclosing function's drop accounting. The three
new fields (`scope_locals`, `scope_dropped`, `loop_scope_base`) are now saved and
restored with it.

### 3.5 What is still open in this class

`D2-B` (real conditional destruction) is still the *complete* semantic solution and
remains an owner decision: the current schedule is exactly-once **by construction**
rather than by guard, so any future change that re-introduces a `MaybeInit` whole-local
`Drop` needs D2-A's entry zero-init to stay safe. D2-A shipped, so that belt is on.

---

## 4. D3 — call-result binding is a `Copy` (FIXED)

### 4.1 Symptom

```shahin
دالة بار() -> نص { ارجع "أ" }
دالة foo() {
    متغير س = بار()
    اطبع_نص(س)
}
```

```
[GATE-REPORT] verdict=Reject
[GATE-DIAG] [OGA-DROP-MISSING-DROP] missing drop: local 1 (type id 7, registered
            is_drop) is dropped NOWHERE and moved NOWHERE in the function
```

### 4.2 Emitted MIR

```
block0: StorageLive(0); StorageLive(1)
        Call بار() destination = Some((local 1, 1))      <-- return-value temp
block1: س(0) = Copy(local 1)                             <-- COPY, not a transfer
        call print_str(س)
block2: StorageDead(1); Drop(0); StorageDead(0)          <-- local 1 never destroyed
```

`lower_variable` binds through `lower_consuming_expression`, which flips
`Copy → Move` **only** when the canonical materializer recorded a `MoveFact` for
that exact source span. A call result has no such fact, so the binding stays
`Copy`: two locals then name one owning pointer and only one of them is
destroyed. The runtime is correct (the string is freed exactly once, through
`س`), but the gate's `OGA-DROP` rule ("every `is_drop`-typed local must be dropped
or moved") rejects, because the temp is neither.

This is the same **transfer-host** family as F-PMF2/F-PMF3, on the *call* host.

### 4.3 Fix shipped: D3-A (structural binding)

Three candidates were implemented and measured; only the third is shipped.

| candidate | measurement | verdict |
|---|---|---|
| **D3-B** emit the binding as a `Move` of the fresh temp with a `fact: None` move record | the gate answers `Unavailable` (`OGA-UAM-UNRESOLVED` / `OGA-MOVE-UNRESOLVED`: "lost its FactId and NO un-served class-Move event exists") — correct fail-closed behaviour: the authority cannot fabricate provenance for a call result | **rejected** |
| **D3-A + self-assignment marker** (`Assign(s, Copy(s))` right after the call) | fixes the call *and* the array rejection, but injects a whole-value `Copy`; for a **struct-literal** binding it changed DCE liveness so the `StructConstruct` (with its real field `Move`) was deleted, failing `path_b_ast_materializes_and_represents_real_struct_field_move` + `path_b_struct_bind_transfer_materializes_and_drop_schedule_repaired` | **rejected** |
| **D3-A structural** (shipped) | `verdict=Accept`, no extra MIR instruction, no temp | **shipped** |

Shipped shape:

1. `lower_variable` hands the variable's own place to the call lowering as a
   **destination hint** (`call_dest_hint`), which `lower_call_expression`
   *consumes* (`take`) so a nested call in the argument list can never inherit it.
   The call then writes its result **straight into the variable's slot**: no
   temporary, one owner from the start, and the binding emits no
   `س = <temp>` assignment at all.
2. `drop_elaboration` (the per-point initialisation dataflow) treats a call
   terminator's **destination** as a definition of its place. Without this the
   variable looked `Uninit` at its scope-exit drop, the drop was pruned as `Dead`,
   and the value leaked (the gate then reported `OGA-DROP-MISSING-DROP` again, this
   time naming the variable). The rule is scoped to **source-declared** locals
   (`name.is_some()`), so every compiler temporary keeps its previous treatment and
   no existing `Copy`-aliased shape changes.
3. `polonius` (the use-after-drop diagnostic phase) applies the same rule while
   propagating a predecessor's "dropped" state: a call destination re-initialises
   its place. Without it the fix produced **false `errorE40001` use-after-drop
   diagnostics** on `compiler/combined.sha` (6 errors, early exit before the gate).

### 4.4 Verification

| evidence | result |
|---|---|
| `tests/cli_ownership_loop_cells.rs::d3_call_result_binding_is_accepted` | **passes** (`Accept`, `drop_violation=0`, no `OGA-DROP-MISSING-DROP`); the cell previously asserted the opposite behaviour under `#[ignore]` |
| end-to-end | `متغير س = بار(); اطبع_نص(س)` → **Accept** (pre-fix: `Reject` + `OGA-DROP-MISSING-DROP`) |
| `cargo test --lib` | **1767 passed / 28 failed / 7 ignored**, 28 names diff = 0 (the two `path_b_*` struct-transfer cells pass again after the marker was replaced by the structural fix) |
| `cargo test --test {b1_drop_uninit_probe, cli_ownership_loop_cells, mir_break_control_flow, codegen_entry_null_init}` | **11 passed / 0 failed / 0 ignored** |
| full-corpus A/B (648 files, pre-D3 vs post-D3 binaries) | **exactly one flip, an improvement**: `debt003_return_type.sha` `Reject → Accept`; counts `360 / 27 / 261` → **`361 / 26 / 261`**; `combined.sha` unchanged (0 `errorE40001`, gate reached) |
| encoding | `ast_to_mir.rs`, `drop_elaboration.rs`, `polonius.rs`: CRLF only, no BOM, U+FFFD = 0 |

### 4.5 D4 -- array-literal binding (FIXED in this package)

The same *shape* survives on the **array-literal** host:

```shahin
دالة foo() { لكل i من 0 الى 2 { متغير م = [1, 2]  اطبع(م) } }
```
→ `verdict=Reject`, `OGA-DROP-MISSING-DROP`. `lower_array_literal` builds a fresh
temporary and the binding aliases it with a `Copy`, exactly like the pre-fix call
host. Routing the literal into the binding's place (the `lower_struct_literal`
mechanism) removes the temp, but the array local is then written only by
*projected* field stores, so `drop_elaboration`'s whole-local dataflow still sees
it `Uninit` and prunes its drop. Closing D4 needs one of:

* teach the whole-local dataflow that an in-place aggregate construction
  initialises the root (projected `Assign` → `Init`, or a dedicated construction
  marker) **without** the self-assignment marker measured as harmful in §4.3; or
* give `lower_array_literal` the same "destination hint" and have it initialise the
  root explicitly.

The second is the recommended direction: it keeps the fix in the producer and
leaves `drop_elaboration`'s semantics untouched.

**Measured root cause (this pass): neither of the two options above was needed.**
The shipping MIR for `متغير م = [1, 2]` after `optimize_mir` contained

```
Assign(م, Use(Array, Constant(Array, Int(2))))      <-- the array value became `2`
```

i.e. `constant_propagation` / `simplification` folded the value to a constant. Both
passes kept a `const_map: LocalId -> Constant` and recorded **every** constant
assignment under `place.local()` -- including a *projected* store
(`temp.field[1] = 2`, the in-place aggregate construction that
`lower_array_literal` emits). The root local therefore appeared to hold the constant
`2`, and the following `م = Copy(temp)` was folded to it. That is a **miscompile**,
and it orphaned the aggregate temporary, which the gate then reported (correctly,
for the MIR it was handed) as `OGA-DROP-MISSING-DROP`.

Shipped fix (two paired changes):

1. **optimizer**: a projected store now *invalidates* the local's constant entry
   instead of defining it (both `constant_propagation` and `simplification`). The
   value is preserved as-is, so the aggregate temporary stays live and `م` receives
   the real aggregate.
2. **gate**: after the fold is gone the binding is `م = Copy(temp)` -- an ALIASING
   copy (aggregates are value-copied, so the payload pointers are shared, not
   duplicated). `evaluate_drop`'s missing-drop scan now exempts a local whose whole
   value lives on in a destroyed/moved owner: destroying the destination frees the
   payload exactly once and the temporary is a dead alias afterwards.

Verification:

| evidence | result |
|---|---|
| `mir_optimize::...::d4_constant_propagation_ignores_projected_stores` | **passes**; **negative control** (both guards disabled) → **FAILS** |
| `mir_optimize::...::d4_simplification_ignores_projected_stores` | **passes**; **negative control** → **FAILS** |
| `tests/cli_ownership_loop_cells.rs::d4_array_literal_binding_is_accepted` | **passes** (`Accept`, `drop_violation=0`, no `OGA-DROP-MISSING-DROP`) |
| `cargo test --lib` | **1769 passed / 28 failed / 7 ignored**, 28 names diff = 0 |
| full-corpus A/B (648 files, pre-D4 vs post-D4) | **exactly one flip, an improvement**: `arabic_brackets.sha` `Reject → Accept`; counts `361 / 26 / 261` → **`362 / 25 / 261`** |

---

## 5. Effect on the B1 finding (`AO-DROP-B1`)

`AO-DROP-B1-CARRIER-REACHABILITY-01` left two questions open:

* **U1 — can the shipping AST carrier emit a `Drop` at a never-initialized
  point?** **RESOLVED: yes, reachable.** Exact positional reachability (delete
  every whole-local initialisation from the position graph, then ask whether the
  drop site is still reachable from entry) finds witnesses for `اكسر` inside a
  `لكل`/`طالما` body that declares a `نص`/`مصفوفة`/struct-with-owned-field, e.g.
  D2 §3.2 (`tests/b1_drop_uninit_probe.rs`, `KNOWN_D2`). `DropElaboration::state_at`
  reports `MaybeInit` at those sites, so `drop_elaboration` classified them
  `Conditional` — and emitted them unguarded. Note the exact scope: a loop body
  that declares an owned local but has **no** `اكسر`/`أكمل`/`ارجع` is **not** a
  never-initialised witness (its `Drop` sits in the latch, after the
  initialisation); its `D1` harm is destruction-per-iteration, not
  destruction-of-uninitialised-storage.
* **U2 — does the gate observe it and reject before codegen?** **RESOLVED: yes.**
  The same sites are reported as `DBLFREE-R3` / `DBLFREE-R1` and the driver exits
  1 before `mir_to_ir` (D2 §3.1). The second line of defence holds.

So B1 closes as **"verified mechanism, reachable, contained by the gate"**. The
remaining risk is exactly the two conditions the gate cannot see: the AST
carrier's missing entry zero-init (D2-A) and the parameterless
`DropStyle::Conditional` emission (D2-B).

---

## 6. Corpus A/B

### 6.1 Full corpus (648 `.sha`/`.wtd` files), pre-D2-C vs post-D2-C

`A:\wtd\wtd\target\d1-evidence\sweep_full2.ps1` (and the inline driver that
produced `full_before.txt` / `full_after.txt`) runs the CLI with
`--dump-gate-report` over every `.sha`/`.wtd` file in the repo (target/, the LLVM
toolchain and w64devkit excluded, non-source `.txt` logs excluded) with a **25 s
per-file timeout**, and records `file|verdict|diagnostic-codes`.

| binary | Accept | Reject | no gate reached (parse/semantic) | timeout |
|---|---|---|---|---|
| pre-D2-C (`shahin_after.exe` = D1 fixed, pre D2-A/C) | **360** | **27** | **261** | 0 |
| post-D2-C (`shahin_c3b.exe`) | **360** | **27** | **261** | 0 |

**Verdict flips = 0** over 648 files. The complete row diff is **2 lines**, both
`combined.sha`: it keeps its pre-existing `Reject` but **loses one `DBLFREE-R1`**
(a duplicate destruction that no longer exists). Raw rows:
`target/d1-evidence/full_before.txt` / `full_after.txt`.

### 6.2 Loop-bearing subset (54 source files) — measured for D2-C

`target/d1-evidence/loop_files.txt` lists the 54 `.sha`/`.wtd` corpus files whose
text contains a loop keyword. Both binaries were swept with a per-file timeout.

| binary | Accept | Reject | no gate reached (parse/semantic) | timeout |
|---|---|---|---|---|
| pre-D2-C (`shahin_after.exe`) | 17 | 2 | 35 | 0 |
| post-D2-C (`shahin_c3b.exe`) | 17 | 2 | 35 | 0 |

**Verdict flips = 0.** The only difference is diagnostic: `combined.sha` (the
self-hosting source, still `Reject` for its pre-existing obligations) **lost one
`DBLFREE-R1`** counter-evidence — i.e. the duplicate destruction disappeared and
nothing else changed.

### 6.3 Loop-bearing subset (30 files) — measured for D1

| binary | Accept | Reject | no gate reached (parse/semantic) |
|---|---|---|---|
| pre-fix (`shahin_before.exe`) | 11 | 1 | 18 |
| post-D1 (`shahin_after.exe`) | 11 | 1 | 18 |

**Flips = 0**: D1 is inert on this corpus, which is exactly why the defect
survived every earlier corpus sweep — **not one of the loop-bearing corpus files
has a drop-owning local declared inside a loop body**. That is a coverage gap, not
a correctness result, and it is the reason this package adds the shape-level cells
(`tests/b1_drop_uninit_probe.rs`, `tests/cli_ownership_loop_cells.rs`,
`tests/mir_break_control_flow.rs`) instead of relying on the corpus.

The single `Reject` is `combined.sha` (the self-hosting source), which already
carries a pre-existing multi-obligation rejection
(`OGA-07`, `OGA-BORROW-FALSE-RECORD`, `OGA-DROP-MISSING-DROP`, `OGA-NLL-VIOLATION`,
`OGA-MOVE-FALSE-COPY`, `DBLFREE-R1/R3`) — unchanged by this package.

The 18 "no gate reached" files fail before the gate (parse/semantic), which is out
of scope here; they are recorded so the subset is not mistaken for a clean
corpus.

---

## 7. Reproducibility

| artefact | path |
|---|---|
| D1 unit test (`INV-HOIST-DROP`) | `src/mir_optimize.rs` (`d1_inv_hoist_drop_does_not_hoist_a_definition_destroyed_in_the_loop`) |
| D2-A codegen cells (entry null-init, both directions) | `tests/codegen_entry_null_init.rs` |
| D2-C1 control-flow cells (break/continue really exit) | `tests/mir_break_control_flow.rs` |
| D4 optimizer cells (projected store is not the local's constant) | `src/mir_optimize.rs` (`d4_constant_propagation_ignores_projected_stores`, `d4_simplification_ignores_projected_stores`) |
| never-initialised drop reachability invariant (11 shapes, incl. the former D2 witnesses) | `tests/b1_drop_uninit_probe.rs` |
| CLI verdict cells (D1, D2, D3, D4 all assert `Accept`) | `tests/cli_ownership_loop_cells.rs` |
| full-corpus A/B driver | `A:\wtd\wtd\target\d1-evidence\sweep_full.ps1` |
| loop-subset A/B driver | `A:\wtd\wtd\target\d1-evidence\ab_sweep.ps1` |
| negative-control driver | `A:\wtd\wtd\target\d1-evidence\control_d1.ps1` |

The MIR dumps and the per-point `DropElaboration::state_at` measurements quoted in
this document were produced by two throw-away instruments
(`tests/b1_drop_uninit_dump.rs`, `tests/b1_drop_state_probe.rs`) that were removed
after the numbers were captured; `tests/b1_drop_uninit_probe.rs` is the permanent
replacement for the reachability half.

Encoding note: `tests/cli_ownership_loop_cells.rs` and
`tests/codegen_entry_null_init.rs` are **ASCII-only** (sources as `\u{...}`
escapes, per the standing rule). `tests/b1_drop_uninit_probe.rs` keeps the Arabic
sources **verbatim** in UTF-8 string literals for readability; that file was
verified byte-clean after the fact (BOM = 0, U+FFFD = 0) and its tests run, but it
is a deliberate deviation from the escape rule.

Build/test on Windows (as required by the programme):

```
. .\setup_env.ps1 | Out-Null
cmd /c "cargo test --lib 2>&1" > log.txt 2>&1
```

---

## 8. Open items queue (this cluster)

| id | item | state |
|---|---|---|
| D1 | `INV-HOIST-DROP` — no hoist of a definition destroyed in the loop | **FIXED + verified** |
| D2-A | AST-carrier entry zero-init of owned slots (security floor) | **DONE + verified** |
| D2-C1 | a jump target is not a fallthrough continuation (`اكسر`/`أكمل`/`ارجع` really jump) | **DONE + verified** |
| D2-C2 | block-exit sweep + `drop_all_active_locals` skip already-destroyed locals | **DONE + verified** |
| D2-C3 | `اكسر`/`أكمل` destroy the body scope at the jump | **DONE + verified** |
| D2-B | real conditional destruction (`DropStyle::Conditional` → branch on a drop flag) | **open — optional architecture item (the schedule is exactly-once by construction; D2-A is the belt)** |
| D3-A | bind a call result directly into the variable's local (no `Copy` temp) | **DONE + verified (§4)** |
| D4 | projection-insensitive constant fold made `متغير م = [1, 2]` become `م = 2` (miscompile) and orphaned the aggregate temporary (`OGA-DROP-MISSING-DROP`) | **FIXED + verified (§4.5)** |
| — | `[OGA-DROP-RETIRED]` diagnostics are emitted on ordinary `Accept` programs (noise) | observation |
| — | `--dump-before` / `--dump-after` / `--stop-after` are parsed but never consumed (dead flags) | observation |
| — | `eprintln!("★★★ LOWER_METHOD_CALL …")` debug output is still in `ast_to_mir.rs` production lowering | observation |

---

## 9. Provenance of the measurements

* Binary: `A:\wtd\wtd\target\debug\shahin.exe` (built from the working tree of
  this pass; `SHAHIN_LLVM_PREFIX` = the bundled
  `clang+llvm-18.1.0-x86_64-pc-windows-msvc`).
* A/B levers: `SHAHIN_NO_MIR_OPT=1` (skips `optimize_mir`) and the negative
  control `if false && loop_dropped.contains(&dest)` (reverted; the shipped tree
  contains the guard).
* No `git add/commit/reset/clean/stash` was performed; `HEAD` is `df1efa2`.
