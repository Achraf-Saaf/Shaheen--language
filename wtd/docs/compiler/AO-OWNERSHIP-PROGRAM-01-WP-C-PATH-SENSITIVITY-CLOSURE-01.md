# AO — Ownership & Language Security Program 01

# WP-C — Path-Sensitivity Closure (joins, loops, read-coverage)

**Status:** CLOSED — IMPLEMENTED + VERIFIED
**Preceding:** WP-B (record⇄location sync), WP-H+ (optimizer soundness), WP-D inc 1 (partial-move lattice), WP-I (gate enforcement)
**Authority:** SHAHIN — OWNERSHIP & LANGUAGE SECURITY COMPLETION MANDATE; contract §12 addendum; INV-OWN-A1…A6.
**Scope question WP-C answers:** *is the ownership analysis path-sensitive at CFG joins and loop back-edges, and can a violation be missed because a place read was not enumerated?*

---

## 1. Phase-0 recovery — what already existed (do not re-do)

WP-C starts from a recovery pass, not from an assumption. Four facts were
established **by reading the shipping code**, not inferred:

| # | Finding | Evidence |
|---|---|---|
| F-C1 | The dataflow snapshot is **derived evidence only**. `GateStateSnapshot::from_mir` is computed *after* the verdict, and `p1c_snapshot_connected_verdicts_are_byte_identical` pins that the verdicts are byte-identical with and without it. | `dataflow.rs` module header ("infrastructure, never an authority"); `ownership_gate.rs::evaluate` |
| F-C2 | Consequently **`join_place` / the fixpoint cannot cause an illegal pass or a false reject at the verdict level.** The lattice is conservative (`join_place(a,b) = a` if equal else `PartiallyMoved`, a height-2 join-semilattice with `PartiallyMoved` as top) and is *not* a verdict authority. | `dataflow.rs::join_place` |
| F-C3 | The **verdict-side** path sensitivity lives in two places, both already CFG-aware: `scan_use_after_move_p` (OGA-UAM) — a forward-reachability walk keyed by `(block, next_stmt, reinit)` with `reinit` carried **per path** into successors and a distinct key on back-edge re-entry; and the OGA-DBLFREE machine — a forward fixpoint over the **shipping** `MirCfg` with a **powerset join** over predecessor paths (Model A: structural reachability only, no feasibility solver ⇒ conservative by construction). | `ownership_gate.rs` |
| F-C4 | Therefore WP-C is a **verification + coverage** package, not a rewrite: prove both directions of the join/back-edge guarantee, and audit whether any place *read* is invisible to the detectors. | §3, §4 |

No production code was changed for F-C1…F-C4 — the existing analysis was found
correct. The package's output is the discriminating matrix (§4), the
read-coverage audit (§3), and the drop-coverage finding (§5).

---

## 2. Why the join direction matters (the two failure modes)

A path-sensitive scan has two independent ways to be wrong, and the mandate
forbids both:

* **must-not-miss** — one arm re-initializes the place, the other does not. A
  state-insensitive read of the CFG ("a re-init happened somewhere") would
  suppress the join read and **let an illegal program pass**;
* **no-false-reject** — every arm re-initializes the place. A scan that does not
  carry the per-path `reinit` into successors would flag the join read and
  **reject a valid program**.

Both directions are pinned, in both a diamond (join) and a loop (back-edge).

---

## 3. Read-coverage audit (C0) — can a place read be invisible?

The scan flags a violation only for places returned by
`instruction_read_places` / `terminator_read_places` (via `dbl_covers`). A
*missing* enumeration entry is therefore a false-`Accept` hole. Audited against
the enums in `mir.rs`:

| Surface | Variants | Enumerated | Verdict |
|---|---|---|---|
| `Rvalue` | `Use`, `Borrow`, `BinaryOp`, `UnaryOp`, `Cast`, `FieldAccess`, `StructConstruct`, `Dereference`, `VirtualCall` | **9 / 9** via `rvalue_read_places` | ✅ complete |
| `Terminator` (operand-carrying) | `SwitchInt`(discr), `Call`(func,args), `Return`(value), `Throw`(value), `TailCall`(func,args), `Yield`(value) | **6 / 6** via `terminator_read_places` | ✅ complete |
| `Operand` | `Copy(p)`/`Move(p)` → `Some(p)`, `Constant` → `None` | every operand-referenced place is a read | ✅ complete |
| `Terminator` (no `Operand`) | `Goto`, `DropAndContinue`, `Unreachable`, `InlineAsm`, `CoroutineDrop`, `Break` | carry no `Operand` place | ✅ n/a |
| `Instruction::StorageLive/Dead` | `LocalId` only | no place | ✅ n/a |
| `Instruction::Assign` | dest + rvalue | reads via `rvalue_read_places` (dest is a write) | ✅ complete |
| **`Instruction::Drop(Place, DropId)`** | — | **NOT enumerated** | ⚠️ covered by OGA-DBLFREE/OGA-DROP instead — **proven by cells C6a/C6b (§5)** |

**Open observations (recorded, deliberately NOT changed — necessity not proven):**

* **O-C1** `Rvalue::VirtualCall` enumerates `args` only; `func`/`vtable` are bare
  `Place`s, not `Operand`s, so they cannot be a `Copy|Move` transfer host in the
  current enum and the move-path carries no such field.
* **O-C2** `Terminator::DropAndContinue(Place)` is a bare place taken through the
  default `_` arm (not enumerated). Same reasoning as O-C1: it is not an
  `Operand::Move` host, so it is not a UAM transfer site.
* **O-C3** `InlineAsm`'s `InlineAsmOperand`s were not audited against place reads.
  Tracked as a residual, not a finding: no `Operand`-shaped place is known to be
  reachable through them today.

---

## 4. The verification matrix (7 cells)

All fixtures are **hand-built MIR** (`hand_fn` / `hand_input`); no source syntax
was invented to make a cell pass.

### 4.1 Joins (diamond) — `build_uam_diamond`

| Cell | Shape | Expected | Observed |
|---|---|---|---|
| C1 `wpc_diamond_join_read_without_reinit_is_use_after_move` | neither arm re-inits; join reads | UAM **Failed** → **Reject** | ✅ pass |
| C2 `wpc_diamond_join_read_after_reinit_on_every_path_is_clean` | **both** arms re-init; join reads | UAM **Satisfied** → **Accept** | ✅ pass |
| C3 `wpc_diamond_join_read_with_reinit_on_one_arm_only_still_flags` | **one** arm re-inits; join reads | UAM **Failed** → **Reject** | ✅ pass |

C3 is *the* path-sensitivity cell: a re-init on one arm must never mask the
other arm's genuine use-after-move.

### 4.2 Loops (back-edge) — `build_uam_loop`

| Cell | Shape | Expected | Observed |
|---|---|---|---|
| C4 `wpc_loop_exit_read_after_body_move_is_use_after_move` | move in the body, read at the **exit** | UAM **Failed** → **Reject** | ✅ pass |
| C5 `wpc_loop_exit_read_after_body_reinit_is_clean` | body moves **then re-inits**, read at the exit | UAM **Satisfied** → **Accept** | ✅ pass |

C4/C5 prove the scan crosses the back-edge to reach the exit read, and that the
per-path `reinit` produced inside the body survives the back-edge (no false
reject from loop analysis).

---

## 5. The drop-coverage finding (C6) — the most significant WP-C result

**Trigger.** The §3 audit showed `Instruction::Drop` is invisible to OGA-UAM.
An initial probe of `move(s) ; drop(s)` returned **all seven obligations
Satisfied and verdict `Accept`**, which on its face is the mandate's forbidden
outcome (an illegal program passing).

**Investigation (do not report a defect you have not classified).** The
OGA-DBLFREE state machine documents, in its own authority comment:

```
Consumed(whole)  → sweep Drop(same whole local)  → LEGAL NO-OP — the ONLY [exemption]
Consumed(partial)→ Drop(same/covering place)     → R2 (no projection exemption)
```

So the `Accept` was the **documented single exemption**, not an omission.

**Necessity proven from the lowering.** `nll::insert_automatic_drops`
(`nll.rs:1411`) inserts `Instruction::Drop(local)` immediately **after the
local's `last_use`**. Hence `let b = a;` lowers to `… move a … ; Drop(a)` in the
*shipping MIR* — i.e. the compiler itself emits exactly this shape for every
program that moves a needs-drop local. **Removing the exemption would reject
that entire class** — a massive false-`Reject`. The exemption is therefore
*necessary*, not permissive.

**Narrowness enforced.** Cell C6b moves a **field** and then drops the covering
**root** → `Consumed(partial) → covering destroy` → **DBLFREE-R2 → Failed →
Reject**. This simultaneously proves the machine genuinely *sees* the
`Instruction::Drop`: cell C6a's `Accept` is the exemption, not blindness.

| Cell | Shape | Expected | Observed |
|---|---|---|---|
| C6a `wpc_c6a_whole_local_drop_after_whole_local_move_is_the_documented_noop` | whole-local move → whole-local drop | documented **no-op** → **Accept** | ✅ pass |
| C6b `wpc_c6b_projection_move_followed_by_covering_drop_is_rejected` | **projection** move → covering drop | **DBLFREE-R2** → **Reject** | ✅ pass |

> **ACKNOWLEDGED (owner, ruling D-2, 2026-10-17).** The exemption is a
> *MIR-level* statement — a moved-from local holds no value, so the sweep is
> guarded to nothing at codegen. It is deliberately **not** a source-level move
> checker: a source-level read of a moved variable reaches the gate as an
> `Operand::Copy|Move` or a call argument, both of which OGA-UAM *does* see.
> No language semantics were inferred to make the test pass; the implemented
> decision is pinned and reported. See
> `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md` section D-2.

---

## 6. Negative controls — do the cells discriminate?

Four controls, each a one-token neutralization of the production code the cells
claim to cover. **Each control fails exactly its own cells and no others; every
control was reverted and the file re-verified.**

| Control | Neutralized | Result |
|---|---|---|
| **A** | successor push carries `reinit = true` unconditionally ("one arm's re-init wins everywhere") | **C1, C3, C4 FAILED**; C2, C5 still passed → the must-not-miss direction discriminates |
| **B** | successor push carries `reinit = false` (per-path flag never propagates) | **C2, C5 FAILED**; C1, C3, C4 still passed → the no-false-reject direction discriminates |
| **C** | `if covered_consumed_partial` → `&& false` (projection-move R2 check off) | **C6b FAILED** (`left: Failed, right: Satisfied`) → C6b discriminates |
| **D** | `if p.is_simple() && own.contains(CONSUMED_WHOLE)` → `&& false` (documented exemption off) | **C6a FAILED** → C6a pins a *load-bearing* exemption |

After all four reverts: `cargo test --lib wpc_` = **7 passed / 0 failed**.

---

## 7. Evidence (reproducible)

```
cargo test --lib wpc_            → 7 passed; 0 failed        (1764 filtered out)
cargo test --lib                 → 1736 passed; 28 failed; 7 ignored
```

* The **28 failing test names are byte-identical** to the pre-WP-C baseline
  (`t_close_full.log`): `Compare-Object` over both failing sets = **EXACT MATCH**.
  1736 = 1729 baseline + 7 new `wpc_*` cells; no pre-existing test was touched.
* Encoding integrity after every edit: `ownership_gate.rs` **BOM present
  (EF BB BF) + CRLF, LF-only = 0** (8678 CRLF); `dataflow.rs` LF-only (1431,
  unchanged); `mir_optimize.rs` CRLF (4634, unchanged).
* **Git untouched:** `HEAD = df1efa2`, branch `milestone/i9.3`; all WP-C edits
  are working-tree only, separable from WP-B / WP-H+ / WP-D / WP-I.
* Build env: `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2`,
  `SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`, `PATH` prefixed with
  `C:\msys64\mingw64\bin`.

---

## 8. Exclusions — what was deliberately NOT changed

| Item | Why not changed |
|---|---|
| `join_place` lattice (`PartiallyMoved` as top) | Correct, and (F-C1/F-C2) evidence-only — it is not a verdict authority, so altering it could not fix a verdict and could only disturb a proven-terminating lattice. |
| Adding `Drop` to `instruction_read_places` | **Necessity refuted.** The DBLFREE channel owns drop correctness (C6a/C6b). Adding it would make the compiler-emitted `move → drop` shape a UAM violation → a large false-`Reject`. |
| `scan_use_after_move_p` | Found sound: the `visited` key `(block, next_stmt, reinit)` makes two states equivalent iff their futures are; `reinit` is monotone *within* a path and carried *per path* across successors; back-edge re-entry uses a distinct key. Controls A/B are proof-by-reversion that the design is load-bearing. |
| O-C1 / O-C2 / O-C3 (§3) | Observations with no proven reachable `Operand`-shaped read. Standing rule: *do not change without proving necessity.* |
| The whole-local drop exemption (§5) | Implemented and documented by the authority; proven **necessary** by the lowering. Semantics reported for acknowledgment, not altered. |
| 28 pre-existing lib-test failures, 2 integration compile failures, `tests/features/test_auto_deref.sha` panic | Pre-existing at `df1efa2`; explicitly out of scope. |
| Arena-path cluster (no borrow records, no partial-move carriers) | Blocked on owner adjudication (§6 of the program state doc). Not touched. |

**No language semantics were invented.** The single semantic question this
package surfaced (MIR-level vs source-level reading of the drop-after-move
exemption) is documented with its alternatives and evidence in §5 and referred
to the owner rather than decided unilaterally.

---

## 9. Acceptance criteria → status

| Criterion | Status |
|---|---|
| Joins are path-sensitive in the must-not-miss direction (one violating path is never masked) | ✅ C1, C3 + control A |
| Joins are path-sensitive in the no-false-reject direction (all-paths re-init is clean) | ✅ C2 + control B |
| Loop back-edges are traversed; exit reads are analyzed; per-path state survives the back-edge | ✅ C4, C5 + controls A/B |
| Every `Rvalue` and every operand-carrying `Terminator` variant enumerates its reads | ✅ 9/9 and 6/6 |
| A place read missed by the UAM enumerator (`Drop`) cannot produce an illegal pass | ✅ C6a (documented no-op) + C6b (R2 → Reject) + controls C/D |
| The drop exemption is proven *necessary*, not merely permitted | ✅ from `nll::insert_automatic_drops` |
| No production change without proven necessity | ✅ zero production changes in WP-C |
| Full regression gate green against baseline | ✅ 1736/28/7, failing set byte-identical |
| Encoding + git integrity preserved | ✅ §7 |

**WP-C: CLOSED.**

---

## 10. Residuals carried forward

| ID | Residual | Disposition |
|---|---|---|
| R-C1 | Source-vs-MIR reading of the drop-after-move exemption (§5) | **ACKNOWLEDGED (owner, D-2)** — the OGA-DBLFREE whole-local `Consumed → Drop` exemption is a MIR-level statement (necessary: `nll::insert_automatic_drops`); the source-level moved-variable use is carried by OGA-UAM, not `Instruction::Drop`. See `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md` |
| R-C2 | O-C1 `VirtualCall.func/vtable`, O-C2 `DropAndContinue(Place)`, O-C3 `InlineAsm` operands | Observation; revisit only if an `Operand`-shaped read is shown reachable |
| R-C3 | Verdict-level healthy partial-move cells (WP-D.2) | **DONE** — pinned by `tests/cli_partial_move_verdict_cells.rs` on the default path; not expressible on the arena path (Option A) |
| R-C4 | Arena-path completeness (largest false-`Reject` cluster) | **Owner adjudication** — unchanged by WP-C |
