# PARSER-DIAG-01 Treatment Plan + Diagnostic Contract — Draft for Review

Front: Diagnostic-only (PARSER-DIAG-01) · Date: 2026-09-06
Status: **APPROVED — 2026-09-06 (director). Arabic diagnostic text FROZEN. External behavior FROZEN.
G1 = canonical one + no cascade. Comma detection = implementation strategy, NOT contract.
G2/G3 APPROVED. Scope src/parser.rs FROZEN. New gate file FROZEN. Baseline FROZEN.**
Approval amendments (one, contractual): the diagnostic is defined by OBSERVABLE behavior, not by
its internal hook site; `§7` untouched; gates run BEFORE any source change, verified against
baseline, then implementation — G4-style.

## 0. Scope statement (frozen once approved)

- **BEFORE:** the invalid construction `مصفوفة [1, 2, 3]` produces a misleading 4-error cascade
  (one root-cause error + three recovery-noise errors).
- **AFTER:** the same construction produces **exactly one** targeted diagnostic with a remediation
  hint, and parsing recovers cleanly past `]` (no further noise).
- **Control-invariant:** the valid array-literal surface (`[elem, ...]`, `[]`, slices,
  single `[i]`) and the valid type-annotation comma (`مصفوفة[عدد, 100]`, `متغير م: مصفوفة[عدد, 100]`)
  remain **byte-identical in parse behavior** — zero diagnostics, zero AST drift, zero errors.

## 1. Root cause (Phase-1 evidence, REPORT_PARSER_ARRAY_FINDINGS + empirical re-run)

| # | Message | Emission site (src/parser.rs) |
|---|---|---|
| 1 | `خطأ: كنا نتوقع الرمز RBracket لكننا وجدنا Comma (pos:22)` | `peek_error` (2427-2433) via `expect_peek` (2242-2250) at regular-index branch (2522) |
| 2-3 | `لا يوجد معرب بادئ للرمز Comma في السطر (pos:23/25)` | prefix `_ =>` arm (1340-1342) during statement recovery |
| 4 | `لا يوجد معرب بادئ للرمز RBracket في السطر (pos:27)` | prefix `_ =>` arm (1340-1342) during statement recovery |

Recovery driver: `parse_program` advance-one-token loop (533-556). `مصفوفة` is a plain identifier
(never `Token::Type`), so `مصفوفة [...]` is always parsed as an **index**, whose grammar admits
exactly ONE index expression (or one slice form). A comma there is language-level misuse; the
user's likely intent (an array literal) is expressed by starting directly with `[`.

## 2. Diagnostic contract (EXTERNAL behavior — FROZEN)

The contract defines observable behavior only. The exact token/branch where the emitter is hooked
is an **implementation strategy** decided in Phase 4 — deliberately NOT frozen (a better stop-site
for the cascade may surface during implementation).

- **Triggers (external):** the invalid construction `مصفوفة [1, 2, 3]` (identifier followed by a
  `[...]` group containing a comma list) produces **exactly ONE** diagnostic and no follow-up
  cascade.
- **Emission:** exactly one Arabic diagnostic, stable-code style matching existing messages:

  ```
  خطأ: الفهرسة تقبل تعبيرًا واحدًا فقط؛ استخدم [العناصر، ...] للمصفوفة الحرفية (pos:{})
  ```

  (exact wording FROZEN — amendment only by director).
- **Recovery (external):** parsing recovers so that no subsequent diagnostic is produced by this
  statement or the statement-level resync.
- **Must NOT fire on:** expression-start array literal `[a, b, ...]`, `[]`, `[i]`, slices
  `[i:]` / `[:e]` / `[i:e]`, or the type-annotation comma `مصفوفة[عدد, 100]` /
  `متغير م: مصفوفة[عدد, 100]` — zero diagnostics on all of these, and the canonical fragment must
  NOT appear in their output (the new diagnostic must not be "stolen" by a valid path).
- **Implementation strategy (NOT contract):** Phase-1 located the root error at the regular-index
  branch of `parse_index_expression` (`src/parser.rs` ~2520-2524) and the cascade at statement
  recovery (~552-555; prefix `_ =>` 1340-1342). Canonical pairing (root error + no cascade) is
  expected by emitting there and consuming through the matching `]`; the exact spot may shift.
  No source change before the Phase-3 gates exist and are verified against the baseline.

## 3. What counts as SUCCESS / FAILURE

SUCCESS:
- invalid `مصفوفة [1, 2, 3]` yields exactly 1 diagnostic, message contains
  `الفهرسة تقبل تعبيرًا واحدًا فقط`, no recovery-noise messages anywhere in the program.
- valid surface unchanged: gates below all green; lib baseline 1705/0/7 and gates 16/16 identical.
- only `src/parser.rs` (and new gate file) are touched.

FAILURE / gate → HARD STOP + escalate (no auto-patch):
- any cascade still produces >1 diagnostic for the invalid construction;
- any valid-surface regression (array literal, slice, single index, empty literal,
  `مصفوفة[عدد, 100]` annotation) gains an error or an AST/token drift;
- any non-parser file differs; semantic/MIR/ownership/type/G4 contracts deviate;
- baseline numbers change.

## 4. Gates (Phase 3 — written BEFORE implementation; new file tests/parser_diag01_gates.rs)

- **G1 (Diagnostic cardinality):** `متغير م = مصفوفة [1, 2, 3]` (top-level AND inside a generic
  struct-method body) → **exactly ONE** diagnostic for the entire program; its message contains
  the canonical fragment `الفهرسة تقبل تعبيرًا واحدًا فقط`; zero cascade / follow-up messages
  anywhere in the program output.
- **G2 (regression, valid literal):** identical generic-body with `[1, 2, 3]` → zero parser
  errors, analyze/lower clean, canonical instance `علبه#ثاني__ad` present (pins the
  inside-generic-body path). The canonical fragment MUST NOT appear in the output (no "steal").
- **G3 (no unnecessary cascade / comma-in-brackets boundaries):**
  - G3a: `قيم[0]` (single index), `[5]` (single-element literal), `[]` (empty literal) → zero
    errors (owned surfaces; no steal).
  - G3b: annotation `متغير م: مصفوفة[عدد, 100]` and `مصفوفة[عدد, 100]` → zero errors; the type
    annotation comma keeps its own path; no steal.
  - G3c: `[1, 2, 3]` at expression start → zero errors (array literal survives).

## 5a. Out-of-scope empirical observation (NOT part of PARSER-DIAG-01)

Decomposition probe (2026-09-06, baseline) found a SEPARATE pre-existing parse gap: slice forms
`قيم[0:]` (2 errors) and `قيم[1:3]` (3 errors) do NOT parse cleanly today. This is unrelated to
the invalid index-comma cascade, is out of the Diagnostic-only scope, and is explicitly NOT fixed
here (no opportunistic fixes). Recorded for a potential future slice front; the canonical
PARSER-DIAG-01 message must NOT fire on slice tokens (the fix must not change slice handling).

## 5. Implementation (Phase 4 — after gates exist and are RED on current tree)

- Single edit in `src/parser.rs`, regular-index branch only. No other files. No opportunistic fixes.

## 6. Closure (Phase 5)

- Full verification (lib 1705/0/7 · gates 16/16 · parser_diag01_gates green).
- `REPORT_PARSER_DIAG01_CLOSURE.md` (evidence + decision record). Pending: commit decision by
  director (single-commit surface: src/parser.rs + tests/parser_diag01_gates.rs).
- Excluded by scope: semantic/MIR/ownership/type-system; I4/E17/MH lanes OUT; no probe cleanup.

## 7. Exclusions (frozen)

I4 / E17 / MH = OUT. No interpretation of their probe files. Untracked investigation probes stay
untracked (`tests/parser_diag01_probe.rs` retirees with this report; `tests/gap4_probe.rs` keeps
its documented intentional red). No KPI, no reopening of G1/G4 closed items.