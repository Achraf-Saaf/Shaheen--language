# TEAM 2 — Next-Track Exploration Report

**Authority:** Architect — *TEAM 2 — Next-Track Exploration Directive*
**Mode:** READ-ONLY exploration and evidence collection. No implementation, no build, no test execution, no
source/test/spec/contract change, no Git mutation, no GitHub write.
**Date:** 2026-10-11
**Repository toplevel:** `A:\wtd` (Git) · **compiler crate:** `A:\wtd\wtd`
**Baseline:** branch `milestone/i9.3` @ `7642a685245effb5ac69594dc9ac4ac165b52bfe`
**Object of the phase:** identify the highest-value next compiler-engineering track that can proceed
independently of the blocked GitHub migration. **Not implemented.**

---

## 1. Actual repository / worktree state (read-only)

| Item | Measured value |
|---|---|
| HEAD | `7642a685245effb5ac69594dc9ac4ac165b52bfe` |
| Branch | `milestone/i9.3` |
| `origin` | `https://github.com/GoldenCodeSaaf/wtd.git` (**PROHIBITED** destination) |
| `git status --porcelain` | **225** = 54 modified/deleted + 171 untracked |
| Stashes | 2 (`stash@{0}` WIP @ `bb9308a`, `stash@{1}` WIP @ `e4be3a5`) |
| Refs | 38 |
| Tags | `v0.6.0`, `v0.8.0-arena-parity`, `v0.9-specialization`, `v0.10-selfhost-baseline`, `v0.11-i9.3-generic-impl`, `v0.12-i9.4-diagnostic-polish`, `v0.13-c2-const-eval`, `v0.13-r2-reproducible` |

- The compiler crate lives under `wtd/` inside the same repository (toplevel `A:\wtd`); `A:\wtd\wtd\.git`
  is a gitfile, not an independent repo.
- Dirty set includes `wtd/src/arena_to_mir.rs` (local A1 narrow fix), `wtd/src/main.rs` (pre-existing
  milestone restructure to `--arena`-only + legacy fallback), `wtd/src/mir_to_ir.rs`, and others.
- Untracked set includes the SH-OWNSEC / AO-POST-AUDIT evidence artifacts, `src/ownership_gate.rs`,
  `src/dataflow.rs`, `src/detector_nll.rs`, and the `ownership_gate_e2e_halt` test.
- No files were modified by this phase. The only new artifact is this report.

---

## 2. The next unresolved compiler-engineering question

The **active, most recent comprehensive plan** is
`docs/compiler/SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01.md` (2026-10-09). It defines
**Scopes 1–9** and its own execution order:

```
6 → 2 → 9 → 1 → 4 + 3 → 5/7 → 8
```

- **Scope 6** (arena drop double-free / projection guard) is **CLOSED — RECONCILED**
  (`AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md`) — *must not be reopened*.
- The next P0 in the plan's own order is therefore **Scope 2 — Loop-sensitive ownership dataflow**.

**The unresolved question:**
> On the Arena path, are use-after-move violations caused by loop **back-edges** (re-move on a later
> iteration) detected and enforced — and under which rule: a **conservative loop-move rejection**, or a
> **single-execution** reasoning that documents the accept?

**Why it is unresolved (retained evidence, not re-run):**

- `SH-AUDIT-OWNSEC-02` + plan §5 **GAP-01**: "Loop/CFG-sensitive move tracking" = **CONFIRMED DEFECT**
  (arena enforcement). Anchors: `ownership_pass.rs:561-569, 729-745` (loop body visited once).
- Plan §2.3 / §3 **N2**: the Arena `OwnershipPass` validated loop re-moves *and* string moves with **no
  diagnostic** (`✅ تحليل الملكية ناجح!`) in every crash case.
- Legacy **rejects** the same programs (`[errorE40001] Use of moved value`), Arena **accepts** —
  a confirmed Default/Arena divergence (N4; L1/L2 vs A1/A2).
- `sh_ownsec_01_adversarial` remains `33 passed / 3 failed`; the loop fixture
  `ownsec_10_move_in_loop_body_rejected` is one of the three retained failures.

---

## 3. Established facts vs hypotheses (not conflated)

**Established facts (with evidence anchors):**
1. Scope 6 is closed/reconciled; its projection guard only *adds a producer* into the pre-existing
   `lower_errors` gate (`arena_to_mir.rs` reject ~1072-1078) — no new enforcement path (`CLOSURE-RECONCILIATION-01` §2-§3).
2. D1 CLOSED/FROZEN; D2 CLOSED (commits `9f5fd3b`, `7642a68`); A1 implemented locally but
   **CLOSED/FROZEN** (entry-name spelling `رئيسيه`), narrow fix in `arena_to_mir.rs` — *not reopened*.
3. The Arena loop re-move gap is a **runtime/enforcement** defect, independent of drop scheduling.
4. R1 (`ARCHITECTURE_PROGRESS_REVIEW_R1`, 2026-09-26) names **I11 Identity-Based Compiler Transition**
   as the *architectural* bottleneck (212 `HashMap<String,…>` in semantic decision paths) — a separate
   axis, not part of the ownership scope set.
5. `sh_soundness_audit.rs:243` is vacuous (`|| true`), hiding 27 of 52 findings (plan N6/GAP-14).

**Hypotheses / unverified claims (must not be treated as facts):**
1. The exact runtime semantics of a loop re-move "single-execution" is **unproven** — whether the current
   accept is unsound or merely conservative is **an architectural decision**, not a fact.
2. Root-cause line anchors from prior sessions may have shifted (plan §11: re-verify before dependent work).
3. The precise non-guard cause of the `b23` codegen flip (CLOSURE-RECONCILIATION U1) is unpinned; it is
   unrelated to Scope 2 but shows codegen evidence in the tree is still moving.
4. I11's actual completion cost and its interaction with the frozen Ownership set are not yet scoped here.

---

## 4. Dependency map (do not conflate these tracks)

| Track | Status | Relationship to the recommended track (Scope 2) |
|---|---|---|
| **A1** — Arena entry-point name | CLOSED / VERIFIED / FROZEN | **Independent.** Entry-name/mangling only; not touched, not needed by Scope 2. |
| **Scope 6** — drop double-free / projection guard | CLOSED / RECONCILED | **Independent by design** (plan §6 Scope 2: "None; independent of Scope 6"). Drop scheduling ≠ loop dataflow. Not reopened. |
| **S1** — MIR→IR cast reconciliation (AO-POST-AUDIT) | UNAUTHORIZED / separate | **Independent.** Emitter conversion-legality policy; different layer (`mir_to_ir.rs`), different symptom class. Scope 2 does not need it and must not absorb it. |
| **Scope 2** — loop-sensitive ownership dataflow | OPEN (next P0) | **This is the recommendation.** It is the next item in the plan's own order after the closed Scope 6. |
| **GitHub migration** | BLOCKED (no writes authorized) | **Orthogonal.** Scope 2 is a purely local compiler track; it neither depends on nor unblocks the migration. |

Cross-links worth recording:
- **Scope 1** (ownership gate authority / diagnostic termination) **depends on Scope 2** for its verdict
  classes (plan §7: `Scope 1 ← Scope 6+2 verdict classes`). It is the highest-leverage *dependent* track,
  but the plan sequences it **after** Scope 2 for that reason.
- **Scope 4** (borrow / Default-Arena parity) depends on **1 + 2 + 3** → not independent yet.
- **Scope 9** (test integrity, de-vacuous harness) has **No prerequisites** and may run **in parallel**;
  it unblocks Scope 1 and Scope 5.
- **I11 (identity transition)**, **M2 (generics core)**, **F-01** (`Result` `==`), **F-02** (ة/ه fold) are
  real but **different axes**; none is the next P0 of the active safety plan, and M2 is I11-blocked.

---

## 5. Recommendation — one next track

### Recommended: **Scope 2 — Loop-Sensitive Ownership Dataflow (Arena path)**

**Why this and not another:** it is the **next P0** in the active plan's own order after the closed
Scope 6; it is **explicitly independent of Scope 6**; it is **independent of A1, S1, and the migration**;
and it is a **confirmed soundness/enforcement defect** with pre-agreed acceptance criteria. Choosing it
does not reopen any frozen track and does not entangle the blocked migration.

| Field | Definition |
|---|---|
| **Scope** | Detect back-edge / iteration-2 use-after-move on the Arena path in `ownership_pass.rs` (loop body currently visited once), and enumerate the loop analysis state rules. Primary files: `wtd/src/ownership_pass.rs` (+ read-only inspection of `semantic_arena.rs` move facts). |
| **Authority** | Chief Architect (`SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01`). **Implementation requires explicit authorization** and one recorded rule decision (below). The plan is currently read-only / no implementation authorized. |
| **Invariants** | INV-MEM-05 (loop-sensitive ownership dataflow). Do **not** change runtime loop semantics. Do **not** touch drop scheduling (Scope 6) or the emitter (S1). Preserve the M1 executable path as regression anchor. Ownership Gate and its frozen producers remain untouched except the specific loop-dataflow surface authorized. |
| **Exclusions** | Drop/double-free (Scope 6); MIR→IR conversion policy (S1); entry-name/mangling (A1); legacy NLL/borrow rewrite (Scope 4); new ownership algorithms beyond loop dataflow; Option `<عدد>` Copy contract (Scope 3, separate ADR). |
| **Evidence requirements** | Fresh driver E2E on **both** paths for `v01`/`v02` and equivalents (Arena: ≥1 `UseAfterMove` + **non-zero exit** without `--force`; Legacy parity: `E40001`). Ratified disposition of `ownsec_10_move_in_loop_body_rejected`. Keyword-drift-corrected probes for break/continue/nested loops. `ownership_gate_e2e_halt` driver-level assertion. Fingerprinted binaries + retained logs; no stale artifacts. |
| **Acceptance criteria** | `v01`/`v02` produce ≥1 `UseAfterMove` diagnostic and non-zero exit on `--arena` when `--force` is absent; the arena/legacy verdict classes agree on the loop corpus; `ownsec_10` disposition is recorded (reject-per-conservative-rule **or** documented accept); zero regression on unrelated suites; every claim linked to a fresh artifact. |
| **Immediate decision required** | Ratify the rule: **conservative loop-move rejection** vs **single-execution reasoning** (plan §6 Scope 2, F-13). |

**Strong runner-ups (not the single next track):**
- **Scope 1 — Ownership gate authority / termination:** highest *leverage* (a program with 3 `UseAfterMove`
  errors currently compiles and runs with exit 0, plan N3), but it **depends on Scope 2's verdict classes**
  and on Scope 9; the plan sequences it after Scope 2.
- **Scope 9 — Test integrity (de-vacuous soundness harness):** No prerequisites and may start **in
  parallel**; it is an enabler, not the primary next *engineering* track.
- **I11 — Identity-Based Compiler Transition:** the strongest *architectural* candidate
  (R1's explicit recommendation), independent of all named tracks, but it is a milestone-sized effort
  awaiting a leadership decision and it is a different axis from the active safety plan.
- **S1 — MIR→IR cast reconciliation:** correctly deferred by D2; needs a policy decision first; it is a
  distinct emitter track and must not be merged into Scope 2.

---

## 6. Can the proposed track proceed without implementation or authorization changes?

**No — not to implementation.** Scope 2 is defined *inside* a plan that is explicitly
"READ-ONLY INVESTIGATION AND PLANNING — implementation authorization: NONE", and the scope itself carries
`Approval required: YES` (conservative loop-move rule vs single-execution). Proceeding therefore needs
**one new, narrowly scoped authorization** plus **one recorded architectural rule decision**.

**What *can* proceed now, read-only:** the rule/contract decision itself — ratifying the loop-move
semantics and the diagnostic/termination expectation — using the existing evidence (`ownsec_10`, `v01`/
`v02`, L1/L2, GAP-01, N2) with **no source, test, build, Git, or GitHub change**. That decision is the
gate to authorize the (separate) implementation phase.

---

## Appendix — Evidence index (all read-only)

- `docs/compiler/SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01.md` — scopes 1–9, GAP matrix, order `6→2→9→1→…`, §6 Scope 2, §7 dependencies, §8–§10 acceptance/verification.
- `docs/compiler/AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md` — Scope 6 CLOSED/RECONCILED; guard adds no enforcement path.
- `docs/compiler/SH-AUDIT-OWNSEC-02-evidence-triage.md` — original triage (GAP-01 … GAP-14).
- `docs/compiler/ARCHITECTURE_PROGRESS_REVIEW_R1.md` — I11 recommendation; M2/M3 blocked by I11.
- `docs/compiler/AO-POST-AUDIT-04-type-propagation-decision-and-plan.md` — D1/D2/S1/A1 separation; S1 deferred.
- `docs/compiler/GLOBAL_GAP_MATRIX.md` (at `docs/`) — F-01 (`Result` `==`), F-02 (ة/ه), L-01…L-08.
- `docs/compiler/decisions/ROADMAP.md`, `.../ROADMAP_RESET_2026-08-15.md`, `.../FEATURE_LIFECYCLE.md` — feature-cycle context (I9.3/I9.4/C2 closed).
- Git (read-only): `git log --oneline -40`, `git status --porcelain`, `git stash list`, tags/branches.

**Preservation statement:** no source, test, specification, contract, or Git state was modified; no build
or test was run; no GitHub write occurred; all pre-existing dirty and untracked files are preserved. The
only artifact created is this report.

*STOP — Awaiting architectural review. No implementation performed or authorized.*
