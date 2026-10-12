# SH-AUDIT-OWNSEC-02 — Evidence Triage and Coverage Authority Review

**Mode:** READ-ONLY (no production source, tests, fixtures, or contracts were modified, staged,
committed, or deleted).
**Date:** 2026-10-09
**Baseline:** `milestone/i9.3` @ `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` (2026-09-07)
**Audit inputs named by the brief:** `AUDIT_REPORT.md`, `FINDINGS.md`, `TEST_CATALOG.md`,
`COVERAGE_GAPS.md` — **none exist in the tree** (see §2).
**Toolchain:** cargo/rustc 1.97.1, host `x86_64-pc-windows-gnu`, `SHAHIN_LLVM_PREFIX` =
nested `wtd/clang+llvm-18.1.0-...-msvc`, `-j1` (avoids `os error 1455`).

---

## 1. Baseline and working-tree preflight

| Check | Result |
|---|---|
| `git rev-parse HEAD` | `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` |
| `git branch --show-current` | `milestone/i9.3` |
| `git status --porcelain -uall` (session start) | 424 lines — all pre-existing dirty work, none mine |
| `git status --porcelain -uall` (session end) | 426 lines = +1 untracked cache file (`?? target/target/cache/incremental_cache.json`, a driver/cargo byproduct of this session's evidence runs, not pre-existing work; left untouched per read-only mandate) + the deliverable itself |
| Deliverable path pre-check | `wtd/docs/compiler/SH-AUDIT-OWNSEC-02-evidence-triage.md` did not exist (verified before writing) |

Evidence logs, fixtures, and produced executables were written **only** under
`C:\Users\user\AppData\Local\Temp\opencode\sh_audit_probe\ownsec02\` and the probe dir — never in the repo.

**Fresh-build policy:** `cargo build --bin shahin` and `cargo test` recompiled the driver and test
binaries this session (`target\debug\shahin.exe`, built 2026-10-09 22:27). No stale binaries were
used as evidence. Exit codes below are `$LASTEXITCODE` of freshly-run processes.

### 1.1 Suites re-run this session (fresh)

| Suite | Command | Result (this session) |
|---|---|---|
| `sh_ownsec_01_adversarial` (36 tests) | `cargo test -j1 --test sh_ownsec_01_adversarial` | **33 passed / 3 failed** (`ownsec_10`, `ownsec_15`, `ownsec_19`) |
| `sh_soundness_audit` (3 tests) | `cargo test -j1 --test sh_soundness_audit -- --nocapture` | 3 passed — vacuous gate hides **27 probe findings** (`Total probes: 52, Findings: 27`; §6 GAP-14) |

All three ownsec failures and all 27 soundness findings are **pre-existing** in the tree (none
introduced by this review).

---

## 2. Input availability and reconstruction methodology

The four named audit inputs do **not** exist anywhere in the workspace:

```
grep "COVERAGE_GAPS|TEST_CATALOG|FINDINGS\.md|AUDIT_REPORT\.md" A:\wtd   →  only unrelated
matches (plans/STRESS_FINDINGS.md doc references; a deleted-path entry in the SH-AUDIT-PREP-01
preflight listing)
```

Consequently this triage:

1. Treats the brief's own pairings as fixed anchors: **F-13 ↔ GAP-01** (loop-move fixture and its
   proposed reproducer) and **F-14 ↔ GAP-02** (`Option<عدد>` Copy semantics / `own05`).
2. Reconstructs the remaining GAP-01…GAP-14 rows **from primary evidence** (the ownsec suite's 16
   sections, spec invariants, prior SH-AUDIT-PREP-01 evidence, and this session's fresh runs), and
   marks the mapping as **reconstructed** — it must be reconciled against `COVERAGE_GAPS.md` when
   that artifact surfaces.
3. Does **not** treat any "CONFIRMED"-style label from prior reports as independent proof; every
   classification below cites a primary source or a fresh run.

---

## 3. Track A — Reconcile F-13 and GAP-01 (loop move / unconditional `break`)

### 3.1 The fixture as written (`ownsec_10`)

`tests/sh_ownsec_01_adversarial.rs:204-212`:

```
دالة main() -> عدد { متغير س = "نص"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0 }
```

- **Does it violate INV-MEM-05 on any executable path? No.** `اكسر` (Break) is unconditional; the
  loop body therefore executes at most once; `س` is never used after the move. There is no
  reachable second move and no post-loop use.
- **Behavior this session:** ownsec_10 **FAILED** (`ACCEPT_INVALID: program should be rejected but
  was accepted with no errors`). Driver re-run: arena `--arena` printed `✅ تحليل الملكية ناجح!` and
  compiled + ran an executable; legacy (default) **accepted** too (`exit=0`).
- Interpretation: rejecting the fixture is a sound **precision** choice (conservative "may iterate
  again" reading, §3.2); accepting it is what both production engines currently do. `ownsec_10`'s
  assertion encodes an over-strict expectation relative to both engines — it is a spec-precision
  claim, not a demonstrated safety violation.

### 3.2 The proposed reproducer without `break` — `طالما (شرط) { متغير ص = س }`

**Syntax validity.** `طالما` (While) is a valid keyword (`src/lexer.rs:330`); a parenthesized
condition slot accepts arbitrary expressions. A bare identifier `شرط` is grammatically valid but
must resolve at semantic analysis, otherwise it is rejected as `[errorE20001] المتغير 'شرط' غير
معرّف`. Note: the natural boolean literal `صواب` is **not** a keyword in this build — true/false
are `صحيح/صح/نعم` and `خطا/خطأ/لا/كاذب` (`src/lexer.rs:332-338`) — verified by
`[errorE20001] المتغير 'صواب' غير معرّف` on both paths. Valid reproducers use resolvable
conditions; this session used the numeric forms below.

**Can the loop repeat? Yes.** The generated MIR/IR contains a back edge
(`br label %block_1` after `%7 = icmp slt i64 %6, 2`).

**Should the ownership analysis reject it? Yes** under a back-edge reading of INV-MEM-05
("Using a value after it has been moved is a compile-time error"): iteration ≥ 2 re-executes the
move of `س` with no re-initialization. The **legacy engine already enforces exactly this**
(`[errorE40001] Use of moved value: local 0 … was moved at Location { block: 2, statement: 1 }` —
the same statement re-executing across the back edge).

### 3.3 Fresh results (driver, both paths)

| Probe (fixture in probe dir) | Legacy (default) | Arena (`--arena`) |
|---|---|---|
| `repro_no_break.sha` — `طالما (1 == 1) { متغير ص = س }` | **REJECT** `exit=1`, `[errorE40001] Use of moved value` | **ACCEPT** — `✅ تحليل الملكية ناجح!`, MIR ok, codegen ok, exe emitted (infinite loop, run hung) |
| `repro_bounded.sha` — `طالما (ت < 2) { متغير ص = س; ت = ت + 1 }` | **REJECT** `exit=1`, `[errorE40001]` | **ACCEPT** — compiled + ran; **executable crashed `0xc0000374` (STATUS_HEAP_CORRUPTION)**; IR shows `fdrop_free_N` on the moved `نص` each iteration ⇒ double-free of the same buffer |
| `repro_break.sha` — ownsec_10 text (with `اكسر`) | ACCEPT `exit=0` | ACCEPT (ownsec_10 ACCEPT_INVALID) |
| `repro_cond_var.sha` — `متغير شرط = صواب; طالما (شرط) {...}` | REJECT `exit=1` `E20001` (`صواب` not a token) | REJECT `exit=1` (same) |

### 3.4 Track A disposition

- **F-13/GAP-01 core finding:** the real gap is not the `break` version but the **back-edge
  re-move**, and it is a **CONFIRMED DEFECT on the arena path**: the arena OwnershipPass analyzes the
  loop body exactly once (`visit_while_statement` `ownership_pass.rs:561-569`;
  `visit_loop_expression` `:729-745` — body visited once, no iteration/back-edge state restoration),
  so it never sees the second move, and `--arena` then compiles and executes a program whose
  iteration-2 behavior double-frees (§3.3). The legacy path covers the same program (E40001).
- Fixture itself: **PARTIAL COVERAGE** — test asserts reject, both engines accept; the test is
  conservative-precision, not a soundness requirement, unless the binding decision is to be
  conservative for loops (then a documented, isolated semantic change).
- Practical severity depends on deployment: `--arena` is flagged "experimental" (`main.rs:1279`)
  while the **default driver path is legacy** (which rejects). The ownsec/soundness suites,
  however, test the arena pipeline (§5.3).

---

## 4. Track B — Reconcile F-14 and GAP-02 (`Option<عدد>` Copy semantics)

### 4.1 Type representation chain

- Source level: `بعض(42)` ⇒ `ShahinType::Optional(Box<عدد>)` (`semantic/mod.rs:125`).
- Arena level: `ArenaTypeKind::Optional(TypeId)` (`semantic_arena.rs:87`) — a **distinct kind**,
  registered via `optional_type()` (`:991-996`).
- MIR/LLVM level (fresh run, `arena_opt` log): `بعض(42)` lowers to `enum_خيار<عدد>` with
  `{ "tag": Int(0), "data0": Int(42) }` — an **enum-like canonical representation**.
- Internal inconsistency: `semantic/mod.rs:280` documents Optional as "a struct with: { value,
  is_some }", while the MIR uses the enum (tag/data0) layout (`BLK-1` canonical Optional/Result
  representation, `semantic_arena.rs:193-309`). Two canonical views exist.

### 4.2 Copy classification — where and how

- Legacy classification: `to_type_kind` maps `ShahinType::Optional(_) => SemanticTypeKind::Move`
  **unconditionally** (`semantic/mod.rs:664-665`).
- Arena classification: `type_properties_for_kind` (`semantic_arena.rs:1173-1250`) implements the
  spec's constituent rule for **Struct** (`:1219-1225`, "Copy if ALL fields Copy") and **Enum**
  (`:1231-1240`, "Copy if discriminant and ALL payloads Copy"), but **`ArenaTypeKind::Optional`
  has no case** and falls into the move-only catch-all (`:1242-1248`, `is_copy:false, is_move:true,
  is_drop:true`).
- ⇒ `Option<عدد>` is classified **Move** by both classifiers, even though under §3.8/§3.9 of the
  frozen spec (constituent derivation) `Option<عدد>`'s payload and tag/data are all Copy and would
  derive **Copy**.

### 4.3 Spec contract

`spec/04_ownership.md` (frozen 2026-07-20):
- §3 type-category table has **no Optional/Option row** (only primitives, String, Array, Slice,
  Pointer, Reference, Struct §3.8, Enum §3.9, Trait Object).
- §3.8 Struct: "Move if any field is move; **Copy if all fields copy**".
- §3.9 Enum: "Move if any variant move; **Copy if all copy**".
- §4.1: "All values are moved by default … unless the type implements `نسخ_مباشر`".

The spec neither establishes nor forbids `Option<عنصر-نسخ>` being Copy; the derived-constituent
rule implies Copy for `Option<عدد>`, but no explicit contract row exists. ⇒ **CONTRACT NOT
ESTABLISHED** for Optional Copy semantics, with the implementation (unconditional Move) diverging
from what §3.8/§3.9 would derive, and the tests encoding the derived expectation.

### 4.4 Test evidence

- `own05_option_copy_reuse` (`tests/sh_soundness_audit.rs:127`): fixture is
  `دالة main() -> عدد { متغير س = بعض(42); طابق س {...} طابق س {...} ارجع 0 }` with
  `must_compile: true`. The probe is **meaningful in intent** (real fixture, real positive control),
  but it is hosted by a **vacuous harness** (`assert!(finding_count == 0 || true, ...)` at
  `:243`), so its outcome never gates. Fresh `--nocapture` run: **27 findings are hidden today**,
  including `own05_option_copy_reuse [REJECT_VALID]` (the F-14 case) — the probe currently fails
  and nobody is blocked by it.
- `ownsec_15_match_copy_reuse_accepted` (non-vacuous mirror, `sh_ownsec_01_adversarial.rs:262-269`):
  **FAILED** this session — `REJECT_VALID` with **3** diagnostics from OwnershipPass
  (`لا يمكن استخدام المتغير: UseAfterMove{...}` ×1, `لا يمكن نقل الملكية: UseAfterMove{...}` ×2),
  i.e., the first `طابق` consumes `بعض(42)` and the second is a use-after-move.
- Complement suite evidence: `ownsec_13`/`ownsec_14` (non-Copy `Option<نص>` consumption) **PASS** —
  the unconsumed-ness is specific to Copy payloads, which the classifiers do not model for Optional.
- Legacy driver result for the same program: **REJECT** with
  `[errorE20001] المتغير 'ق' غير معرّف` ×2 — a different, misleading diagnosis (the pattern binding
  `ق` on the second match is reported as an undefined variable rather than a use-after-move):
  diagnostic-quality defect on the legacy path.
- Driver vs harness: on `--arena` the driver prints the 3 OwnershipPass diagnostics under
  `⚠️ نتائج تحليل الملكية:` and **continues** — MIR ok, codegen ok, executable ran, `exit=0`
  (§5.3). Harness-level rejection ≠ driver-level rejection.

### 4.5 Track B disposition

- **CONFIRMED DEFECT (test-encoded contract):** both engines reject `Option<عدد>` reuse that the
  ownsec/soundness tests assert must compile; `ownsec_15` fails today; `own05` is hidden by a
  vacuous gate.
- **CONTRACT NOT ESTABLISHED:** the frozen spec has no Option row; the divergence is against the
  derived §3.8/§3.9 rule, not an explicit written rule.
- Known-artifact cross-check: `docs/GLOBAL_GAP_MATRIX.md` rows L-01 (`Option<T> not Copy in
  TypePropertyMap — own05 conservatively consumes non-Copy Option — P0-B follow-up — Dedicated Type
  System task`, line 144) and line 215 (`Option<T> Copy propagation | Architectural; needs dedicated
  Type System task`) document this as a known, open, architectural gap. The tree itself does not
  claim it fixed.
- Safety impact: `Option<عدد>` payload is scalar (Copy); runtime memory safety is not implicated.
  Impact is precision/contract and match-consumption ergonomics, plus misleading legacy diagnostics.

---

## 5. Track C — Arena enforcement authority

### 5.1 Arena path (`shahin --arena`) — what actually executes

| Stage | Location (current tree) | Authority |
|---|---|---|
| SemanticArena analyze | `main.rs:1311-1359` | **Fatal** — `sema.valid == false` and no `--force` ⇒ `exit(1)` at `:1355` |
| Shadow-mode type engine | `main.rs:1301-1325` | Report-only (shadow comparison) |
| **OwnershipPass run** | `main.rs:1403` | **ADVISORY** — diagnostics printed as `⚠️ نتائج تحليل الملكية:` (`:1411-1419`), **no exit**; compilation continues |
| ArenaToMir MIR gen | `main.rs:1433-1491` | **Fatal** on `arena_mir_errors` (`:1489`) |
| `mir_validator::validate_all_mir` | `main.rs:1501-1545` | **Fatal** unless `--force` (`:1543`) |
| Pass-manager `mir-validate` (pre/post optimization) | `main.rs:1673-1683`, `:1731-1741` | **Fatal** unless `--force` (arena branch) |
| LLVM codegen + execute | `main.rs` 4c/5/6 stages | Runs produced exe |

**Ownership verdict authorities on the arena path:** semantic/type errors (fatal) + OwnershipPass
(advisory) + structural MIR validation (fatal). **Absent on the arena path:** NLL,
drop elaboration, region inference, borrow checking → polonius — these run **only** in
`ast_to_mir.rs:584-635` (the legacy MIR-generation path).

### 5.2 Legacy (default) path — what actually executes

| Stage | Location | Authority |
|---|---|---|
| Semantic analysis (Arena-backed analyzer) | `main.rs:1969-2013` | **Fatal** on `session.diagnostics.has_errors()` (`:2011`) |
| `generate_mir_from_program` ⇒ NLL `insert_automatic_drops` / `drop_elaboration::elaborate_drops` / `nll::validate_nll` / `region_inference::validate_region_constraints` / `borrow_check::borrow_check` | `ast_to_mir.rs:579-635` | Errors merge into session diagnostics |
| MIR/NLL error gate | `main.rs:2117-2133` | **Fatal** (`exit(1)`) unless `--force` (`:2129`) |
| Pass-manager `mir-validate` (pre/post) | `main.rs:2193-2199`, `:2255-2261` | **Warning-only** ("⚠ تحذير بعد canonicalize / after optimizations") — never fatal, even without `--force` |
| LLVM codegen + run | — | — |

### 5.3 Consolidation — where compilation continues after diagnostics

1. **Arena OwnershipPass diagnostics**: printed, ignored (`main.rs:1405-1419`). Demonstrated: the
   F-14 program with 3 use-after-move diagnostics still compiled to an executable and ran
   (`exit=0`); the bounded loop-move program (which produced no OwnershipPass diagnostics at all)
   compiled and crashed (§3.3).
2. **Legacy `mir-validate`**: degraded to warnings on the default path.
3. **`--force`**: bypasses every fatal gate on both paths.

**Harness-vs-driver divergence (must be stated plainly):** both audit harnesses
(`sh_ownsec_01_adversarial.rs` `audit_probe`; `sh_soundness_audit.rs:59-65`) collect
`sema.diagnostics + ownership.diagnostics + arena_to_mir errors` and treat **any** diagnostics as
rejection. The **shipped driver** treats OwnershipPass diagnostics as advisory on `--arena`. The
suites therefore assert a stronger arena authority than the driver provides; E2E-style claims
scoped to the driver must re-check against `main.rs:1405-1419`.

**Gate status (unchanged):** zero references to `ownership_gate|OwnershipForward|GateVerdict|
GateReport|pipeline_decision` in `main.rs`; `OwnershipForward::new` exists only inside the
untracked `src/ownership_gate.rs`; `register_default_pipelines`
(`pass_manager/manager.rs:223-231`) omits the gate.

---

## 6. Track D — Fourteen-row coverage disposition matrix

Mapping reconstructed from primary evidence (see §2). Categories used per the brief:
`CONFIRMED MISSING COVERAGE`, `CONFIRMED DEFECT`, `PARTIAL COVERAGE`,
`CONTRACT NOT ESTABLISHED`, `NOT APPLICABLE TO CURRENT LANGUAGE/PATH`.

| # | Gap (reconstructed) | Evidence anchor | Disposition |
|---|---|---|---|
| GAP-01 | Loop/CFG-sensitive move tracking (F-13) | `ownership_pass.rs:561-569,729-745`; ownsec_10 FAIL; repro_no_break/bounded fresh runs (§3.3) | **CONFIRMED DEFECT** (arena path: iteration-2 move undetected; legacy covers via E40001). Fixture-with-break itself is a precision over-claim → **PARTIAL COVERAGE** |
| GAP-02 | Optional Copy classification (F-14) | `semantic/mod.rs:664-665`; `semantic_arena.rs:1242-1248` vs `:1219-1240`; ownsec_15 FAIL; own05 REJECT_VALID hidden; L-01/L-215 | **CONTRACT NOT ESTABLISHED** (spec silent) with **CONFIRMED DEFECT** vs test-encoded contract and derived §3.8/§3.9 rule; legacy diagnostic misleading (E20001 for `ق`) |
| GAP-03 | Arena enforcement authority (borrow/NLL/region/drop-elab) | `main.rs:1403-1419` advisory; absent on arena vs `ast_to_mir.rs:584-635` | **CONFIRMED DEFECT** (authority gap; harness-vs-driver divergence documented §5.3) |
| GAP-04 | Runtime double-free via arena loop re-move | `repro_bounded` exe crash `0xc0000374`, IR `fdrop_free_N` | **CONFIRMED DEFECT** (INV-MEM-01/05/09-in-spirit on `--arena`; mechanism consistent with double-free of the moved `نص`) |
| GAP-05 | Drop correctness / use-after-drop / missing-drop (INV-MEM-06/08) | drops ARE emitted on arena (`fdrop_*` in IR) without an ownership-level drop checker; no drop-order/use-after-drop verifier on either path | **CONFIRMED MISSING COVERAGE** (no checker; the fdrop machinery is what enabled GAP-04) |
| GAP-06 | Data races (INV-MEM-07) | `ShahinType::Future` exists (`semantic/mod.rs:121`); no spawn/await/thread builtin found on either compile path | **NOT APPLICABLE TO CURRENT LANGUAGE/PATH** (no concurrency construction compiles to shared-state on the current paths) — do not infer a race guarantee from the Future type; **CONTRACT NOT ESTABLISHED** if async is planned |
| GAP-07 | MIR type-check mismatch discard (`mir_type_check.rs:83-85`) | ownsec_31/32 **PASS** (semantic layer still rejects both type-mismatch programs) | **PARTIAL COVERAGE** — semantic-level rejection covers the behavior; the MIR-level discard is silent-and-redundant, not demonstrated exploitable |
| GAP-08 | MIR validation scope | `main.rs:1501-1545` fatal (arena); `:2193-2261` warning-only (legacy) | **CONFIRMED MISSING COVERAGE** on the **default** path (validators never gate legacy) |
| GAP-09 | Codegen safety: `mir_to_ir` panic surfaces + `sdiv`/`srem` by zero (`mir_to_ir.rs:2212,2227,7392-7394`, offset-0 default ~1609 — prior-session anchors, tree shifted since) | ownsec_27/28, ownsec_36 non-asserting; driver runs reached codegen | **CONFIRMED MISSING COVERAGE** (no runtime guard verified; line anchors require re-verification — §8) |
| GAP-10 | Gate verdict surface (OwnershipForward unwired) | `main.rs` gate refs = 0; `ownership_gate.rs` untracked; ownsec_29/30 exist but print-only; b23 fixture inversion (prior-session E2E evidence) | **CONFIRMED MISSING COVERAGE** (authority never wired; no ACCEPT/HARD REJECT/NO VERDICT surface emitted) |
| GAP-11 | Parser/adversarial & syntax-surface resilience | ownsec_22-26 PASS (robust to empty/null/truncated UTF-8); **ownsec_19 FAIL** — `هيكل نقطة { س عدد ص عدد }` parse error (`نتوقع '}' لإغلاق الهيكل، لكن وجدنا: Type("عدد")`), while frozen spec §4.3 example uses the same space-separated multi-field form; recursive-descent depth cap absent (`parser.rs:76` iteration cap only) | **PARTIAL COVERAGE** — malformed-input robustness good; **CONFIRMED DEFECT/DRIFT**: multi-field struct declarations require a separator unknown to the frozen spec example; no recursion-depth cap → **CONFIRMED MISSING COVERAGE** (DoS surface) |
| GAP-12 | Unsafe surface / aliasing | 190 lines containing `unsafe` in `src/` (excl. vendored `rust-1.94.1/`, fresh count); arena pool aliasing (`arena_to_mir.rs:862`, prior-session anchor — shifted since) | **CONFIRMED MISSING COVERAGE** (no Miri/sanitizer pass; audits are static-only) |
| GAP-13 | Generic substitution bypass | ownsec_34 (print-only, no assertion); generics documented in `docs/compiler/e15_gate_report.md` | **PARTIAL COVERAGE** — probe exists but is non-asserting; bypass not demonstrated; cannot be claimed clean |
| GAP-14 | Vacuous soundness harness | `sh_soundness_audit.rs:243` `assert!(finding_count == 0 || true, …)`; fresh `--nocapture`: **27/52 hidden findings** incl. `own05 REJECT_VALID` and keyword-drift probes (`صواب` E20001 on both paths; `كسر`/`استمر` in cf04-06 not keywords — Break/Continue are `اكسر`/`اكمل`, `lexer.rs:342-344`) | **CONFIRMED DEFECT** (test-quality): the suite gates nothing; many hidden findings are probe-authoring artifacts, but `own05` is a genuine contract divergence (→ GAP-02) |

---

## 7. Recommended isolated follow-up scopes (ordered by safety impact)

Each scope is isolated, test-first, and respects the frozen-spec change procedure
(`spec/04_ownership.md` §9) where semantics are involved.

1. **P0 — Arena loop-move detection (kills the double-free).** Add back-edge/iteration handling so
   a move inside a repeatable loop body requires re-initialization before the back edge (mirror the
   legacy E40001 rule) in `OwnershipPass` (or gate `--arena` MIR on the legacy move checker). Isolated
   reproducer tests: `repro_no_break`, `repro_bounded` (must-reject), `repro_break` (documented
   disposition). Regress `ownsec_10` per the binding decision (§3.4).
2. **P0 — Decide and document arena ownership authority.** Either make OwnershipPass fatal on
   `--arena` (`main.rs:1405-1419`) or wire the OGA gate per roadmap; and close the harness-vs-driver
   divergence so suite verdicts equal driver verdicts.
3. **P1 — Optional Copy contract (F-14).** C2/C3 ADR per spec §9 defining whether `Option<T>` is
   Copy-if-`T`-Copy (derived rule), then align both classifiers (`semantic/mod.rs:664-665`,
   `semantic_arena.rs` Optional case), fix the legacy match-consumption E20001 diagnostic for `ق`,
   and flip `ownsec_15`/`own05` assertions to the ratified contract.
4. **P1 — De-vacuous the soundness harness.** Replace `|| true` with `|| run_vacuous_reexec`
   / a real boolean; re-baseline the 27 findings; triage probe-authoring drift (`صواب`, `كسر`,
   `استمر`, `&&`/`||`/`!` tokens) vs genuine defects, keeping `own05` visible.
5. **P1 — mir-validate severity on the legacy path.** Migrate warnings (`main.rs:2193-2261`) to
   fatal with the canonicalize false-positive guard, matching the arena branch (`:1673-1741`).
6. **P2 — Codegen safety.** Guard `sdiv`/`srem` by zero and re-verify `mir_to_ir` panic anchors
   (`:2212,2227`) in the current tree; add runtime-decision tests for `1/0`.
7. **P2 — Parser recursion cap.** Add a depth limit (mirror the 10k iteration cap pattern) and a
   stack-overflow regression probe.
8. **P3 — Struct declaration grammar drift (ownsec_19).** Decide the multi-field separator
   contract and reconcile spec §4.3's example (`هيكل ملف_بيانات { معرف: عدد اسم: نص }`) with the
   parser; C1/C2 doc change.
9. **P3 — OGA gate wiring per roadmap** (only with implementation authorization; the gate remains
   unwired and this review performs no wiring).

---

## 8. Unresolved questions and evidence limitations

1. **Missing audit inputs.** `AUDIT_REPORT.md`, `FINDINGS.md`, `TEST_CATALOG.md`,
   `COVERAGE_GAPS.md` do not exist in the workspace. F-13/F-14/GAP-01/GAP-02 labels are used exactly
   as the brief defines them; the GAP-03…GAP-14 mapping in §6 is a reconstruction and must be
   reconciled with the authoritative coverage document if/when it appears.
2. **`--arena` deployment status.** `main.rs:1279` calls the arena path "experimental"; the default
   driver path is legacy (which rejects GAP-01's core case). Severity of the double-free (GAP-04)
   therefore hinges on whether `--arena` is a shipping surface. The audit suites test the arena
   pipeline — that is their documented premise (`sh_ownsec_01_adversarial.rs:10-11`).
3. **Crash mechanism attribution.** `0xc0000374` (STATUS_HEAP_CORRUPTION) plus the
   `fdrop_free_N`-per-iteration IR is consistent with a double-free of the moved `نص` buffer, but a
   debugger/heap trace was not run; a native heap profile would confirm.
4. **Prior-session anchors moved.** `mir_to_ir.rs` line anchors (panics 2212/2227, `sdiv`/`srem`
   7392-7394) and `arena_to_mir.rs:862` are from SH-AUDIT-PREP-01 and have shifted with the tree;
   they need re-verification before use.
5. **Boolean/operator token surface.** `صواب`/`كسر`/`استمر` are unverified tokens in probes; only
   the failing paths and E20001 behavior were observed. A full lexer-keyword vs suite-probe audit was
   not performed.
6. **Stdlib coupling.** The driver merges the stdlib text before compilation; the harnesses compile
   raw source. The reproducers here are stdlib-independent, but broader driver-level claims should be
   re-verified with stdlib loaded.
7. **b23 fixture inversion** (gate "must reject" fixture reaching the backend; gate "accept" fixture
   rejected by legacy borrow_check) is prior-session E2E evidence, not re-run this session.
8. **No files were modified or deleted.** The only repo-side byproduct of this session is the
   untracked incremental-cache file noted in §1; it is disposable and was created by evidence runs,
   not by editing.

---

**READ-ONLY REVIEW COMPLETE — NO IMPLEMENTATION PERFORMED**