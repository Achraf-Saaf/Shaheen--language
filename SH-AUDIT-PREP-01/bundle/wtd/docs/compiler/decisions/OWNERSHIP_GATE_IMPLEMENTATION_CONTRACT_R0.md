# OWNERSHIP GATE — IMPLEMENTATION CONTRACT (R0)

Date: 2026-09-20
Status: **DRAFT — pending Team 1 review and lead acceptance**
Phase: Implementation Contract — DESIGN/DOCUMENTATION ONLY
Basis: `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (**FROZEN**, accepted 2026-09-20)
Location: `docs/compiler/decisions/`

This document translates the frozen R0 contract into **verifiable executable contracts**. It does NOT modify R0. It does NOT authorize implementation: no production code, no tests, no cargo, no xtask, no commit may happen until this contract is reviewed (Team 1, read-only) and accepted by the lead.

The three-layer rule of R0 (CONTRACT REQUIRED / CURRENTLY IMPLEMENTED / CURRENTLY VERIFIED) still governs every claim.

---

## 0. Non-goals and hard boundary

- This is a design contract, not implementation. Nothing here changes code.
- M7/M8/M9 and RES-6 are LOCKED and out of scope.
- Existing producer authorities are preserved as evidence producers: `SemanticArena` (`record_borrow_fact`), `ArenaToMir` (materialization). They are NOT being redesigned.
- `e5_*`, `e8_*`, `OGA-07` historical tests carry ZERO authority and are not recreated or referenced as evidence.

---

## 1. Implementation contract items

Each item: **Requirement** (R0 source), **Contract** (verifiable), **Scope** (files), **Acceptance criterion** (how it is shown to hold).

### 1.1 Typed tri-state verdict

- Requirement: R0 §4.4, §4.11 — Accept / Reject / Unavailable as exactly three mutually exclusive verdicts; Unavailable is a third state, never convertible to success; `PassResult.success` alone is not the authority channel (binary limitation at `src/pass_manager/result.rs:59-65`).
- Contract: the gate↔driver channel must express the tri-state. Mechanism is the driver consuming `GateReport.verdict` (`src/ownership_gate.rs:90-95`) directly at `src/main.rs:845-859`, or a new tri-state pass outcome; the contract fixes semantics, the implementer selects mechanism — but the `success`-only test must be removed.
- Scope: `src/ownership_gate.rs`, `src/main.rs`, `src/pass_manager/` (channel only). No change to frozen producer semantics.
- Acceptance criterion: **AC-2/AC-3** — `src/main.rs:846-847` no longer derives "ACCEPT" from `r.success`; an Unavailable verdict is rendered "NO VERDICT (OGA-SUSPEND: <reason>)" and never prints ACCEPT; grep-verifiable absence of a success-path for Unavailable.

### 1.2 Gate sole authority (oracle fence: verdict)

- Requirement: R0 §4.5 — `oracle_valid` deleted from all verdict arithmetic; verdict computed wholly from authority inputs.
- Contract: `evaluate()` verdict term contains no oracle-derived boolean. Today the term is `oracle_valid && oga_07_count == 0` (`src/ownership_gate.rs:311`, with `oracle_valid` from `:230`). After implementation, the verdict is a pure function of the authority inputs (§1.9, §1.5). The oracle executes only in a differential/advisory path.
- Scope: `src/ownership_gate.rs` (remove gate-internal replay `:225-231`, `oracle_valid` `:230`, verdict use `:311`, evidence-lifting `:326-332`, replay claim in `requires()` `:382-385`); `src/main.rs:692-715` relabeled differential (print-only).
- Acceptance criterion: **AC-1** — no `oracle_valid` in verdict arithmetic (grep); verdict unchanged by oracle result (differential test, later phase).

### 1.3 one-MIR identity

- Requirement: R0 §4.3 — the gate judges the same `Vec<MirFunction>` that proceeds to optimization/codegen (`src/main.rs:743/833/358`); no self-built MIR in the verdict path.
- Contract: assert identity of the gate input with the shipping buffer (e.g. pointer/identity assertion or a committed invariant) before `evaluate`; the gate never constructs a second MIR to judge production.
- Scope: `src/main.rs`, `src/ownership_gate.rs` (input handling only).
- Acceptance criterion: **AC-6** — gate input identity with the shipped `Vec` is asserted; no second MIR is constructed in the production verdict path.

### 1.4 Oracle fence: advisory-only diagnostics

- Requirement: R0 §4.5, §4.10 — oracle diagnostics attach only as advisory, explicitly stamped (`differential` / `OWN-REPLAY` advisory); `GateReport.oracle_valid` restamped (`differential_ok`) and excluded from terminal semantics.
- Contract: any oracle output that reaches the report is advisory and cannot satisfy diagnostic-evidence requirements for a verdict.
- Scope: `src/ownership_gate.rs` report fields (`:137-149`, `:140`), diagnostic assembly (`:317-333`).
- Acceptance criterion: **AC-7** — six fence sites closed (§4.5 R0); advisory stamp visible on all oracle-derived rows.

### 1.5 Gate-owned obligations

- Requirement: R0 §4.8 — gate owns verdicts for use-after-move, double-free, borrow validity, drop correctness, move semantics, NLL/liveness; obligation-availability rule (missing evidence ⇒ Unavailable for that obligation).
- Contract: each obligation in §2 below has an explicit gate-facing evidence source and a gated verdict; an obligation without an authority-grade source forces the gate state to Unavailable for it and the overall verdict cannot exceed Unavailable.
- Scope: `src/ownership_gate.rs` (verdict surface only); evidence producers remain in `semantic_arena.rs`/`arena_to_mir.rs`.
- Acceptance criterion: **AC-4** — for every §4.8 obligation, either (a) implemented gate checker fed by authority inputs, or (b) explicit gate Unavailable for that obligation; no Accept while any owned obligation is unverifiable.

### 1.6 Unavailable semantics

- Requirement: R0 §4.11 — Unavailable triggered only by missing mandatory authority evidence; never `PassResult{success:true}` (current violation `src/ownership_gate.rs:361-371`); never printed ACCEPT (current violation `src/main.rs:846-847`); "NO VERDICT (OGA-SUSPEND: <reason>)".
- Contract: replace/eliminate the success-true mapping; the driver treats Unavailable as no decision with explicit reporting and no codegen continuation without explicit acknowledgement.
- Scope: `src/ownership_gate.rs:361-371`, `src/main.rs:845-859`.
- Acceptance criterion: **AC-3** — no code path maps Unavailable to continuing success; Unavailable renders as NO VERDICT.

### 1.7 Reject / Accept pipeline semantics

- Requirement: R0 §4.6 — Reject→HALT (non-zero, before canonicalize `src/main.rs:864`, optimization `:883-902`, codegen `:952`); Accept→CONTINUE (`:864-958`); Unavailable→NO SILENT CONTINUE.
- Contract: the driver branches on the tri-state verdict: Reject → exit non-zero before optimization; Accept → continue unchanged; Unavailable → halt codegen with explicit NO VERDICT. The current Reject halt mechanics (`src/main.rs:853-855`) are preserved but must be driven by the verdict, not `r.success`.
- Scope: `src/main.rs`.
- Acceptance criterion: **AC-5** — Reject halts unconditionally pre-optimization with non-zero exit; Accept continues; Unavailable never proceeds silently.

### 1.8 `--force` semantics

- Requirement: R0 §4.7 — force demotes halt consequences only, behind an explicit override marker ("ACCEPT-BY-FORCE / verdict overridden") on a distinct channel; never bypasses gate evaluation (`src/main.rs:845` always runs); never converts Reject/Unavailable into ordinary ACCEPT.
- Contract: `--force` **never bypasses, skips, or short-circuits gate evaluation** (`src/main.rs:845` always runs). It **never converts a Reject or an Unavailable verdict into Accept** — the original verdict is always computed, rendered verbatim, and preserved. `--force` changes **only** the downstream consequence of the verdict: on Reject, the halt becomes an explicit, loudly-rendered override marker ("ACCEPT-BY-FORCE / verdict overridden") that quotes the preserved original Reject and then continues; on Unavailable, continuation happens only under the same explicit override acknowledgement. Under no option is a plain ACCEPT banner emitted for a Reject or Unavailable verdict. The skip-validation pattern used elsewhere (`src/main.rs:872-875`) is NOT applied to the gate.
- Scope: `src/main.rs:392,845-859` (and gate report rendering).
- Acceptance criterion: **AC-8** — gate evaluation never skipped or bypassed under `--force`; the preserved original Reject/Unavailable verdict is always rendered verbatim together with its explicit override marker; no ACCEPT banner is ever emitted for a Reject or Unavailable verdict.

### 1.9 Canonical provenance

- Requirement: R0 §4.9 — `FactId` table (`borrow_facts`/`borrow_fact_ids`) is the sole trusted provenance; record (`src/semantic_arena.rs:3014-3026`, `:5382-5393`), materialize (`src/arena_to_mir.rs:2675-2685`; `src/mir.rs:297`), verify (gate OGA cross-check `src/ownership_gate.rs:246-307`); missing/invalid/un-anchored = hard Reject.
- Contract: preserve the existing verification as a gate-owned obligation; no second provenance source may be admitted as verdict evidence.
- Scope: none beyond the gate's existing OGA path (this obligation is currently implemented; the contract freezes it as the only provenance authority).
- Acceptance criterion: **AC-9 (partial)** — provenance cover remains a gate-owned obligation; no other provenance source is introduced.

### 1.10 Diagnostics / provenance requirements

- Requirement: R0 §4.10 — every Reject finding: code + MIR `(block,statement)` + source location (`SpanTable`) + provenance chain (FactId→BorrowFact) when resolvable; verdict-before-diagnostics frozen.
- Contract: new obligation codes (UAM, double-free, borrow-validity, drop, NLL) follow the OGA-xx pattern with the same diagnostic payload; unresolved locations degrade location to None without changing the verdict.
- Scope: `src/ownership_gate.rs`.
- Acceptance criterion: **AC-tbd** — each new gate diagnostic carries code + location + provenance or None fields; verdict-before-diagnostics preserved (`:309-315` before `:317-333`).

### 1.11 Double-free — explicit non-implemented status

- Requirement: R0 §4.8, §5; audit §8 — INV-MEM-09 has NO production detector anywhere (`spec/04_ownership.md:32,339`; freeze `04_ownership_freeze.md:88` claims "Enforced" unsupported); the freeze doc marks it unverified.
- Contract: this obligation is **explicitly declared NOT IMPLEMENTED**. The gate must either (a) acquire an authority-grade double-drop detector (drop-fact table + CFG exactly-once-drop decision), or (b) report Unavailable for the double-free obligation — which forces the overall verdict to Unavailable. **Silent Accept while double-free is unverifiable is prohibited.**
- Scope: `src/ownership_gate.rs` (gating only). A detector is a separate future implementation item NOT authorized by this document.
- Acceptance criterion: **AC-9** — gate either owns a verified double-free check or explicitly reports Unavailable for the obligation; no Accept path exists while the detector is absent.

### 1.12 Acceptance criteria per obligation

| Obligation | Gate requirement (this contract) | Obligation verdict TODAY | Condition for Accept |
|---|---|---|---|
| Provenance cover | OGA cross-check preserved as sole provenance authority | Accept allowed ONLY on full authority-grade provenance evidence (existing check, working tree) | AC-1 + AC-9 (partial) + certification-harness proof (AC-10) |
| Use-after-move | Gate-owned Reject with code/location/provenance | **Unavailable + AC-4** — no gate detector today; Accept is IMPOSSIBLE by contract | gate detector with authority-grade evidence, verified — or permanent Unavailable |
| Borrow validity/NLL | Gate-owned decision over CFG | **Unavailable + AC-4** — no CFG input, no gate checker | CFG input + verified gate checker — or Unavailable |
| Move semantics | Gate-owned move table + partial-move Reject | **Unavailable + AC-4** — oracle-only today | move evidence + verified gate checker — or Unavailable |
| Drop correctness | Gate-owned drop-schedule/use-after-drop decision | **Unavailable + AC-4** — no checker anywhere | drop facts + verified gate checker — or Unavailable |
| Double-free | Detector or explicit Unavailable; never silent Accept | **Unavailable + AC-4** — NO detector | AC-9 detector — or permanent Unavailable |

**Contract note:** no row states or implies that Accept is possible today without authority-grade evidence. Accept for any obligation becomes available **only** after its named detector/evidence source exists and is verified (post-implementation, behavioral tests under AC-10). Until then the obligation state is Unavailable, and the overall verdict cannot exceed Unavailable.

---

## 2. File-scope inventory (what may be touched at implementation time)

| File | Allowed changes (contract scope) | Frozen (no change) |
|---|---|---|
| `src/ownership_gate.rs` | verdict channel, oracle-fence removal, per-obligation gate surfaces, Unavailable mapping, diagnostics codes | authority concept, provenance cross-check |
| `src/main.rs` | tri-state consumption `:845-859`, Unavailable render, `--force` override marker, one-MIR assertion | ordering of gate-before-optimization |
| `src/pass_manager/result.rs` or channel | tri-state representation (mechanism chosen by implementer, reviewed) | binary result semantics elsewhere |
| `src/semantic_arena.rs` | none (producer evidence source stays) | record/fact authority |
| `src/arena_to_mir.rs` | none | materialization |

## 3. Explicit prohibitions during implementation-phase review

- No changes to producer authority (`semantic_arena.rs`, `arena_to_mir.rs`) beyond the frozen evidence chain.
- No use of oracle verdicts as gate authority input.
- No creation of tests before this contract is accepted (behavioral tests come after implementation, per sequence).
- No M7/M8/M9, no RES-6, no proactive refactor.

## 4. Verification gates

1. **Gate 1 — Team 1 review (read-only):** this document cross-checked against R0 and the actual code; every scope line and file:line basis verified; any over-claim flagged.
2. **Gate 2 — Lead acceptance:** only then may implementation begin, under a separate execution order.
3. **Gate 3 — Post-implementation:** behavioral tests under the new contract replace e5/e8 historical claims (R0 §4.12 AC-10).

## 5. Sequence (frozen, from R0)

```
R0 Contract Freeze (FROZEN) → Implementation Contract (this doc)
      → Review (Team 1, read-only) → Implementation (separate order)
      → Behavioral Tests → M6 Behavioral Verification → M7
```

No step may be skipped. This document, once accepted, is the executable mandate for implementation; it is not itself implementation.