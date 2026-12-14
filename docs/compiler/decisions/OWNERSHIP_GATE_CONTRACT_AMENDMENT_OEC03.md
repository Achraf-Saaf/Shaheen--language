# SHAHIN — OEC-03
# OWNERSHIP GATE CONTRACT AMENDMENT (PROPOSAL ONLY)

| Field | Value |
|---|---|
| Artifact | OEC-03 Ownership Gate Contract Amendment (proposal) |
| Authority | Architectural Lead |
| Authorization | CONTRACT-ONLY. One new documentation artifact. No source/test/spec edits. No implementation. No build/test. No Git writes. |
| Baseline branch | `milestone/i9.3` |
| Baseline HEAD | `7642a685245effb5ac69594dc9ac4ac165b52bfe` |
| Amends (by reference only) | `docs/compiler/decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (`FREEZE_R0`) |
| Status of this document | **PROPOSAL ONLY — NOT RATIFIED. Does not modify, supersede, or freeze `FREEZE_R0`.** |
| Evidence discipline | Each claim is labeled `OBSERVED`, `INFERRED`, or `UNAVAILABLE`, and is tagged as `HEAD`, `WORKTREE`, or `INTENDED`. |

**Evidence-class legend**

- `OBSERVED` — read directly from source, git object, or recorded evidence file in this session.
- `INFERRED` — a static conclusion drawn from `OBSERVED` source without a build or run.
- `UNAVAILABLE` — requires a build/test/run that was not authorized.

**State legend**

- `HEAD` — content committed at `7642a68`.
- `WORKTREE` — uncommitted content present in the current working tree only.
- `INTENDED` — a target architecture not asserted to be implemented.

---

## A. Scope and non-ratification

1. This document is a **proposal to reconcile** the stale `CURRENTLY IMPLEMENTED` / current-violation claims inside `FREEZE_R0` with the facts established by OEC-01 and OEC-02. `OBSERVED` `FREEZE_R0:4` records its status as **`R0 FREEZE CANDIDATE - not ratified`**.
2. **`FREEZE_R0` remains `CANDIDATE / NOT RATIFIED`.** This proposal does **not** ratify, freeze, or supersede it. No binding architectural decision is created by this document.
3. This document records the OEC-02 **confirmed directions** (sole authority = Gate verdict; channel = `GateReport.verdict` via `PassContext.ownership_gate_report`; `OwnershipPass` advisory; `PassResult.success` is not the accept criterion; verdict mapping `Accept→continue`, `Reject→exit 1`, `Unavailable→exit 2`; `--force` demotes halt only). These are recorded as **INTENDED**, not as implemented, per OEC-02.
4. **The Gate is currently unwired in production.** `OBSERVED` `WORKTREE`+`HEAD`: `main.rs` contains **0** references to `ownership_gate`; the `"ownership-gate"` pass is **not registered** in `PassManager::register_default_pipelines()` (`src/pass_manager/manager.rs:223-236` lists `canonicalize, mir-validate, constant-fold, dce, copy-propagation, mir-to-ir, gvn, licm`). No part of this document records enforcement as implemented.

---

## B. Proposed replacements for `FREEZE_R0` sections

The following are **proposed replacement texts**. They are proposals only and are not applied to `FREEZE_R0`.

### B.1 — §4.1 Authority (proposed replacement of `FREEZE_R0:70-74`)

> **§4.1 Authority (amended)**
> - Gate = sole production authority over the ownership verdict: it grants (`Accept`), denies (`Reject`), or declines on insufficient evidence (`Unavailable`). `INTENDED`.
> - No component may short-circuit the Gate. The driver must consult the Gate before any optimization or codegen. `INTENDED`.
> - **Current state (`OBSERVED`, `WORKTREE`+`HEAD`): NOT WIRED.** The Gate pass exists (`src/ownership_gate.rs:3279-3292`, pass name `"ownership-gate"`, `:3280-3282`) and publishes `ctx.ownership_gate_report` (`:3292`), but `PassManager::register_default_pipelines()` (`src/pass_manager/manager.rs:223-236`) does not register it and `src/main.rs` never runs it (0 references).
> - **Retired claim:** the previous `CURRENTLY IMPLEMENTED: registered and run first (src/main.rs:830,845); Reject fatal in driver (src/main.rs:853-855); verdict term `oracle_valid && oga_07_count == 0` (src/ownership_gate.rs:311)` is **stale**. The `src/main.rs:830,845,853-857` anchors describe committed **HEAD** (969 lines), not the current worktree. `OBSERVED` `HEAD`: `src/main.rs:830` is `// Run optimization passes`, `:845` is the `gvn` pass, `:853-857` is post-optimization `mir-validate`. `OBSERVED` `WORKTREE`: worktree `src/main.rs` (2508 lines) contains **0** `ownership_gate` references, and `overall_verdict` (`src/ownership_gate.rs:966-980`) contains **no oracle term**.
> - **Authority-channel pointer:** `PassContext.ownership_gate_report: Option<GateReport>` (`src/pass_manager/context.rs:33-36`, initialized `None` `:53`). `OBSERVED` `WORKTREE`.

### B.2 — §4.4 Ownership verdict (proposed replacement of `FREEZE_R0:106-115`)

> **§4.4 Verdict (amended)**
> - The verdict is tri-state: `GateVerdict::{Accept, Reject, Unavailable}` (`src/ownership_gate.rs:355-364`). `OBSERVED` `WORKTREE`.
> - Only `GateReport.verdict` is the driver authority; "`PassResult.success` is not the authority channel" (`src/ownership_gate.rs:429-434`). `OBSERVED` `WORKTREE`.
> - **Retired claim:** "Unavailable maps to `PassResult{success:true, warnings}` (`:361-371`) and prints `ACCEPT` (`src/main.rs:846-847`)" is **stale**. `OBSERVED` `WORKTREE`: `Unavailable` maps to `PassResult{success:false, errors:[… NO VERDICT …]}` at `src/ownership_gate.rs:3305-3311`.
> - **Retired claim:** the verdict is oracle-dependent. `OBSERVED` `WORKTREE`: `overall_verdict` (`:966-980`) is a pure function of obligations; `oracle_consulted` is a frozen `false` stamp (`:438-440`, set `:2904`, `:3236`).

### B.3 — §4.5 Oracle fence (proposed replacement of `FREEZE_R0:117-133`)

> **§4.5 Oracle fence (amended)**
> - `OwnershipPass`/`OwnershipContext`/`ownership.rs` are ORACLE/DIFFERENTIAL ONLY and are never consulted for the verdict. `INTENDED`, and `OBSERVED` to hold in the current `WORKTREE` verdict function (`src/ownership_gate.rs:966-980`; no `oracle_valid` symbol present in the module).
> - **Fence-site re-audit:** sites 1-2 of the previous six (`FREEZE_R0:126-127`, "oracle_valid produced in `evaluate`" and "`oracle_valid && …` in the verdict") are **retired / observed closed** against the `WORKTREE`. The driver-wiring sites remain **OPEN** (`src/main.rs` 0 references; pass not registered). `OBSERVED` `WORKTREE`.

### B.4 — §4.6 Pipeline enforcement (proposed replacement of `FREEZE_R0:135-140`)

> **§4.6 Pipeline enforcement (amended)**
> - On **both the arena and legacy driver paths**, `Reject → HALT` (exit non-zero) before `canonicalize`/optimization/codegen; `Accept → CONTINUE`; `Unavailable → HALT` (exit code 2) with **no code generation and no undefined acknowledgement path**. The only continuation for `Reject`/`Unavailable` is the explicit `--force` path, which preserves the original verdict and is labelled `ACCEPT-BY-FORCE` / `CONTINUE-BY-FORCE` — never presented as an ordinary `Accept` (§B.5). `INTENDED`.
> - **Authority channel (resolved per OEC-02):** the driver consumes `PassContext.ownership_gate_report` (`src/pass_manager/context.rs:36`) and reads `GateReport.verdict`; `PassResult.success` is not an acceptable accept-test (`src/pass_manager/result.rs` is binary). `OBSERVED` `WORKTREE` for the field; `INTENDED` for the consumption.
> - **Current state (`OBSERVED`, `WORKTREE`+`HEAD`): NOT WIRED.** The nearest existing fatal points are the lowering-error gate (`main.rs:1473-1489`, arena path) and the legacy diagnostics gate (`main.rs:2117-2129`); neither is a Gate verdict.
> - **Retired citation:** the previous "consumed at `src/main.rs:845-859`" reference is stale (`src/main.rs` has no gate reference).

### B.5 — §4.7 `--force` semantics (proposed replacement of `FREEZE_R0:142-147`)

> **§4.7 `--force` semantics (amended)**
> - Intended mapping (matches the live pure rule `pipeline_decision`, `src/ownership_gate.rs:999-1013`): `Accept→Continue`; `Reject` without force `→Halt{exit_code:1}`; `Unavailable` without force `→Halt{exit_code:2}`; `Reject`/`Unavailable` with force `→ContinueForce{label}` where the label is `"ACCEPT-BY-FORCE"` / `"CONTINUE-BY-FORCE"`. `OBSERVED` `WORKTREE`.
> - `--force` may **demote halt consequences only**; it must **never bypass gate evaluation**; it must **never convert `Reject` or `Unavailable` into an ordinary `ACCEPT`**. `INTENDED`.
> - The `--force` flag is parsed at `src/main.rs:783` (`use_force`). `OBSERVED` `WORKTREE`.

### B.6 — §4.11 Unavailable semantics (proposed replacement of `FREEZE_R0:179-184`)

> **§4.11 Unavailable semantics (amended)**
> - `Unavailable` is an independent third state, triggered only by missing mandatory authority evidence. `INTENDED`.
> - `Unavailable` is **never** `PassResult{success:true}` and **never** rendered `ACCEPT`. `OBSERVED` `WORKTREE`: the live Pass maps `Unavailable → success:false` (`src/ownership_gate.rs:3305-3311`).
> - **Channel problem — resolved as a direction, not implemented:** `PassResult` is binary; the chosen mechanism is the **existing `GateReport.verdict` channel** via `PassContext.ownership_gate_report` (OEC-02 D-03). No competing `PassResult` outcome is introduced. `INTENDED`.

### B.7 — §4.12 Acceptance criteria (proposed replacement of `FREEZE_R0:186-193`)

> **§4.12 Acceptance criteria (amended)** — see §D below for the proposed AC-1..AC-7. These are **proposed criteria**, not certifications, and none is asserted as satisfied.

---

## C. Stale-claim ledger

| # | Original section / claim (`FREEZE_R0`) | Proposed replacement or retirement | OEC-02 evidence anchor | Class | Describes |
|---|---|---|---|---|---|
| C-1 | §4.1 `:74` "registered and run first (`src/main.rs:830,845`); Reject fatal (`:853-855`)" | **Retire.** Not registered (`manager.rs:223-236`); `main.rs` 0 gate refs; cited lines are HEAD optimization/`mir-validate` | `manager.rs:223-236`; `main.rs:830,845,853-857` (HEAD); worktree `main.rs` 0 refs | OBSERVED | HEAD (anchors) / WORKTREE (0 gate refs) |
| C-2 | §4.1 `:74` verdict term `oracle_valid && oga_07_count == 0` (`ownership_gate.rs:311`) | **Retire.** `overall_verdict` is oracle-free; no `oracle_valid` symbol | `ownership_gate.rs:966-980`, `:438-440`, `:2904`, `:3236` | OBSERVED | WORKTREE |
| C-3 | §4.4 `:115` / §4.11 `:182` "Unavailable → `PassResult{success:true}`; prints ACCEPT (`main.rs:846-847`)" | **Retire.** Live maps to `success:false`; `main.rs` has no gate print | `ownership_gate.rs:3305-3311` | OBSERVED | WORKTREE |
| C-4 | §4.4/§4.5/§5 "verdict oracle-dependent; oracle co-decisive" | **Retire/close.** `oracle_consulted` frozen `false`; verdict pure over obligations | `ownership_gate.rs:966-980`, `:429-440` | OBSERVED | WORKTREE |
| C-5 | §4.5 six fence sites | **Re-audit:** sites 1-2 retired/closed; driver-wiring sites remain open | `ownership_gate.rs:966-980`; `main.rs` 0 refs | OBSERVED (sites 1-2) / INFERRED (wiring open) | MIXED (live vs intended) |
| C-6 | §4.6 `:140` "authority channel … consumed at `src/main.rs:845-859`" | **Replace.** Channel = `PassContext.ownership_gate_report`; consumption not implemented | `context.rs:36`; `ownership_gate.rs:3292` | OBSERVED (field) / INTENDED (consumption) | WORKTREE field / INTENDED consumption |
| C-7 | §4.11 `:184` channel mechanism "selected at implementation" | **Resolve (direction):** use `GateReport.verdict`; no new `PassResult` outcome | LEAD OEC-02 D-03 | INTENDED | INTENDED |
| C-8 | §4.7 `--force` "preserved" mapping | **Freeze the explicit table** matching `pipeline_decision` | `ownership_gate.rs:999-1013`; `main.rs:783` | OBSERVED | WORKTREE |
| C-9 | §4.9 / §5 provenance rows (`BorrowData.fact`, `src/mir.rs:297`) treated as present | **Qualify:** carrier field is WORKTREE-only; absent from HEAD | see C-10, C-11 | OBSERVED | MIXED |
| C-10 | §4.9 `BorrowData.fact` (`mir.rs:297`) as as-built | **Qualify:** `mir.rs` `fact` fields (`:297`, `:324-326`, `:357`) are uncommitted; HEAD `mir.rs` has 0 `FactId` | git object + worktree `mir.rs` | OBSERVED | HEAD vs WORKTREE |
| C-11 | Move-fact → MIR connection | **Qualify:** `arena_to_mir::consuming_transfer` (`:1018`) and the fact read (`:1042`) are WORKTREE-only; HEAD `arena_to_mir.rs` has 0 `move_fact`/`MoveTransferClass` | git object + worktree `arena_to_mir.rs` | OBSERVED | HEAD vs WORKTREE |
| C-12 | §9 `:264` "gate wiring/carrier uncommitted" | **Confirmed still true**; extend to note HEAD self-inconsistency | `semantic_arena.rs:382,3483,3773,3815,3832,3843,3854` vs absent `ownership_gate` at HEAD | OBSERVED (static) | HEAD |
| C-13 | §5 `:210` "Double-free: NO production detector exists anywhere" | **Re-verify required** against live `ownership_gate.rs` detectors | `ownership_gate.rs` `evaluate_dblfree:2816`, `overall_verdict` (`:966-980`) | UNAVAILABLE (correctness needs a run) | Intended vs live — UNRESOLVED |
| C-14 | §5 `:211` "Borrow/NLL: no CFG/NLL surface" | **Re-verify required** against live detectors | `ownership_gate.rs` `evaluate_borrow:2176`, `detector_nll.rs` | UNAVAILABLE (correctness needs a run) | UNRESOLVED |

---

## D. Proposed acceptance criteria AC-1 .. AC-7 (criteria, not certification)

None of the following is asserted as satisfied by this proposal.

- **AC-1** No oracle term in the verdict. Verify by grep that `oracle_valid` (or any `OwnershipPass` output) is absent from `overall_verdict` and all verdict arithmetic. `INTENDED` target; `OBSERVED` to hold in the current WORKTREE function `src/ownership_gate.rs:966-980`.
- **AC-2** The driver consumes `PassContext.ownership_gate_report.verdict`; `PassResult.success` is not the accept-test. Currently **NOT WIRED** (`OBSERVED`). `INTENDED` target.
- **AC-3** `Unavailable` never maps to a continuing accept state. `OBSERVED` to hold at the Pass boundary (`src/ownership_gate.rs:3305-3311`); the driver-level guarantee remains `INTENDED`.
- **AC-4** Every owned obligation has an authority-grade evidence source, or the Gate is `Unavailable` for it (Accept never legal on missing evidence). `INTENDED`; obligation-by-obligation status is `UNAVAILABLE` without runs (`FREEZE_R0 §5`; see C-13/C-14).
- **AC-5** On **both the arena and legacy driver paths**, `Reject` halts (exit 1) and `Unavailable` halts (exit 2) **before** `canonicalize`/optimization/codegen; only the explicit `--force` path may continue, preserving the original verdict and emitting `ACCEPT-BY-FORCE` / `CONTINUE-BY-FORCE` (never an ordinary `Accept`). `INTENDED`; not implemented.
- **AC-6** (new) A backend/LLVM failure exit can never satisfy a Gate acceptance assertion; the E2E must observe a **driver-emitted, Gate-derived** verdict marker for `Accept`/`Reject`/`Unavailable`. Rationale: `OBSERVED` the single historical pass of `tests/ownership_gate_e2e_halt.rs` was produced by `llc.exe … expected top-level entity` (see `C:\Users\user\AppData\Local\Temp\opencode\sh_audit_probe\base_ownership_gate_e2e_halt.txt`: `1 passed; 3 failed`), and the current run is `0 passed; 4 failed` (`C:\Users\user\AppData\Local\Temp\opencode\own_ints2.txt`).
- **AC-7** (new) `--force` renders an explicit override marker (`ACCEPT-BY-FORCE` / `CONTINUE-BY-FORCE`) and never bypasses Gate evaluation, per §4.7.

---

## E. Unresolved items U-1 .. U-6

Each item retains its uncertainty and authorization boundary. None is resolved by this proposal.

- **U-1 — `FREEZE_R0` ratification.** Out of scope. `FREEZE_R0` remains `CANDIDATE / NOT RATIFIED` (`FREEZE_R0:4`). `UNAVAILABLE`.
- **U-2 — Provenance carrier commit vs provisional authorization.** Whether `mir.rs` `fact` fields + the `arena_to_mir` connection are committed (and when) is undecided. Also unresolved: HEAD's committed, clean `semantic_arena.rs` references `crate::ownership_gate::MoveTransferClass` (`:382,3483,3773,3815,3832,3843,3854`), while the `ownership_gate` module is absent at HEAD (untracked; not declared in HEAD `lib.rs`). `INFERRED`: HEAD does not type-check without the module; not confirmed by a build. **`Requires separate authorization` (carrier/commit decision; and a build for U-6-style verification).**
- **U-3 — Pre-Gate fatal points vs Gate authority.** The arena lowering-error gate (`main.rs:1473-1489`), the legacy diagnostics gate (`main.rs:2117-2129`), and the S6 projection-guard diagnostic path (`arena_to_mir.rs:1072-1078`, feeding `main.rs:1489`) are **not** Gate verdicts. Their relationship to "no component may short-circuit the Gate" must be decided explicitly (are they input-validity preconditions, or do they conflict with sole authority?). Not decided here.
- **U-4 — CFG input to the Gate.** `FREEZE_R0 §4.2` lists CFG as a required input ("input #5") that is not currently supplied. Provision is undecided. `OPEN`.
- **U-5 — Live obligation-detector coverage.** Whether `FREEZE_R0 §5`/§7/§8 audit rows (double-free "NONE ANYWHERE"; NLL "no CFG/NLL surface") still hold against the live `ownership_gate.rs` detectors (`evaluate_dblfree:2816`, `evaluate_borrow:2176`, `detector_nll.rs`) is not settled. `UNAVAILABLE — REQUIRES SEPARATE AUTHORIZATION` (correctness needs runs).
- **U-6 — HEAD buildability.** `INFERRED` that HEAD cannot type-check while committed `semantic_arena.rs` references the absent `crate::ownership_gate`. `UNAVAILABLE — REQUIRES SEPARATE AUTHORIZATION` (needs a build).

---

## F. Proposal-only statement

This document is a **proposal only**. It **does not modify, supersede, ratify, freeze, or reclassify** `FREEZE_R0` or any other artifact. It is **not** an implementation authorization, **not** a build authorization, and **not** a Git-operation authorization. `FREEZE_R0` remains `CANDIDATE / NOT RATIFIED`. The Gate remains unwired in production (`OBSERVED`). No acceptance criterion in §D is certified. `R1` (carrier) and any implementation step require a **separate** authorization with an explicit build strategy and acceptance tests. **STOP.**
