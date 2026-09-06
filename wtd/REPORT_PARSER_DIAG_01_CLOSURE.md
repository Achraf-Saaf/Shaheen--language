# PARSER-DIAG-01 Closure Report — Diagnostic-only Front

Front: PARSER-DIAG-01 · Date: 2026-09-06 · Status: **CLOSED — execution verified, commit decision pending with director**

## 1. Decision record

- Plan `PLAN_PARSER_DIAG_01_TREATMENT.md` **APPROVED** by director (2026-09-06) with a contractual
  amendment: the diagnostic is defined by **observable external behavior** (diagnostic cardinality:
  exactly ONE canonical diagnostic + no cascade), not by its internal hook site. Comma detection =
  implementation strategy, NOT contract. `§7` untouched. Gates run BEFORE any source change.
- Arabic diagnostic text **FROZEN**:
  `خطأ: الفهرسة تقبل تعبيرًا واحدًا فقط؛ استخدم [العناصر، ...] للمصفوفة الحرفية (pos:{})`
- Scope frozen: only `src/parser.rs` + new gate file `tests/parser_diag01_gates.rs`. Baseline frozen.
- I4 / E17 / MH lanes = OUT. No opportunistic fixes. No KPI / no probe cleanup.

## 2. Root cause (Phase-1 evidence; full map in `REPORT_PARSER_ARRAY_FINDINGS.md` + re-run)

| # | Message (BEFORE) | Emission site (src/parser.rs) |
|---|---|---|
| 1 | `كنا نتوقع الرمز RBracket لكننا وجدنا Comma (pos:22)` | `peek_error` (2427-2433) via `expect_peek` (2242-2250) at the regular-index branch (`expect_peek(RBracket)`, ~2522) |
| 2-3 | `لا يوجد معرب بادئ للرمز Comma في السطر (pos:23/25)` | prefix `_ =>` arm (1340-1342) during statement recovery |
| 4 | `لا يوجد معرب بادئ للرمز RBracket في السطر (pos:27)` | prefix `_ =>` arm (1340-1342) during statement recovery |

Mechanism: `مصفوفة` is a plain identifier (never `Token::Type`), so `مصفوفة [...]` is always parsed
as an **index**, whose grammar admits exactly ONE index expression. A comma there is language misuse.
Recovery driver `parse_program` advance loop (533-556) then re-drives the residue `,2,3]` as
statements token-by-token, producing messages 2-4 (recovery noise). One root error + three noise
errors = the misleading 4-diagnostic cascade.

## 3. Implementation (Phase 4 — single edit, after gates existed and were RED on baseline)

- ONE edit in `src/parser.rs`, regular-index branch of `parse_index_expression` only. No other files.
- Strategy (not contract): when the peeked token after the start-index is `Token::Comma`, emit the
  single canonical diagnostic, consume through the matching `]` (peek-based loop, EOF-guarded), and
  return `None`. Statement recovery then has nothing left to cascade.
- Debug-verified token stance: the Pratt loop leaves the current token ON the last consumed element
  (`cur=Number(1)`); the lookahead is authoritative — invalid case `peek=Comma pos=22`, valid case
  `قيم[1]`-agnostic `م[1]` → `peek=RBracket pos=31`. Hence the check is on `peek_token_is`, which an
  earlier `current_token_is` attempt confirmed does not fire.

## 4. Behavioral BEFORE → AFTER (empirical, same construction `مصفوفة [1, 2, 3]`)

- BEFORE: `خطأ: كنا نتوقع الرمز RBracket لكننا وجدنا Comma (pos:22)` + `لا يوجد معرب بادئ للرمز
  Comma في السطر (pos:23/25)` + `لا يوجد معرب بادئ للرمز RBracket في السطر (pos:27)` — **4 messages**.
- AFTER: `خطأ: الفهرسة تقبل تعبيرًا واحدًا فقط؛ استخدم [العناصر، ...] للمصفوفة الحرفية (pos:22)` —
  **exactly 1 message**, no cascade.

## 5. Gate matrix (tests/parser_diag01_gates.rs)

| Gate | Pre-fix (baseline) | Post-fix |
|---|---|---|
| G1 top-level (cardinality: exactly one, canonical fragment, no cascade) | RED (4 msgs) | **GREEN** |
| G1 generic-body (same, inside a generic struct-method body) | RED (4 msgs) | **GREEN** |
| G2 valid literal `[1,2,3]` in generic body (zero errors; canonical instance pinned; no steal) | GREEN | **GREEN** |
| G3a single index / single-elem / empty literal surfaces (`قيم[0]`, `[5]`, `[]`) | GREEN | **GREEN** |
| G3b type-annotation comma `مصفوفة[عدد, 100]` keeps its own path (no steal) | GREEN | **GREEN** |
| G3c expression-start array literal `[1,2,3]` survives | GREEN | **GREEN** |

## 6. Verification evidence (post-fix) — TRUE regression anchor established

Full certification cycle completed across the ENTIRE workspace test graph (122 targets), per the
director's A-F sequence. The previous "2814/9" was a fail-fast-truncated sum; the true anchor is:

**122/122 test targets confirmed PASS · 3181 passed / 19 ignored · 0 FAILED**

| Evidence | Result |
|---|---|
| Full run (87 targets, alphabetical through mfc_a1) | all PASS, 0 FAILED — lib 1705/0/7, gap4_gates 16/16, golden_programs, golden_test, long_running_stress, all c*/e*/g*/dx* gates, certification tests |
| Targeted group 1 (22): ownership_* (12), probe_r4_* (5), test_alpha/arena/golden/regression | all PASS |
| Targeted group 2 (6): mfc_a3, sh_audit_* (3), sh_soundness_audit, stress_recursion | all PASS |
| `mfc_a2_instantiation_ceiling` | PASS, release isolated: 3/3, **2315.76s**, peak WS ~1.5GB — **execution-cost observation** (not a failure; 4096-instantiation ceiling is inherently heavy in any config). A2 = separate performance/ceiling lane, NOT opened. |
| `quality_million_fuzz` | PASS: 10,000,000 generated programs (9M lexer+parser, 900K semantic, 100K MIR), **0 ICE, 0 unexpected errors**, 734.3s, ~13,618 prog/s |
| `quality_stress_projects` | PASS: 5/5, 11.85s |
| `self_host_full_check` | PASS: 1/1, 1.82s, parser 0 errors (ownership errors expected — self-hosted code predates ownership checker) |
| `test_stress_pipeline` | PASS: 3 ignored by design, 0 failures |
| `parser_diag01_gates` | **6/6** ✓ |
| Additional session-confirmed | `mfc_a4` 3/3, `lang_validation` 10/10, `i4_pathb` 2/2, `mh_probe` 2/2, `partial_move` 15/15, `test_check` 2/2, `unary_minus` 10/10, `ice_regression_001` 5/5 |

Retired probes (untracked, now OUT of the graph): `tests/gap4_probe.rs` and
`tests/parser_diag01_probe.rs` — obsolete evidence artifacts whose assertions are contradicted by
the approved contract.

## 7. Aggregate-run methodology finding (validate with previous anchors)

`cargo test` defaults to fail-fast: the aggregate run stops at the FIRST failing target. The
intentional `gap4_probe` red caused every prior aggregate capture to stop there, so the ~51 targets
alphabetically after it were NEVER executed in prior "full suite" runs. The recorded sums (e.g.
2814/9) were truncated-by-fail-fast totals, NOT the true suite. Definitive rule (validated this
cycle): a FULL-suite baseline requires `cargo test --no-fail-fast` (or exhaustive per-target
verification). TRUE anchor = **3181 passed / 19 ignored / 0 failed across 122/122 targets.** This
changes no commit surface and no in-scope gate.

## 8. Out-of-scope observations (NOT part of this front)

- Separate pre-existing slice parse gap (`قيم[0:]` → 2 errors, `قيم[1:3]` → 3 errors), recorded in
  plan §5a. Untouched; the canonical message does not fire on slice tokens. Potential future front.
- `mfc_a2` at 4096 instantiations: execution cost (release 2315.76s, ~1.5GB peak) is a recorded
  observation requiring a SEPARATE performance investigation (decomposition of generation → semantic
  → instantiation → MIR → validation → LLVM → linking). Not a semantic failure; not opened here.

## 9. State / pending

- `src/parser.rs` MODIFIED (single in-scope edit, regular-index branch only — +17 lines). `tests/parser_diag01_gates.rs` untracked (commit candidate). Plan `PLAN_PARSER_DIAG_01_TREATMENT.md` + this report untracked (docs candidates).
- Pending director decisions: (1) **commit surface** = `src/parser.rs` + `tests/parser_diag01_gates.rs` as an INDEPENDENT source commit; docs (plan + this report) in a separate docs commit (per director: no mixing documentation with source correctness); (2) frozen G4 commits (G4-A/B+B-VAR-01, G4-05+gap4_gates) remain untouched; (3) no commit until director approves; no side-fixes; the +17 stays confined to the agreed branch.