# E3-F03 Pattern-Match Type Narrowing — Adversarial Investigation (Team 2)

Scope: `semantic_arena.rs` arena (authority) vs legacy `SemanticAnalyzer` (differential oracle)
for narrowed pattern bindings in expression match (`طابق`/`بعض`/enum variants).

Probe driver: `tests/sh_audit_e3_f03_team2.rs` (additive, discovery-only, no assertions).

## Result summary
- probes = 32, expectation-matched = 21/32, oracle-mismatch rows = 11
- genuine arena findings = 10 ACCEPT_INVALID (1 row, `d6`, is a probe-contract error, not a bug)
- REJECT_VALID = 0; E3 gate suite remained green (37/37) — no source tests touched.

## Confirmed ACCEPT_INVALID (arena accepts unsound programs)

| Probe | Symptom |
|---|---|
| a1 a2 a3 a4 x1 x2 | narrowed binding escapes its arm (other arm / default arm / after match) and is usable — type-polymorphically (numeric `*`, `نص` annotation) — accepted |
| e1 | arm-type consistency NOT enforced when fn return is unannotated (`ارجع 1` vs `ارجع "نص"`) |
| m1 m2 | `بعض(س)` / `لون::أخضر_داكن(س)` on an enum variant that does NOT exist — accepted when a `_` default suppresses exhaustiveness |
| n1 | payload arity mismatch (`نجاح(ق، ص)` where variant has 1 field) — 2nd binding silently accepted |
| d5 | duplicate variant arms: REJECTED by arena (correct, legacy misses) |

Legacy-only oracle gaps (category c — arena is correct): ctl1 b1 d3 f1 h1 (legacy does not
bind Option/enum payloads at all → rejects valid narrowing usage).
Legacy-only misses (arena enforcement is BETTER than legacy): d2 (missing variant),
bl1 (bool missing arm) — legacy exhaustiveness is bypassed because `normalize_program`
rewrites `طابق` into ConditionalExpression, so `semantic/mod.rs::analyze_match_expression`
(6214) is dead on the normalized path.

## Root cause (all confirmed at line level)

F1 — Scope leak. `semantic_arena.rs:4124-4128`: the Pattern branch visits the pattern
(`visit_node(arena, *p)`) BEFORE `push_scope()` (4158). `visit_pattern_identifier`
(5058-5065) then registers the binding in the scope ENCLOSING the whole conditional and
types its node as a fresh TypeVar (5063-5064). `narrowed_pattern_vars` is mem::take-reset
after each arm (4114/4161), so post-match resolution (`resolve` at 3811-3823) re-uses the
TypeVar declaration node type. TypeVar is skippable in `types_compatible` (2951/2207),
`check_type_compatible` (2947-2953), infix `*`/`+` (4476-4477) and return checks, so misuse
is silently accepted. x3 (if-condition) is REJECTED → the leaked type is TypeVar (not
Unknown), pinpointing the path.

F2 — Unannotated E4-F05 gap. `match_checker.rs:261-267` returns early when the first arm
body type is Unknown. Blocks that end in `ارجع` never set a node type
(`visit_block_statement` does not type the block), so unannotated fns skip the consistency
check; only the annotated path (return-type check) fires — e2 rejects, e1 slips.

F3/F4 — Unvalidated variant patterns. `narrow_pattern_bindings` (2992-3030) zips pattern
args to variant fields and simply leaves anything unmatched as the raw pattern TypeVar; a
non-existent variant name or extra binding produces no diagnostic, and a `_` arm clears the
exhaustiveness error.

## Minimal-fix direction (no source changes made)
1. F1: `push_scope()` before the Pattern arm visit + narrow (i.e. register pattern bindings
   inside the arm scope), or collect pattern-decl NodeIds and remove them from the enclosing
   scope after `pop_scope()`.
2. F2: have `visit_block_statement` propagate the terminal expression/return type to the
   block node so `check_arm_types` sees concrete types.
3. F3/F4: when disc is a known enum, verify variant name exists and arity == field count;
   emit the existing "لا يطابق أي فرع" style diagnostic instead of TypeVar fallback. Keep
   Unknown discriminants skippable (h1/c2 must stay permissive).

## Adversarial regressions to watch
- Scope reordering could disturb `closure_own_scope`/`active_captures` (3824) and
  out-of-scope `self`/`فارغ` resolution.
- Stronger `check_arm_types` could over-reject functions mixing literal/expression arms that
  currently rely on Unknown skips.
- Strict variant validation could break legacy-compatible programs that currently rely on
  the tolerant path, and 1-field `بعض(س)` binding patterns (E3 P1-b usage) must still pass.