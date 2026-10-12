# SH-OWNSEC-COMPREHENSIVE-REMEDIATION-PLAN-01

**Mode:** READ-ONLY INVESTIGATION AND PLANNING — **implementation authorization: NONE**
**Authority:** Chief Architect
**Date:** 2026-10-09
**Baseline:** `milestone/i9.3` @ `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`
**Evidence baseline:** `wtd/docs/compiler/SH-AUDIT-OWNSEC-02-evidence-triage.md` (SH-AUDIT-OWNSEC-02, delivered and verified). This plan supersedes none of it; it adds an independent validation result (Priority 0) and a corrective characterization of the reported memory-safety incident.

---

## 1. Executive summary

Priority 0 independently re-validated the reported Arena memory-safety incident with a freshly-built
driver and freshly-produced executables (identity-tracked by SHA-256). Every reported claim reproduces,
but the **root cause is corrected**: the incident is **not loop-specific**. The deterministic runtime
crash (`0xC0000374`, STATUS_HEAP_CORRUPTION) is a **generic arena-path double-free of any moved
heap-backed string**, caused by `arena_to_mir.rs::drop_all_active_locals` scheduling a drop for the
move *destination and source* alike (no move-out suppression), which the MIR→LLVM translator turns
into two `shahin_free` calls on the same heap pointer. A single `متغير ص = س` with a `نص` string
crashes with no loop at all; the loop re-move reproducer merely repeats the same aliased-drop pattern.

Priorities for remediation, in order:

1. **P0 — Arena-path drop correctness (double-free).** Direct, reproducible memory-safety defect on
   `--arena`; single-move trigger; 6/6 crash observations this session.
2. **P0 — Loop-sensitive ownership dataflow on the arena path.** Enforcement gap (legacy rejects,
   arena validates) — INV-MEM-05.
3. **P0 — Enforcement authority / diagnostic termination.** Ownership diagnostics are advisory in the
   driver (`main.rs:1405-1419`); 3 `UseAfterMove` errors did not prevent compile+run (exit 0).
4. **P1 — `Option<عدد>` Copy contract.** Contract ambiguity + classifier divergence; no memory impact.
5. **P1 rest** — borrow/Default-Arena parity, MIR validation severity, division/remainder runtime
   safety, `--force` bypass policy, test integrity.

The 14-row GAP matrix is reproduced in §5 with a corrective note for GAP-04 (mechanism). Component
scopes (§6), dependency graph (§7), acceptance criteria and verification strategy (§8–§9), and
production-readiness gates (§10) follow. No repair is implemented and no next phase is authorized
by this document.

---

## 2. Priority 0 — independent validation of the reported incident

### 2.1 Methodology

- Fresh build: `cargo build -j1 --bin shahin` (2026-10-09 22:53, len 135,597,261,
  SHA-256 `AB7145D8870DAC69754C240E10B7CF29F0B0AB7B89ABD4A2DFB6808AFEA87F1D`).
- All fixtures, logs, and executables under
  `C:\Users\user\AppData\Local\Temp\opencode\sh_audit_probe\validation_p0\` — nothing in the repo.
- Every produced `output.exe` was captured (copied + SHA-256) **before** execution; executables were
  then executed **directly** (not only via the driver's `run_exe`) to separate compiler-generated
  runtime behavior from driver reporting.
- Env: `SHAHIN_LLVM_PREFIX` = `wtd/clang+llvm-18.1.0-...-msvc`, `PATH` += `w64devkit\bin` +
  `<llvm>\bin`, `LIB` = `wtd/dummy_libs;<llvm>\lib`.
- Non-destructive containment: the infinite-loop executable was never run to completion; the driver
  process was killed at the run stage and the `output` child process stopped. The bounded / move-once
  executables are self-contained test programs whose crash is confined to their own process.

### 2.2 Validation matrix (fresh runs, this session)

| # | Fixture (arena unless noted) | Ownership verdict | Compile/run result | Exit | Exe SHA-256 |
|---|---|---|---|---|---|
| A1 | `v01_no_break.sha` — `طالما (1 == 1) { متغير ص = س }` | `✅ تحليل الملكية ناجح!` | MIR ok → codegen ok → run attempted (infinite loop; killed) | n/a (killed) | `91A3A425…BA5FD` |
| A2 | `v02_bounded.sha` — `طالما (ت < 2) { متغير ص = س; ت = ت + 1 }` | `✅ تحليل الملكية ناجح!` | codegen ok → **run crashed `0xc0000374`** | 1 | `56CEB7BA…59CBC` |
| A2d | Direct re-runs of `a2_arena_bounded.exe` (no driver) | — | **3/3 `0xC0000374`** (signed `-1073740940`) | 3221226356 | `56CEB7BA…59CBC` |
| C1 | `v03_bounded_num.sha` — same loop, Copy `عدد` | ناجح | runs clean | **0** | — |
| C2 | `v04_bounded_break.sha` — string move + `اكسر`, **one iteration** | ناجح | **run crashed `0xc0000374`** | 1 | — |
| T1 | `v00a_single_string.sha` — `متغير س = "نص"; ارجع 0` (no move) | ناجح | runs clean | **0** | — |
| T2 | `v00b_move_once.sha` — `متغير ص = س; ارجع 0` (**one move**) | ناجح | **run crashed `0xc0000374`** | 1 | — |
| T3 | `v00c_no_string.sha` — no string | ناجح | runs clean | **0** | — |
| L1 | legacy `v01_no_break.sha` | — | **REJECTED** `[errorE40001] Use of moved value: local 0 … was moved at …` | 1 | — |
| L2 | legacy `v02_bounded.sha` | — | **REJECTED** `[errorE40001]` | 1 | — |
| L3 | legacy `v00b_move_once.sha` | — | accepted, **ran clean** | **0** | — |
| L4 | legacy `v00a_single_string.sha` | — | ran clean | 0 | — |

### 2.3 Directive item-by-item verdict

1. **Arena acceptance of the no-break loop reproducer — CONFIRMED.** The arena path printed
   `✅ تحليل الملكية ناجح!` (OwnershipPass VALID), generated MIR, compiled an executable
   (fingerprinted), and launched it; the executable is an infinite loop.
2. **Bounded-loop executable crash `0xc0000374` — CONFIRMED, and broadened.** The driver reported
   `خطأ في التشغيل … exit code: 0xc0000374`; direct execution crashes 3/3 with `0xC0000374`.
   Control C2 (single-iteration string move) and T2 (no loop at all) crash identically ⇒ **the loop
   is not the cause; any arena-path move of a `نص` string is the trigger.**
3. **Alleged double-free involving `fdrop_free_N` IR — CONFIRMED AS DOUBLE-FREE, mechanism
   corrected.** Generated IR (`v00b_move_once.log`) shows `%heap_str_84` stored into both local slots
   and multiple `fdrop_free_N → call void @shahin_free(i8* %...)` blocks freeing the same heap
   pointer. The drop scheduling is `arena_to_mir.rs:930-1006` (`drop_all_active_locals` +
   `type_needs_drop_static`), translated at `mir_to_ir.rs:2674-2688, 2801-2813`. **Loop repetition is
   a repeat trigger of the aliased-drop pattern, not the root cause.**
4. **Ownership diagnostics failing to prevent compile+run — CONFIRMED.** `v05_opt_copy.sha`
   produced **3** OwnershipPass diagnostics (`UseAfterMove` on `س`) under `⚠️ نتائج تحليل الملكية:`
   (`main.rs:1405-1419`) — the driver continued, compiled, ran the executable, and exited **0**.
   Legacy rejects the identical program, but with misleading `[errorE20001] المتغير 'ق' غير معرّف`
   (pattern-binding `ق` reported undefined instead of a use-after-move).
5. **Contrasting legacy behavior — CONFIRMED.** Legacy rejects both loop re-move cases at compile
   time (`E40001`) and executes the single-move string program **cleanly** (L3, exit 0) ⇒ the
   runtime double-free is **arena-path-only** (a Default/Arena drop-emission parity defect), while
   loop re-move detection is a separate arena-path enforcement defect.

### 2.4 Corrected root cause (replaces the triage's GAP-04 mechanism note)

`arena_to_mir.rs:930-1006` emits `Instruction::Drop` for every drop-eligible **active** local at
scope/function exits — including the **moved-from** source — because the arena path never consumes
move-out provenance (`mir.rs:161-162 Move` operand; `MirMoveRecord` `mir.rs:300-316`) to suppress the
source's drop. Result: move `ص = س` aliases one heap buffer into two slots; both are dropped ⇒
double `shahin_free` ⇒ STATUS_HEAP_CORRUPTION. The reported bounded-loop crash is the first drop of
this aliased pair — not a second-iteration event.

---

## 3. Newly established findings (this session)

- **N1 (P0, memory safety).** Arena-path double-free of moved `نص` values; single-move trigger;
  6/6 crash observations (`0xC0000374`), deterministic, driver-independent.
- **N2 (P0, enforcement).** Arena OwnershipPass validates loop re-moves and string moves without any
  diagnostic (`✅ تحليل الملكية ناجح!` in all crash cases).
- **N3 (P0, authority).** Driver `--arena` compiled and ran a program carrying 3 ownership
  `UseAfterMove` diagnostics (exit 0). Harness-level rejection ≠ driver-level rejection.
- **N4 (P1, parity).** Same source: legacy rejects / runs clean; arena accepts / crashes — for both
  the loop and the plain-move case.
- **N5 (P2, contract).** `Option<عدد>` canonical representation is enum-like (`enum_خيار<عدد>` =
  `{tag, data0}` per `a5_opt_arena.log` IR) while `semantic/mod.rs:280` documents a struct view
  (`{value, is_some}`) — internal representation drift; classifier is payload-insensitive (move-only
  for Optional).
- **N6 (P2, tests).** `sh_soundness_audit` hidden findings reconfirmed (27/52) incl. `own05
  [REJECT_VALID]`; several findings are probe-authoring artifacts (`صواب`, `كسر`, `استمر` are not
  lexer keywords: True = `صحيح/صح/نعم`, False = `خطا/خطأ/لا/كاذب`, Break = `اكسر`, Continue =
  `اكمل`, `lexer.rs:332-344`).
- **N7 (P2, scratch).** Driver/`cargo` wrote an untracked `target/target/cache/incremental_cache.json`
  byproduct (not pre-existing project work; preserved untouched, disposable).

---

## 4. Evidence baseline summary

Primary anchors (current tree; re-verified this session):

- Arena authority: `main.rs:1331-1357` (sema fatal), `1403-1419` (OwnershipPass **advisory**),
  `1477-1491` (Arena-MIR fatal), `1501-1545` (mir_validator fatal), `1673-1683`/`1731-1741`
  (pass-manager `mir-validate` fatal on arena).
- Legacy authority: `main.rs:1969-2013` (sema fatal), `2117-2133` (MIR/NLL/borrow fatal),
  `2193-2261` (`mir-validate` **warning-only** on legacy).
- Ownsec suite (fresh): **33 passed / 3 failed** (`ownsec_10`, `ownsec_15`, `ownsec_19`).
- Soundness suite (fresh, `--nocapture`): 3 passed; vacuous gate hides **27 findings** of 52 probes.
- Gate: **0** references to ownership-gate symbols in `main.rs`; `src/ownership_gate.rs`,
  `src/dataflow.rs`, `src/detector_nll.rs` remain untracked; `register_default_pipelines`
  (`pass_manager/manager.rs:223-231`) omits the gate.

---

## 5. Fourteen-row GAP disposition matrix (reconstructed; reconcile with COVERAGE_GAPS.md when available)

Categories: `CONFIRMED MISSING COVERAGE`, `CONFIRMED DEFECT`, `PARTIAL COVERAGE`,
`CONTRACT NOT ESTABLISHED`, `NOT APPLICABLE TO CURRENT LANGUAGE/PATH`.

| # | Gap | Evidence anchor | Disposition |
|---|---|---|---|
| GAP-01 | Loop/CFG-sensitive move tracking (F-13) | `ownership_pass.rs:561-569,729-745`; L1/L2 E40001 vs A1/A2 accept | **CONFIRMED DEFECT** (arena enforcement); ownsec_10 fixture-with-break = precision over-claim (**PARTIAL**) |
| GAP-02 | Optional Copy classification (F-14) | `semantic/mod.rs:664-665`; `semantic_arena.rs:1242-1248` vs `:1219-1240`; ownsec_15 FAIL; own05 hidden; L-01 | **CONTRACT NOT ESTABLISHED** (spec silent) + **CONFIRMED DEFECT** vs test-encoded/derived §3.8-3.9 rule; legacy E20001 for `ق` misleading |
| GAP-03 | Arena enforcement authority (borrow/NLL/region/drop-elab) | `main.rs:1403-1419` advisory; `ast_to_mir.rs:584-635` legacy-only | **CONFIRMED DEFECT** (authority; harness-vs-driver divergence) |
| GAP-04 | Runtime double-free of moved string | A2d (3/3), C2, T2; IR `fdrop_free_N` + `shahin_free`; `arena_to_mir.rs:930-1006` | **CONFIRMED DEFECT** — **mechanism corrected**: not loop-specific; drop emission lacks move-out suppression; any `نص` move |
| GAP-05 | Drop correctness / use-after-drop / missing-drop (INV-MEM-06/08) | `Instruction::Drop` scheduling; no drop verifier on either path | **CONFIRMED MISSING COVERAGE** (no checker; GAP-04 is its unmitigated instance) |
| GAP-06 | Data races (INV-MEM-07) | `ShahinType::Future` exists; no spawn/await/thread builtin on either path | **NOT APPLICABLE TO CURRENT LANGUAGE/PATH**; **CONTRACT NOT ESTABLISHED** if async planned |
| GAP-07 | MIR type-check discard (`mir_type_check.rs:83-85`) | ownsec_31/32 PASS (semantic still rejects) | **PARTIAL COVERAGE** (silent-and-redundant at MIR level) |
| GAP-08 | MIR validation scope | `main.rs:1501-1545` fatal (arena); `:2193-2261` warning-only (legacy) | **CONFIRMED MISSING COVERAGE** on the default path |
| GAP-09 | Codegen safety: `sdiv`/`srem` (`mir_to_ir.rs:7392-7394`), `mir_to_ir` panic surfaces (prior anchors `2212/2227`, re-verify) | static confirmed this session (7392-7394); runtime class not demonstrated | **CONFIRMED MISSING COVERAGE** (no zero-divisor guard; anchors refreshed) |
| GAP-10 | Gate verdict surface (OwnershipForward unwired) | 0 refs in `main.rs`; untracked `ownership_gate.rs`; ownsec_29/30 print-only | **CONFIRMED MISSING COVERAGE** |
| GAP-11 | Parser/adversarial resilience; struct syntax drift | ownsec_22-26 PASS; ownsec_19 PARSE_FAIL (`هيكل نقطة { س عدد ص عدد }`); no recursion depth cap | **PARTIAL COVERAGE** + **CONFIRMED DEFECT/DRIFT** (multi-field struct separator vs frozen spec §4.3) + divergence reached |
| GAP-12 | Unsafe surface / aliasing | 190 `unsafe`-containing lines in `src/` (excl. vendored, fresh count) | **CONFIRMED MISSING COVERAGE** (no Miri/sanitizer pass) |
| GAP-13 | Generic substitution bypass | ownsec_34 print-only | **PARTIAL COVERAGE** (non-asserting; bypass not demonstrated) |
| GAP-14 | Vacuous soundness harness | `sh_soundness_audit.rs:243` `|| true`; 27 hidden findings | **CONFIRMED DEFECT** (test quality; hides GAP-02/own05) |

---

## 6. Component-level remediation scopes

For each scope: objective · evidence · prerequisites · exclusions · component-level work ·
acceptance criteria · verification · architectural approval required.

### Scope 1 — Ownership gate authority and diagnostic termination
- **Objective.** Establish a single enforcement authority: either wire the OGA gate or make
  OwnershipPass/Borrow verdicts terminate compilation on both driver paths; reconcile
  harness-vs-driver verdicts.
- **Evidence.** `main.rs:1405-1419` (advisory); N3 (exit 0 with 3 ownership errors); gate unwired
  (0 refs); `ownership_gate.rs`/`dataflow.rs`/`detector_nll.rs` untracked.
- **Prerequisites.** Scope 9 (enforceable assertions), architectural decision on gate-vs-pass.
- **Exclusions.** No new ownership analysis algorithms here; only authority/termination plumbing and
  verdict surfacing.
- **Acceptance criteria.** A program with any ownership diagnostic exits non-zero on `--arena` when
  `--force` is absent; driver and harness return identical verdicts; e2e halt test green.
- **Verification.** Driver E2E on both paths; ownsec_33/P0-gate fixture battery; `OVER** `_` force`
  audit.
- **Approval required.** YES — gate wiring/termination policy (contract change).

### Scope 2 — Loop-sensitive ownership dataflow
- **Objective.** Detect back-edge re-moves (iteration-2 use-after-move) on the arena path; enumerate
  loop analysis state rules.
- **Evidence.** `ownership_pass.rs:561-569,729-745` (body visited once); L1/L2 reject vs A1/A2 accept.
- **Prerequisites.** None; independent of Scope 6.
- **Exclusions.** Drop scheduling (Scope 6) — do not conflate; runtime semantics of loops unchanged.
- **Acceptance criteria.** `v01`/`v02` (and equivalents) produce ≥ 1 `UseAfterMove` diagnostic and
  non-zero exit on `--arena`; ownsec_10 disposition ratified (reject-per-conservative-rule or
  documented accept).
- **Verification.** Fresh harness runs; parity L1/L2 verdicts; regression probes for break/continue/
  nested loops (cf04-06 keyword-drift corrected first).
- **Approval required.** YES — conservative loop-move rule vs single-execution reasoning (F-13).

### Scope 3 — `Option<عدد>` and `Copy` contract resolution
- **Objective.** Ratify the Optional Copy rule (constituent-based vs unconditional Move) and align
  both classifiers plus match-consumption diagnostics.
- **Evidence.** N5 (enum vs struct view); `semantic_arena.rs:1242-1248` catch-all; ownsec_15 FAIL;
  own05 hidden; L-01 row; spec §3.8/§3.9 (frozen, needs C2/C3 change procedure).
- **Prerequisites.** ADR (spec §9 change procedure) ratifying the rule.
- **Exclusions.** No runtime codegen changes for scalar payloads required.
- **Acceptance criteria.** Layout/classification docs consistent; `ownsec_15`/`own05` match ratified
  rule; legacy `ق` E20001 replaced by a semantic use-after-move/move-error diagnostic.
- **Verification.** Suite re-run; classifier unit tests for Optional<Copy>/Optional<Move>.
- **Approval required.** YES — frozen-spec change (C2/C3 ADR).

### Scope 4 — Borrow-checking and Default/Arena parity
- **Objective.** Make identical programs produce identical verdicts on both paths; enumerate the
  divergence matrix.
- **Evidence.** L3 vs T2 (double-free parity), L1/L2 vs A1/A2 (loop verdicts), legacy E20001 vs arena
  UseAfterMove on `v05`, b23 inversion (prior E2E).
- **Prerequisites.** Scope 1 (authority), Scope 2 (loop), Scope 3 (Option).
- **Exclusions.** Rewriting the legacy NLL/borrow machinery.
- **Acceptance criteria.** A fixed parity corpus (≥ 20 programs incl. N1-N6, ownsec 01-19) yields
  identical verdict classes on both paths; every residual divergence documented with a reason.
- **Verification.** Dual-path driver matrix; CI job.
- **Approval required.** YES — parity policy (which path is authoritative).

### Scope 5 — MIR validation
- **Objective.** Ensure structural MIR validation gates the **default** path as it does `--arena`;
  remove the canonicalize false-positive downgrade responsibly.
- **Evidence.** `main.rs:2193-2261` warning-only (legacy) vs `:1673-1741` fatal (arena).
- **Prerequisites.** Scope 9 (test corpus for validator).
- **Exclusions.** Extending validator checks (separate); only severity/plumbing.
- **Acceptance criteria.** Legacy path exits non-zero on known invalid MIR unless `--force`;
  pre/post-canonicalize false-positive guard retained and regression-tested.
- **Verification.** Invalid-MIR fixtures on legacy path; existing suite delta zero.
- **Approval required.** YES — fatal-by-default on shipping path.

### Scope 6 — Drop elaboration and double-free investigation (P0 root cause)
- **Objective.** Eliminate the arena-path double-free: consume move-out provenance to suppress drops
  of moved-from slots; align with `drop_elaboration` semantics; add a crash-class regression suite.
- **Evidence.** A2d 3/3 `0xC0000374`; C2, T2 single-move crashes; IR `%heap_str_84` aliased + multiple
  `shahin_free`; `arena_to_mir.rs:930-1006` (`drop_all_active_locals`, `type_needs_drop_static`),
  translated at `mir_to_ir.rs:2674-2688, 2801-2813`, runtime `src/qamar/runtime.c:800`.
- **Prerequisites.** None (safety-first, independent).
- **Exclusions.** No drop-order/leak checker here; no changes to legacy drop path.
- **Acceptance criteria.** `v00b`, `v02`, `c2` arena runs exit 0 with single-free IR (verified by
  `fdrop` count per buffer); **100 consecutive runs without `0xC0000374`** on the regression corpus;
  ownsec suite remains 33/36 (no regressions introduced).
- **Verification.** Direct-exe crash harness; IR inspection; dual-path parity.
- **Approval required.** YES — drop-semantics change on the arena path.

### Scope 7 — Division/remainder runtime safety
- **Objective.** Define and implement the zero-divisor policy for `sdiv`/`srem`.
- **Evidence.** `mir_to_ir.rs:7392-7394` (unguarded); ownsec_27/28, 36 non-asserting.
- **Prerequisites.** Policy decision (panic-diagnostic vs constant-fold-time rejection vs
  runtime-checked).
- **Exclusions.** Floating-point NaN/Inf policy.
- **Acceptance criteria.** Per ratified policy: `1/0` and `5%0` produce the specified compile-time
  error or contained runtime diagnostic, never a silent division trap; regression probes added.
- **Verification.** Driver runs; codegen IR inspection.
- **Approval required.** YES — language-level policy (spec/03_operators.md).

### Scope 8 — `--force` bypass behavior
- **Objective.** Audit all `use_force` sites (11 in `main.rs`) and ratify which diagnostic classes may
  be bypassed; ensure the memory-safety/ownership class is never silently bypassed in CI.
- **Evidence.** 11 `use_force` sites; all fatal gates conditioned on it.
- **Prerequisites.** Scope 1 (authoritative class list).
- **Exclusions.** No change to flag semantics beyond the ratified policy.
- **Acceptance criteria.** Table of the 11 sites with bypass class and risk; CI forbids `--force` for
  the ownership/memory-safety classes; documentation updated (`spec/verifier_levels.md`).
- **Verification.** Static audit + CI config review.
- **Approval required.** YES — policy.

### Scope 9 — Test integrity and coverage
- **Objective.** De-vacuate the soundness harness; triage the 27 hidden findings into
  probe-artifact vs genuine; fix keyword drift; strengthen assertion strength.
- **Evidence.** `sh_soundness_audit.rs:243` vacuous; 27/52 hidden (N6); `ownsec` 33/36.
- **Prerequisites.** None.
- **Exclusions.** No production compiler—defect fixes (those belong to other scopes).
- **Acceptance criteria.** `|| true` removed; hidden-finding count is auditable and each finding has
  a disposition; `صواب/كسر/استمر` probes rewritten to lexer-valid tokens; suite CI-failing on
  confirmed defects (not just artifacts).
- **Verification.** `cargo test -- --nocapture` re-run; findings delta report.
- **Approval required.** YES — test contract (what may fail CI).

---

## 7. Dependency graph

```
Scope 6 (drop/double-free)      — P0, independent, first
Scope 2 (loop dataflow)         — P0, independent of 6
      │
Scope 1 (gate authority)     ← Scope 9 (test integrity) · SCOPE decisions 6+2 verdict classes
Scope 4 (borrow/parity)      ← Scope 1 · Scope 2 · Scope 3
Scope 3 (Option Copy)        — independent (semantic contract; spec ADR)
Scope 5 (MIR validation)     ← Scope 9
Scope 7 (division)           — independent (codegen hardening)
Scope 8 (--force)            ← Scope 1 (class list)
Scope 9 (test integrity)     — foundational, may start immediately, unblocks 1/5
```

Suggested execution order: **6 → 2 → 9 → 1 → 4 + 3 → 5/7 → 8** (safety and enforcement first;
contract and parity next; hardening and policy last). Scopes 3, 5, 7, 9 can run in parallel with
6/2 as CI-gated tracks; 1, 4, 8 are dependent on upstream verdict-change decisions.

---

## 8. Acceptance criteria (global)

- Every P0 scope ships with: a regression fixture, a driver E2E test on the affected path, and a
  parity check showing the other path's behavior.
- The crash class `0xC0000374` on arena-path moved strings is abolished (100-run regression clean);
  any reintroduction fails CI.
- No ownership diagnostic may be silently ignored on a non-`--force` default or `--arena` run after
  Scope 1; the harness and the driver return identical verdict classes.
- The 14-row matrix is re-evaluated after each scope; rows move only with fresh evidence and
  documented dispositions.
- Frozen-spec deviations (Option Copy, loop-move rule, `--force` policy) each carry a C2/C3 ADR per
  `spec/04_ownership.md` §9 before implementation.

---

## 9. Verification strategy

- **Freshness.** Every claim verified with a fresh driver build and fresh executables (fingerprinted);
  no stale binaries; `-j1`; explicit env as §2.1.
- **Dual-path matrix.** A fixed corpus run on legacy and `--arena` in CI (verdict classes compared).
- **Crash-class suite.** Direct-exe harness asserting non-crash (and, longer-term, leak checks) on the
  moved-string corpus; optional gflags/Application Verifier or a heap trace to confirm free-count
  per buffer before closing Scope 6.
- **IR inspection.** `fdrop_free_N` count per heap `%heap_str_*` as an automated regression signal
  (single allocation ↔ single free).
- **Adversarial suites.** ownsec 36, soundness de-vacuated, e2e gate halt, gate battery — re-run per
  scope with a documented delta.
- **Static anchors.** `sdiv/srem` (7392-7394), `mir_to_ir` panic sites (re-verify 2212/2227 in the
  current tree before Scope 7), `arena_to_mir.rs:862` aliasing, before their respective scopes close.

---

## 10. Production-readiness gates

A scope is closed and the next phase authorizable only when **all** of:

1. Fresh dual-path CI is green (regression delta = 0 for unrelated suites).
2. Its acceptance criteria (§6) are demonstrably met with evidence artifacts linked.
3. The affected matrix rows (GAP-01…14) carry updated dispositions with citations.
4. All required architectural approvals (noted per scope) are recorded.
5. Any frozen-spec deviation has an approved C2/C3 ADR.
6. No hidden vacuous gate remains for the affected class (Scope 9 prerequisite).
7. The crash-class suite shows 100 clean runs for the resolved incident class.
8. Documentation (`spec/*`, `docs/compiler/decisions/*`) is updated.

**Release gate for the Arena path:** `--arena` may not ship the moved-string double-free class; the
minimum exit criteria are Scopes 6 + 2 + 1 on the arena path, or an explicit scope-cut decision
(feature-flag/experimental-only) with the defect recorded as a known blocker.

---

## 11. Open questions and limitations

- **`--arena` deployment status.** `main.rs:1279` marks the arena path experimental; the default
  driver path is legacy. Severity of GAP-04/01 therefore depends on whether `--arena` is shipping;
  the suites test the arena pipeline (`sh_ownsec_01_adversarial.rs:10-11`).
- **Crash attribution precision.** `0xC0000374` + aliased-pointer IR + legacy-clean control is
  consistent with and strongly indicative of a double-free; a native heap trace (gflags/AV) is the
  remaining confirmation before Scope 6 closure.
- **Hidden-finding triage.** The 27 soundness findings mix probe-authoring artifacts and genuine
  divergences; only `own05` is relied on here (corroborated by ownsec_15).
- **Prior-session anchors.** `mir_to_ir.rs` 2212/2227 and `arena_to_mir.rs:862` predate the current
  tree (anchors shifted); re-verify before scopes that depend on them.
- **No files modified.** Only the two deliverables (`…SH-AUDIT-OWNSEC-02-…triage.md`, this plan) and
  one disposable untracked cache byproduct were created; all pre-existing dirty work and untracked
  artifacts preserved.

---

**COMPREHENSIVE REMEDIATION PLAN DELIVERED — READ-ONLY INVESTIGATION — NO IMPLEMENTATION PERFORMED — AWAITING ARCHITECT REVIEW**