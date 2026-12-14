# SH-OWNSEC — SCOPE 1 AUTHORITY RECONCILIATION ADDENDUM 01

Date: 2026-10-11
Phase: S1-A Read-only Contract / Authority Reconciliation
Status: **READ-ONLY RECONCILIATION — NO IMPLEMENTATION AUTHORIZED**
Basis: `A:\wtd` worktree @ `milestone/i9.3` @ `7642a685245effb5ac69594dc9ac4ac165b52bfe`; HEAD `wtd/src/main.rs` = 883 lines (LF), working `wtd/src/main.rs` = 2508 lines.
Sits beside: `docs/compiler/SH-OWNSEC-SCOPE1-AUTHORITY-REVIEW-01.md` (unchanged by this document).

Method: source, contract, and test text were read statically only. **No build, no test, no probe, no executable run, no Git mutation.** Every "observed" statement is a static source/contract fact; every "verified" statement is marked as **inferred** where no execution backs it. Nothing in this document modifies the freeze, `src/ownership_gate.rs`, the Scope 1 report, the Scope 2 artifacts, the specifications, the tests, or any other existing file.

Scope 2 remains **RATIFIED AT RULE LEVEL**; Scope 2 implementation remains **NOT AUTHORIZED**. Scope 1 implementation remains **NOT AUTHORIZED**. This addendum selects **no** mechanism and authorizes **no** phase.

---

## 0. Reconciliation question

The S1 authority review established that the **declared** Ownership-Gate authority and the **observed** driver are inconsistent. This addendum answers four narrower questions, on evidence:

1. Is `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` a candidate, ratified, frozen, or internally inconsistent?
2. Do the freeze's `CURRENTLY IMPLEMENTED` / file:line claims reproduce against the current tree — and which are static inferences rather than executed behavior?
3. Do `OwnershipForward`, `ctx.ownership_gate_report`, and the Gate verdict have any production consumer?
4. What is the minimal, dependency-ordered set of prerequisites, and what authority resolves each?

---

## 1. Authoritative contract status

### 1.1 Claims found in the record

| Claim | Source | Exact text / basis |
|---|---|---|
| R0 is a **candidate**, not ratified | `decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md:4` | `Status: **R0 FREEZE CANDIDATE — not ratified**` |
| R0 is **ACTIVE** | same, `:50` | ledger row `R0 Contract Freeze | ACTIVE (this document)` |
| R0 is **FROZEN** (basis of a later contract) | `decisions/OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md:6` | `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md (**FROZEN**, accepted 2026-09-20)` |
| R0 is **FROZEN**, but the freeze is **pending** | `decisions/OWNERSHIP_GATE_UAM_CONTRACT_R0.md:4` and `:7` | `:4` `ACCEPTED WITH MANDATORY AMENDMENTS (lead decision 2026-09-20) — amendments 1–5 applied; pending R0 FREEZE (no Execution Gate opened)`; `:7` lists `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md (**FROZEN**)` |
| R0 is **FROZEN** | `decisions/OWNERSHIP_GATE_UAM_CONTRACT_AND_EVIDENCE_R0.md:6`; `decisions/OWNERSHIP_GATE_UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md:8`; `decisions/OWNERSHIP_GATE_DETECTOR_ROADMAP_R0.md:6` | `Bases (FROZEN): OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (and equivalents) |
| Gate is **closed / verified / frozen** | `docs/compiler/ARCHITECTURE_PROGRESS_REVIEW_R0.md:78` | `Ownership Gate (M6) | **closed / verified / frozen** | … 88/88 gate, e2e halt battery green` |
| Verdict authority is assigned to the Gate | `docs/compiler/SH-OWNSEC-SCOPE2-BACK-EDGE-OWNERSHIP-CONTRACT-01.md:369-371` | `§11.3 … a frozen-candidate gate-centric contract … assigns the use-after-move **verdict authority to the Gate**` |

### 1.2 Reconciliation

- **No document in the repository records a ratification decision for `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` itself.** The only status label authored *inside* the document is `:4` **"FREEZE CANDIDATE — not ratified"**; its own ledger `:50` records **"ACTIVE"**. Every "FROZEN" label is asserted by a *downstream* document that cites R0 as its basis — i.e., the downstream documents inherited an assumed status rather than citing a ratification record.
- That assumption is **self-contradicted** by `OWNERSHIP_GATE_UAM_CONTRACT_R0.md`, whose header (`:4`) says the freeze is **pending** while its basis list (`:7`) calls it **FROZEN**.
- The freeze's own governance makes ratification a *precondition*: `:301` "**After ratification**, Team 1 reviews this document **against the code** … before any implementation contract is drafted." A later implementation contract *does* exist (`OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md`) and calls R0 frozen, so the downstream sequence advanced **as if** ratification had occurred — but the review handoff of `:301` is not evidenced as having been executed against the current tree (see §3).

**Finding (CONFLICT-EXPLICIT):** R0 is **internally inconsistent and de facto treated as frozen downstream, but never formally ratified in the record.** It is *not* cleanly "candidate", *not* cleanly "frozen". The authority that can resolve it is the **architectural lead** (the role that issues `APPROVED / RATIFIED / FROZEN` decisions — the pattern is exhibited by `decisions/OWNERSHIP_GATE_DBLFREE_CONTRACT_APPROVED_RATIFIED_FROZEN.md` and by the "lead decision" language in the UAM contract). No non-lead reading may presume ratification.

---

## 2. Status matrix — every conflicting authority / freeze claim

Class legend: **CONFLICT** = two authority sources disagree · **STALE-CITE** = claim held a line range that does not exist in the current source · **CONTRADICTED** = current source shows the opposite · **CONSISTENT** = declared and observed agree · **PARTIAL** = satisfied at module level, absent at driver level.

| ID | Claim (as written) | Declared at | Observed / counter-evidence | Class | Authority to resolve |
|---|---|---|---|---|---|
| F-01 | R0 freeze is a non-ratified candidate vs FROZEN downstream | `FREEZE_R0.md:4`, `:50` vs `IMPLEMENTATION_R0.md:6`, `UAM_R0.md:7` | §1 above; no ratification record exists | **CONFLICT** | Architectural lead |
| F-02 | Gate "registered and run first (`main.rs:830,845`)" | `FREEZE_R0.md:74` | `main.rs` has **zero** gate symbols (see §3); `register_default_pipelines` `manager.rs:223-237` omits it; HEAD `main.rs` is 883 lines, working is 2508 — neither has `:830/:845` gate wiring | **CONTRADICTED** | Lead + implementation authorization |
| F-03 | "Reject fatal in driver (`main.rs:853-855`)" | `FREEZE_R0.md:74`, `:145` | No gate Reject path in driver; the only driver hard-exit is the **legacy `session.diagnostics.has_errors()`** gate at `main.rs:2117-2133` (guarded by `use_force`, `:785`) | **CONTRADICTED** | Lead + implementation authorization |
| F-04 | Verdict term is `oracle_valid && oga_07_count == 0` (`ownership_gate.rs:311`) | `FREEZE_R0.md:74`, `:120`, `:127`, `:190` | Current verdict is `overall_verdict` `:966-980` = **Failed > Unavailable > Accept**, with **no oracle term**; `oga_07_count` is only one obligation input (`:3170-3171`); `oracle_valid` symbol **does not exist** (`oracle_consulted:false` is a report field only, `:440`) | **STALE-CITE + CONTRADICTED** (module now satisfies AC-1) | Lead (re-verify) |
| F-05 | "Unavailable maps to `PassResult{success:true, warnings}` (`:361-371`) and prints ACCEPT (`main.rs:846-847`)" | `FREEZE_R0.md:115`, `:182`, `:214` | Current: `GateVerdict::Unavailable` → `PassResult{ success:false, errors:["NO VERDICT (OGA-SUSPEND)…"] }` at `ownership_gate.rs:3305-3317`; no driver ACCEPT-for-gate banner exists | **STALE-CITE + CONTRADICTED** (module now satisfies AC-3) | Lead (re-verify) |
| F-06 | Six fence sites (`ownership_gate.rs:230/311/225-229/326-332/382-385`; `main.rs:692-715`) | `FREEZE_R0.md:126-131` | `:230`/`:311` oracle term absent; replay scaffolding (`set_type_props`/`set_node_type_ids`/`set_spans`/`run`) **not present** in the gate module; `requires()` `:3321-3326` advertises only provenance + shipping MIR (**no replay claim** → site 5 closed); current `main.rs:692-715` = `--health-dashboard`, **not** an oracle run | **STALE-CITE** (citations invalid); site 5 evidently closed, others unverifiable from the cited text | Lead (re-verify) |
| F-07 | `OwnershipPass` is "ORACLE / DIFFERENTIAL ONLY … never consulted for the production verdict" | `FREEZE_R0.md:39`, `:119` | The driver's **only** ownership analysis is `OwnershipPass` (`main.rs:1373-1419`); its result is printed (`license.valid()` advisory, `:1405`) and never halts. The declared *sole* authority (Gate) is absent | **CONFLICT** | Architectural lead (this is the core S1 question) |
| F-08 | §5: use-after-move is "NOT Gate-owned: oracle-only, folded through `oracle_valid`" | `FREEZE_R0.md:209` | Gate now declares `OGA-UAM`/`OGA-UAM-USE`/`OGA-UAM-FALSE-MOVE` … (`:90-127`) and an OGA-UAM obligation; the §5 row is stale | **STALE-CITE + CONTRADICTED** | Lead (re-verify) |
| F-09 | §5: tri-state "NOT established as a proper channel; Unavailable currently success:true" | `FREEZE_R0.md:214` | Module: tri-state + Unavailable≠success are now present (`:966-980`, `:3305-3317`). Driver: no channel is consumed (AC-2 absent) | **PARTIAL** (module done, driver open) | Lead + implementation authorization |
| F-10 | §9: provenance chain "fully wired on main.exe (record → materialize → verify → **hard exit**)" | `FREEZE_R0.md:260` | Proof of "verify" lives in the Gate, which the driver does not run; the driver's only hard exit is the legacy MIR/NLL diagnostics gate (`main.rs:2117-2133`), which is not the Gate | **CONTRADICTED** | Lead (re-verify) |
| F-11 | "one-MIR identity asserted `main.rs:866-870`" | `ARCHITECTURE_PROGRESS_REVIEW_R0.md:76` | HEAD `main.rs` = 883 lines with no such assertion; working `main.rs` = 2508 lines with no gate/none-MIR assertion; `:866-870` does not host it | **STALE-CITE** | Lead (re-verify) |
| F-12 | "88/88 gate, e2e halt battery green" | `ARCHITECTURE_PROGRESS_REVIEW_R0.md:78` | `AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md` records `ownership_gate_e2e_halt` at **1 passed / 3 failed** (baseline and current) and "**the gate never rejected**"; the test is **untracked** | **CONTRADICTED** | Lead (re-verify) |
| F-13 | Gate "Runs main.rs:844, :865"; "Gate first: `run_pass("ownership-gate")` (`:865`)"; verdict-render "`main.rs:899-936`" | `DBLFREE_R0_CONTRACT_AND_EVIDENCE_REPORT.md:38,112,214`; `DROP_R0_…:36`; `BORROW_IMPLEMENTATION_REPORT_R0_CLOSURE_REVIEW.md:97-98` | No `run_pass("ownership-gate")` anywhere in `src/`; no verdict-render site; cited ranges do not match either `main.rs` revision | **STALE-CITE + CONTRADICTED** | Lead (re-verify) |
| F-14 | UAM loop handling is **decline-only** (Unavailable), yet Scope 2 requires a **Reject** on a reachable back-edge re-move | `UAM_CONTRACT_R0.md:123-129` (§7) vs `SH-OWNSEC-SCOPE2-…-CONTRACT-01.md` (BACK-EDGE-PRECISE rule) | The frozen UAM contract cannot, as written, express the Scope 2 Reject for edge-dependent/loop cases; plus the shipping carrier is absent ⇒ `Unavailable` regardless | **CONFLICT (cross-contract)** | Lead / contract amendment decision |
| F-15 | §4.11 tri-state channel "mechanism selected at implementation" | `FREEZE_R0.md:184` | A mechanism is already **partially realized in-tree**: `PassContext.ownership_gate_report: Option<GateReport>` (`pass_manager/context.rs:33-36`), written at `ownership_gate.rs:3292`, but **no production reader** | **PARTIAL** | Lead (confirm/ratify) + implementation authorization |
| F-16 | `--force` at `main.rs:392`; only suppresses `exit(1)` at `:853-855`; skip-validation pattern `:872-875` | `FREEZE_R0.md:144-147` | Working tree: `use_force` is bound at `main.rs:785`; suppression sites are `:1351, :1539, :1573, :1601, :1675, :1733, :2127, :2195, :2257, :2325` — none gate-related | **STALE-CITE** | Lead (re-verify) |

No row resolves by assumption. Every **CONFLICT** row needs a lead/contract decision; every **STALE-CITE**/**CONTRADICTED** module row needs a documented re-verification, not a silent edit.

---

## 3. Declared vs observed — exact evidence

### 3.1 What the contract declares (as-built column)

The freeze's `CURRENTLY IMPLEMENTED` statements assume the Gate is registered/run/consumed in `main.rs` at `:830`, `:845`, `:846-847`, `:853-855`, `:864`, `:883-902`, `:899-936`, `:943` (`FREEZE_R0.md:74,115,137-140,145`), with helper symbols in `ownership_gate.rs` at `:230`, `:311`, `:225-229`, `:361-371`, `:382-385`, `:358`, `:140`.

### 3.2 What the current source demonstrably contains

- **Module is compiled and declared:** `src/lib.rs:161` — `pub mod ownership_gate;`. The Gate *builds*.
- **Gate types exist:** `GateVerdict` `ownership_gate.rs:357`; `GateReport` `:433`; `PipelineAction` `:988`; `OwnershipForward` `:546`; `impl Pass for OwnershipForward` `:3279`, `fn name` → `"ownership-gate"` `:3281`.
- **Gate logic is oracle-free:** `overall_verdict` `:966-980` (Failed > Unavailable > Accept); `oracle_consulted: false` is a report stamp `:440`; no `oracle_valid` symbol exists.
- **Gate Pass publishes a channel and maps tri-state correctly:** `run_pass` writes `ctx.ownership_gate_report = Some(report.clone())` `:3292`; `Accept → PassResult::ok()` `:3294`; `Reject → success:false` `:3295-3301`; `Unavailable → success:false` + `"NO VERDICT (OGA-SUSPEND)…"` `:3305-3317`.
- **Gate `requires()` advertises authority inputs only:** `:3321-3326` = canonical provenance (RES-5) + shipping MIR. No replay claim.
- **No production registration:** `pass_manager/manager.rs:223-237` (`register_default_pipelines`) registers canonicalize/validation/const-fold/dce/copy-prop/mir-to-ir/gvn/licm and the validation/canonicalize/optimize/full pipelines — **the gate pass is not among them**. `pass_manager/mod.rs:239-251` (`create_full_pipeline`) likewise omits it.
- **No production consumer:**
  - `ctx.ownership_gate_report` is declared `pass_manager/context.rs:33-36`, initialized `None` `:53`, written `ownership_gate.rs:3292`, and read **only** at `ownership_gate.rs:3445` — inside the `#[cfg(test)]` helper `run_gate_pass` (`:3433-3449`). **No driver reader.**
  - `pipeline_decision` / `PipelineAction` occur **only** in `ownership_gate.rs` (definition `:988-1013`; tests `:4017-4043`, `:5078-5121`). **No driver call.**
  - The driver's sole ownership analysis is `OwnershipPass` (`main.rs:1373`, fed `set_type_props` `:1377`, `set_node_type_ids` `:1387`, `run` `:1403`), consumed only for an advisory print (`:1405-1419`). It never halts.
- **The only driver hard-exit that resembles "Reject fatal"** is the **legacy** MIR/NLL diagnostics gate `main.rs:2117-2133` (`if session.diagnostics.has_errors() { … if !use_force { std::process::exit(1) } }`). This is distinct from the Ownership Gate.

### 3.3 Static inference vs executed behavior

- All §3.2 statements are **static source-reading facts** (grep + read), **not** executed behavior. This addendum ran no compiler and observed no runtime.
- The **absence** of a production consumer is a *static inference* that is nonetheless dispositive: symbol search across `src/` returns no gate invocation in the driver, and `pass_manager` never registers the pass. There is no path by which the Gate verdict could reach driver control flow.
- The gate module's tests (`:4017`, `:5078`) *infer* that `pipeline_decision` behaves per contract; whether that behavior is reachable in a shipped binary is **not** shown and is currently **not** reachable (unregistered).
- Corroboration that is independent of this addendum: `AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md` records that between HEAD and the working tree the driver was restructured (arena-always → arena-only-with-`--arena` + legacy fallback), and that the e2e halt test **fails because the gate never rejected** — consistent with §3.2.

### 3.4 Consumer verdict (direct answer to the required question)

| Symbol | Production consumer? | Evidence |
|---|---|---|
| `OwnershipForward` (the Gate pass) | **No** | Not registered (`manager.rs:223-237`; `mod.rs:239-251`); never invoked in `main.rs` |
| `ctx.ownership_gate_report` | **No** | Written `:3292`; read only in the test helper `:3445` |
| `GateReport.verdict` | **No** | No driver read; `pipeline_decision` never called outside tests |
| `pipeline_decision` / `PipelineAction` | **No** | Occur only in `ownership_gate.rs` (definition + tests) |
| `OwnershipPass` (declared oracle) | **Yes, but advisory only** | `main.rs:1373-1419`; result printed, never halts |

Consequence: on the current shipping path the declared sole authority (Gate) has **no consumer**, and the declared oracle (`OwnershipPass`) is the only ownership analysis present — the inverse of the freeze's §1 rule (`:37-39`).

---

## 4. Prerequisites map (no mechanism selected)

Type legend: **CD** = contract/architecture decision (must be resolved by the lead/contract authority) · **ID** = implementation-design question (resolved only after authorization) · **RV** = read-only re-verification / correction.

| ID | Prerequisite | Type | Authority needed | Evidence / basis | Depends on |
|---|---|---|---|---|---|
| P-1 | Resolve `FREEZE_R0` status (ratify, or declare superseded by the accepted contract family) | CD | Architectural lead | `FREEZE_R0.md:4`,`:50` vs downstream "FROZEN" claims | — |
| P-2 | Decide **enforcement authority** for the ownership verdict on the driver path (Gate, as declared, vs `OwnershipPass`, as observed) | CD | Architectural lead | §3.4; `FREEZE_R0.md:37-39`; `main.rs:1373` | P-1 |
| P-3 | Producer-scope authorization for `arena_to_mir` move carriers (so `OGA-UAM` can leave `Unavailable`) | CD (scope authorization) | Architectural lead | `UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md:4` ("**NOT an implementation authorization**"), `:13` (frozen producers) | P-2 |
| P-4 | Reconcile Scope 2 back-edge **Reject** with UAM loop handling **decline-only** | CD (contract amendment) | Architectural lead | `UAM_CONTRACT_R0.md:123-129`; Scope 2 contract BACK-EDGE-PRECISE rule | P-2, P-3 |
| P-5 | Register `OwnershipForward` and consume `ctx.ownership_gate_report.verdict` on the shipping path | ID | Implementation authorization | `FREEZE_R0.md:191` (AC-2), `:194` (AC-5); §3.2 | P-1, P-2 |
| P-6 | Tri-state **semantics** (frozen) vs channel **mechanism** (impl) | CD (semantics) + ID (mechanism) | Lead for semantics; impl for mechanism | `FREEZE_R0.md:184`; `context.rs:33-36` | P-2 |
| P-7 | One-MIR rule asserted; six fence sites closed/verified | CD (requirement) + ID (edits) | Lead accepts re-verification | `FREEZE_R0.md:102-105`, `:126-131`; §3.2 | P-5 |
| P-8 | `--force` semantics (demote halt only; never bypass evaluation; never convert Reject/Unavailable to ACCEPT) | CD (requirement) + ID | Lead | `FREEZE_R0.md:144-147`, `:197` (AC-8); `main.rs:785` | P-5 |
| P-9 | Acceptance criteria AC-1…AC-10 certified | CD (acceptance) | Architectural lead | `FREEZE_R0.md:190-199` | P-5…P-8 |
| P-10 | Re-verify and correct the freeze family's file:line claims against the current tree | RV | Team-1 review → lead acceptance | `FREEZE_R0.md:301` (§12 handoff) | P-1 |
| P-11 | Re-ratify `ownsec_10` certification | CD (certification) | Certification authority | Scope 2 adjudication A2 | (Scope 2 axis; noted) |

### 4.1 Contract decisions vs implementation-design questions

**Contract / architecture decisions (require the lead; not resolvable by code):**
- P-1 freeze status; P-2 enforcement authority; P-3 producer-scope authorization; P-4 Scope 2 ↔ UAM loop contradiction; P-6 tri-state **semantics**; P-7 fence-set closure as a *requirement*; P-8 `--force` rule; P-9 acceptance criteria; P-10 ratification of corrected citations; P-11 certification re-ratification.

**Implementation-design questions (answerable only after the above are decided and implementation is authorized):**
- The exact channel mechanism (reuse `ownership_gate_report` vs a new `PassResult` outcome) — the field exists but the choice was never ratified (P-6).
- Where to register/invoke the pass and where to read the verdict.
- Which `arena_to_mir` sites emit move carriers and by what algorithm (P-3).
- The CFG/back-edge predicate encoding and whether it lives in `OGA-UAM` or a new obligation (P-4).
- The concrete edits for the six fence sites and the one-MIR assertion.
- The regression-corpus design for `v01`/`v02`-style reject fixtures and single-iteration accept controls.

### 4.2 Contract-versus-mechanism boundary (explicit)

The freeze already **fixes the semantics** (three verdicts; Unavailable never success; Reject halts pre-optimization; `--force` demotes only). The freeze **explicitly leaves the channel mechanism to implementation** (`:184`). Therefore the "how the verdict reaches the driver" choice is an **implementation-design** question, but the *promise that such a channel exists and is authoritative* is a **contract** decision — and on the current tree that promise is unfulfilled (§3.4).

---

## 5. Minimal dependency order for future work

Read downstream-to-upstream. Nothing below is authorized by this document.

1. **P-1 — Resolve freeze status.** (No dependency.) A lead decision: ratify R0, or declare it superseded by the accepted obligation-contract family. Until resolved, every "FROZEN" basis line is an unratified assumption.
2. **P-10 — Read-only re-verification of the freeze family's file:line claims** against the current tree (the `:301` §12 handoff), producing a correction list. (Depends on 1 for authority to amend the record.)
3. **P-2 — Decide the enforcement authority** for the ownership verdict on the driver path. (Depends on 1.) This is the central S1 decision; it is a contract/architecture decision, not code.
4. **P-6 — Ratify tri-state channel semantics / confirm the mechanism choice.** (Depends on 2.)
5. **P-3 / P-4 — If (and only if) the Gate is chosen:** authorize the producer-scope move carriers, and reconcile the Scope 2 back-edge rule with UAM's decline-only loop handling. (Depends on 2.) P-4 is the load-bearing cross-contract item for Scope 2 enforcement.
6. **P-5 — Implementation authorization**, then register/consume the Gate (P-5), close the fence set and one-MIR assertion (P-7), and implement `--force` (P-8). (Depends on 1–5; separately authorized.)
7. **P-9 — Certify AC-1…AC-10.** (Depends on 6.)
8. **P-11 — Re-ratify `ownsec_10`.** (Scope 2 axis; depends on the enforcement decision of 3–5.)

Scope 2's rule-level ratification is independent and closed; Scope 2 *enforcement* is contingent on this chain (specifically P-2 → P-3/P-4).

---

## 6. Blockers and the authority needed to resolve each

| Blocker | Nature | Authority needed to clear | Notes |
|---|---|---|---|
| Freeze R0 has no ratification record and is self-contradictory (`:4` vs `:50` vs downstream "FROZEN") | Record/authority gap | Architectural lead | Blocks any downstream "frozen basis" reliance |
| Declared sole authority (Gate) has no production consumer; declared oracle (`OwnershipPass`) is the only analysis present | Authority/architecture gap | Architectural lead | The core S1 question; not resolvable by code |
| `OGA-UAM` is `Unavailable` on the shipping path (no move carriers); Scope 2 needs `Reject` | Cross-contract / producer-scope | Lead: (a) contract reconciliation, (b) producer-scope authorization | `arena_to_mir`/`semantic_arena` are frozen producers |
| Freeze family's file:line claims do not reproduce (stale citations; `main.rs:692-715` = `--health-dashboard`) | Evidence integrity | Team-1 review → lead acceptance | Read-only correction pass; no source edit |
| Tri-state channel field exists but is unwired and unratified | Contract + design | Lead (semantics) then implementation authorization (mechanism) | `context.rs:33-36` |
| `ownership_gate_e2e_halt` is untracked and fails (gate never rejects) | Certification | Lead + implementation authorization | Corroborated by S6 closure reconciliation |
| GitHub admin gate (migration axis) | External admin | Repo owner/admin | Unchanged; out of Scope 1/2 |

---

## 7. Recommendation for the next permissible phase (no implementation)

**Recommended next phase — S1-B: Lead Authority & Status Decision (read-only, contract-level).**

Content, and nothing beyond it:

1. A single lead decision resolving **P-1** (ratify `FREEZE_R0`, or declare it superseded) — citing that the record contains no ratification and that `UAM_R0.md:4` calls the freeze pending.
2. A lead decision resolving **P-2** (the enforcement authority for the ownership verdict) — the declared Gate vs the observed `OwnershipPass`.
3. Direction to perform the read-only **P-10** re-verification pass (correction list, no source edits).
4. If the Gate is chosen: a decision on **P-4** (Scope 2 ↔ UAM loop reconciliation) and an explicit statement of whether **P-3** producer-scope authorization is granted — both as decisions, not code.

**Explicitly not recommended at this time:** registering the Gate, emitting move carriers, editing any fence site, or starting Scope 2 implementation — all remain unauthorized pending S1-B and a separate explicit implementation authorization.

**Do not reopen:** AO04–AO10, A1, Scope 6, S1 (already closed/verified), or start Scope 9 / a new track. This addendum reopens nothing; it classifies the status of existing claims and names the authority required.

---

## 8. Exclusions honored

No source, test, fixture, specification, frozen contract, or existing contract was modified. No build, test, probe, or executable was run. No staging, commit, reset, stash, branch/remote change, or GitHub write was performed. All existing dirty/untracked work, stashes, refs, and worktrees were preserved. Scope 2 implementation, Scope 9, and unrelated tracks were not begun. This addendum selects no mechanism.

---

**Terminal state:** `AUTHORITY STATUS RECONCILED OR CONFLICT EXPLICIT / PREREQUISITES TRACEABLE / IMPLEMENTATION NOT AUTHORIZED / STOP`
