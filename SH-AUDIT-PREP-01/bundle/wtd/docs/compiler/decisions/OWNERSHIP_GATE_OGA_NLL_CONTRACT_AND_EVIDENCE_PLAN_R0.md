# OGA-NLL — R1 CONTRACT + EVIDENCE SPECIFICATION (DESIGN ONLY)

**Internal status (user ruling, this session):**

```
P0        CLOSED / VERIFIED
P1-A      CLOSED / VERIFIED
P1-B      CONTRACT APPROVED / IMPLEMENTATION TRACK
OGA-NLL   EXPLORATION CLOSED
          ↓
          CONTRACT DRAFT AUTHORIZED
          ↓
          DESIGN ONLY
```

**THIS DOCUMENT IS DESIGN / CONTRACT ONLY.** No code, no test implementation,
no tree modification, no cargo. The exploration findings were sufficient to
open the contract window but are NOT authorization to implement.
Draft-complete ⇒ **STOP** for architectural review before anything else.

Cross-reference note: wherever this document says "P1-B", it means the generic
CFG dataflow infrastructure as frozen by
`docs/compiler/decisions/OWNERSHIP_GATE_P1B_AMENDED_CONTRACT_AND_LIVE_EVIDENCE_R0.md`
(closed/verified) and the P1-C snapshot contract
`docs/compiler/decisions/OWNERSHIP_GATE_P1C_CONTRACT_AND_EVIDENCE_PLAN_R0.md`
(closed/verified) — disambiguated here because upstream numbering is being
rebaselined.

---

## 1. Objective

Give **OGA-NLL** ("NLL/liveness") a real, gate-owned, authority-grade
**tri-state** verdict surface (`Satisfied` / `Failed` / `Unavailable`) over the
**shipping MIR**, replacing the current unconditional
`unavailable_obligation(OGA_NLL, …)` at `src/ownership_gate.rs:635`.

Scope is deliberately minimal and honest: a **liveness / live-range authority**
built from **storage markers + CFG** over the shipping MIR. It is NOT Rust-style
region inference, NOT DROP analysis, NOT double-free analysis. Its single
provable defect class in R1: **a borrow whose target's storage lifetime has
ended before that borrow is used** (storage-lifetime violation): a borrow
outliving its storage.

OGA-NLL = Satisfied does **NOT** mean Overall Gate = Accept. Overall Accept is
an invariant of the whole obligation set (see §10).

## 2. Authority

- **The R1 authority is a GATE-OWNED liveness analysis consuming the shipping
  `Vec<MirFunction>`** (the same buffer the driver hands to `evaluate` — an
  obligation over the ONE-MIR identity, contract P1-C I2).
- It is realized as a **NEW `DataflowAnalysis` type in a NEW module** (the
  roadmap's `detector_nll.` seam), reusing the **generic engine concept** from
  P1-B (`mir::DataflowAnalysis` / `mir::DataflowSolver`). Reuse of the generic
  engine idea is permitted; mutation of P1-B artifacts is not (see §6).
- The legacy oracle stack is **never** a verdict source in R1: `nll.rs`,
  `region_inference.rs`, `polonius.rs`, `borrow_check.rs` are advisory /
  differential-only (§12).
- Verdict discipline (roadmap §0): missing / broken / un-anchored authority
  evidence ⇒ `Unavailable`. Never a fabricated `Satisfied` (AC-3).

## 3. Input / MIR surface

R1 reads ONLY these artifacts of the shipping MIR (all verified unclaimed by
the gate and by P1-B today):

| Signal | Ship location | Current state |
|---|---|---|
| `Instruction::StorageLive(LocalId)` | `src/mir.rs:347-348` | gate: unread; P1-B: no-op (`src/dataflow.rs:511-513`) |
| `Instruction::StorageDead(LocalId)` | `src/mir.rs:349-350` | gate: unread (kept inert, `ownership_gate.rs:562-563`); P1-B: no-op |
| `Terminator::DropAndContinue(Place, BlockId)` | `src/mir.rs:407` | gate: unread; only referenced for place-collection in the snapshot, never a liveness/verdict role |
| `Func.borrows: Vec<BorrowData>` | `src/mir.rs:561` | gate reads `place/kind/location/fact`; `region` is NOT read (see §5) |
| `Func.blocks` / `Func.local` decls / `Func.build_cfg()` | `src/mir.rs` | CFG is available via `MirFunction::build_cfg` (P1-B established) |

`BorrowData.region` (`src/mir.rs:286`) is **OUT** in R1 (§5).

## 4. State model

Two lattice-ordered facts per function, monotone over the CFG:

1. **Live storage set** — for each block, the set of locals whose *storage*
   may be live at that program point (storage-lifetime approximation).
   - `StorageLive(L)` ⇒ `L` enters the live set.
   - `StorageDead(L)` ⇒ `L` leaves it.
   - Join rule over paths = set **union** (`may-live`). Union-join is a finite
     lattice ⇒ fixpoint termination (P1-B R2.1 property applies to this new
     analysis type).
2. **Borrow-alive set** — for each borrow record `b` (`BorrowData` with a
   canonical `fact`), the set of blocks where `b` is still *referenced* after
   its start point (borrow "use after start"). This is the R1 evidence for the
   borrow's own liveness, so "borrow used after its target's storage ends" is a
   statically-observable event.

The R1 contract fixes SEMANTICS only; the exact field encoding is an
implementation-milestone decision under this contract (post-Approval).

## 5. CFG / liveness / StorageDead semantics

**CFG semantics.** `MirFunction::build_cfg()` is the authority CFG (the same
one P1-B uses). Program points = blocks; effects = (instructions, terminator)
per block, applied in a forward dataflow over `StorageLive`/`StorageDead` and
terminator/instruction reads.

**StorageDead semantics (verbatim, binding).**

> StorageDead is evidence of the end of a local's storage lifetime; it is not
> itself a proof of Rust-style region inference.

Consequences codified:
- `StorageDead(L)` ends the *storage* of `L` at that program point. It is the
  **borrow/liveness end-point** for `L` in R1.
- `StorageDead` alone does NOT: re-initialize a moved value, end a function
  region, imply the borrow data's semantic region identity, or create DROP
  semantics. It is a marker with storage-lifetime meaning only.
- `StorageLive(L)` re-starting storage in a later CFG path opens a NEW
  occurrence: the liveness authority treats each live-range occurrence
  (between a live and a dead) separately, per path.

**Borrow end-point semantics.** For a borrow record `b` with target place `p`:
- The **end-point** of `b`'s target storage is the first program point on a
  path (after `b` starts) where `p`'s root local is `StorageDead`.
- A **storage-lifetime violation (OGA-NLL Failed)** exists when `b` is still
  in the borrow-alive set at a point AFTER its own target's end-point — i.e.
  the reference (or a read of it) is used when the borrowed storage is
  provably over.
- If every borrow is used only while its target's storage is provably live,
  and the marker coverage is complete, OGA-NLL = `Satisfied`.
- If markers are absent / sparse / un-interpretable for an authority-grade
  scan across all paths, OGA-NLL = `Unavailable` (no fabrication; AC-3).

**No region inference.** R1 never computes Rust-style borrow regions. It does
not decide "this borrow's lifetime is legal here because a region ends later";
it only checks the storage-lifetime bound. `BorrowData.region` remains a stub
(`0` from `ast_to_mir.rs:370` / `arena_to_mir.rs:2751`) and MUST NOT be read
as authority anywhere in R1.

## 6. Invariants

| ID | Invariant |
|---|---|
| I1 | The new module never references `ownership_gate`; the gate imports only the R1 outcomes (obligation verdicts / diagnostic anchors). No authority leak in either direction. |
| I2 | One-MIR identity: the analysis consumes the very `&[MirFunction]` the gate validates. No second MIR construction. |
| I3 | No region: `BorrowData.region` is never consumed as authority; no producer change (`semantic_arena`, `arena_to_mir`, AST lowering untouched). |
| I4 | Oracle boundary: legacy NLL stack is advisory/differential only; never feeds the verdict (see §12). |
| I5 | StorageDead semantics are exactly §5 — evidence of storage end, never region inference, never DROP semantics. |
| I6 | Verdict stability: all existing obligations keep byte-identical verdicts; the production wiring changes ONLY via the 5th-argument seam into `owned_obligations` (`src/ownership_gate.rs:635`, call at `:1590`). No other verdict logic change. |
| I7 | Fixpoint termination: analysis is a finite-lattice monotone join (union), reusing the P1-B engine's termination property. |
| I8 | Baseline preservation: `ownership_type_safety` 32/32, `ownership_edge_cases` 32/32, gate lib 50/50, P1-B dataflow lib 15/15 remain green; no baseline test edited. |
| I9 | Overall-Accept invariant (§10): OGA-NLL Satisfied alone never produces Accept. |

## 7. Evidence matrix (to be PROVEN at implementation time, post-Approval)

| Evidence | Target |
|---|---|
| E1 StorageDead = storage end | `StorageDead(L)` before a use of a borrow of `L` ⇒ OGA-NLL `Failed`, anchored to MIR `(block, stmt)` |
| E2 Storage end not region | a clean borrow used inside its storage lifetime ⇒ OGA-NLL `Satisfied` WITHOUT any region value being consulted (assert `region` never read) |
| E3 Borrow end-point | borrow-alive at/after target's end-point ⇒ `Failed`; borrow dead before end-point ⇒ clean |
| E4 Oracle isolation | legacy `nll.rs`/`polonius.rs`/`borrow_check.rs` outputs NEVER consulted; a differential test may run them but the verdict ignores them |
| E5 Marker coverage honesty | sparse/missing `StorageLive`/`StorageDead` ⇒ `Unavailable` (never fabricated Satisfied) |
| E6 Verdict stability | existing gate suite (49 + P1-C I6 test) byte-identical with the new obligation wired (I6) |
| E7 Baseline | 32/32 + 32/32 + 50/50 + 15/15 (I8) |
| E8 Termination | analysis reaches a stable fixpoint on a loop/back-edge CFG; two runs equal |

Evidence E1–E5/E8 are new unit/edge tests scoped to the new module at the
implementation milestone; E6/E7 re-run the existing suites untouched.

## 8. Acceptance Criteria

1. OGA-NLL obligation in `owned_obligations` is produced by a gate-owned
   evaluator (`type: NllOutcome`, mirroring the OGA-BORROW template:
   `evaluate_borrow` at `src/ownership_gate.rs:1112-1318`, its 2e call block at
   `1543-1565`; seam = 5th argument at `:635`, call site `:1590`). The
   `no_verdict` dead-path (`:1334`) may only stay `Unavailable`.
2. OGA-NLL emits exactly `Satisfied` / `Failed` / `Unavailable`; `Satisfied`
   never fabricated, `Failed` always carries MIR-location diagnostics.
3. **Overall-Accept re-statement (binding):**

   ```
   OGA-NLL = Satisfied  ⟹  does NOT imply  Overall Gate = Accept
   Overall Accept  ⟺  EVERY mandatory obligation is Satisfied
                      AND  NO obligation is Unavailable.
   ```
   This preserves the authority precedence `Failed > Unavailable > Accept`
   (R0 §4.8; `overall_verdict` at `src/ownership_gate.rs:641-659`). OGA-NLL
   adds a new possible `Failed`/`Satisfied` within that matrix; it does not
   widen the Accept path.
4. `region` is never read as authority (I3); StorageDead semantics are §5 (I5);
   oracle untouched (I4); P1-B artifacts untouched (I6); baselines green (I8).
5. No `--force`, no pipeline change, no driver change, no commit, no
   certification flip.

## 9. Explicit Exclusions

| Excluded | Why |
|---|---|
| Region inference / canonical region identity | `BorrowData.region` is a stub; region provenance would require opening `SemanticArena → ArenaToMir` (separate future contract, §11) |
| DROP semantics | `DropAndContinue` presence grants no DROP-analysis power in R1; DROP stays its own obligation/path |
| DBLFREE | separate obligation; out of R1 |
| Concurrency / capture legality across calls | out of R1's storage-lifetime model |
| Legacy-oracle as authority | advisory/differential only (§12) |
| Modifying P1-B (`dataflow.rs`, `OwnershipAnalysis`, lattices) | frozen; reuse of the generic engine concept only |
| Modifying producers (`semantic_arena`, `arena_to_mir`, AST lowering) | frozen |
| P1-C snapshot changes | `GateStateSnapshot` stays derived evidence; R1 adds an obligation, not a snapshot extension |
| Any implementation/test/tree edit from THIS contract draft | design-only |

## 10. Relationship to Prior Findings (why `Failed > Unavailable > Accept` stands)

The structural reason every program is `Unavailable` today:
`owned_obligations` (`src/ownership_gate.rs:624-639`) unconditionally appends
OGA-NLL / OGA-DROP / OGA-DBLFREE as `Unavailable` (lines 635-637), and
`overall_verdict` caps at `Unavailable` whenever any obligation is
`Unavailable` (lines 651-655). A `Failed` obligation (646-650) alone produces
`Reject`. R1 changes exactly ONE of the three (`:635`) into an evaluator-driven
verdict; DROP and DBLFREE stay `Unavailable`. Accept for the whole gate remains
possible only under §8.3.

## 11. Future seam for canonical regions — NOT opened here

Documented seam, deliberately left closed:
`SemanticArena` registering canonical **region identity** for borrow facts, then
`ArenaToMir` materializing a real `BorrowData.region` from those facts. That is
a **separate, future Contract** with its own Authority/Invariants/Evidence, and
would first require an explicit decision to open the producer-frozen boundary
(`semantic_arena` / `arena_to_mir`). R1 must not read `region` as authority so
that this future contract can add region facts with zero R1 migration.

## 12. Relationship to legacy / oracle NLL

| Use | Allowed in R1 |
|---|---|
| Verdict input | ❌ NEVER |
| Differential/advisory tests (dev harnesses only) | ✅ |
| Diagnostic enrichment hints (like UAM/MOVE oracle rule) | ✅ only if NEVER vetoes the R1 verdict |
| Validation oracle for R1's liveness authority | ✅ read-only comparison, not input |
| Production path | ❌ |

Existing prior-scope artifacts: `docs/compiler/MIR_NLL_R0_CONTRACT_AND_EVIDENCE_REPORT.md`
+ its Closure Review (closed/verified; OAD-1..7 deferred) remain authoritative
for the MIR-level NLL work and are orthogonal to this gate-surface contract.

## 13. Relationship to P1-B / P1-C

- Reuse: the **generic engine concept** (`DataflowAnalysis` + `DataflowSolver`)
  carries the new analysis; P1-B's termination guarantee (finite union-lattice)
  is inherited by the new type.
- Frozen: `dataflow.rs`, `OwnershipAnalysis`, P1-B lattices, the P1-C
  `GateStateSnapshot` interface, and all producer files are untouched. AMEND-C
  ("no NLL semantics in P1-B") and AMEND-D (no authority in generic dataflow)
  remain true: NLL authority lives in the NEW module, not in P1-B.

## 14. Ground-truth anchors (verified this session, read-only)

- `src/ownership_gate.rs:101` OGA_NLL; `:138` NLL_UNAVAILABLE_REASON;
  `:242-251` ObligationStatus; `:253-263` ObligationVerdict; `:624-639`
  `owned_obligations` (NLL literal `:635`); `:641-659` `overall_verdict`;
  `:1112-1318` `evaluate_borrow` (template); `:1334` no-verdict dead path;
  `:1543-1565` 2e OGA-BORROW call block; `:1590` `owned_obligations` call seam.
- `src/mir.rs:282-298` `BorrowData` (`region` at `:286`); `:347-350`
  StorageLive/StorageDead; `:354` Drop; `:407` DropAndContinue; `:561`
  `borrows`; `:732` `build_cfg`; `:1013-1061` generic solver.
- `src/dataflow.rs:499-515` P1-B transfer (StorageLive/Dead no-op at `:511-513`,
  AMEND-C); `:617-640` P1-C snapshot types.
- Producers stubbing region: `src/ast_to_mir.rs:370`, `src/arena_to_mir.rs:2751`.
- Roadmap: `docs/compiler/decisions/OWNERSHIP_GATE_DETECTOR_ROADMAP_R0.md`
  §0 (`:10-18`), §3.2 (`:88-98`), §4 (`:124-149`).

---

**STOP — draft complete for architectural review. NO implementation, NO tests,
NO tree edit in the same window as this contract.** 🔒