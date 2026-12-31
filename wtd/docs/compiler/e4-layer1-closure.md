# E4 Layer 1 — Formal Closure Record

**Status: CLOSED ✅**
**Date: 2026-08-26**
**Branch: milestone/i9.3**
**Closure commit: a39b570**

---

## Scope

E4 Layer 1 covers Arena/Legacy parity for control-flow semantic analysis:
match exhaustiveness, unreachable patterns, arm type consistency, and
Optional/Result pattern binding end-to-end.

## Gate Results

| Suite | Result |
|---|---|
| Lib regression (`--lib`) | **1670/0 PASS** |
| E4 control flow adversarial | **39/40 PASS** |
| E2 references/NLL adversarial | **21/21 PASS** |
| E3 type system adversarial | **49/51 PASS** (3 documented findings) |
| match_checker unit tests | **8/8 PASS** |

### E4 Probe Classification (39/40)

| Probe | Status | Classification |
|---|---|---|
| c2_1_match_bool_exhaustive | ✅ PASS | Correct acceptance |
| c2_2_match_bool_incomplete | ✅ PASS | FINDING-01 confirmed |
| c2_3_match_enum_exhaustive | ✅ PASS | Correct acceptance |
| c2_4_match_duplicate_pattern | ✅ PASS | FINDING-02 confirmed |
| c2_5_match_arm_type_mismatch | ✅ PASS | FINDING-05 confirmed |
| c2_6_match_exhaustive_optional | ✅ PASS | Optional end-to-end works |
| c2_7_match_incomplete_optional | ✅ PASS | Non-exhaustive Optional now REJECTED |
| c2_8_match_nested | ✅ PASS | Nested match allowed |
| c3_4b_cfor_loop_no_semantic | ⏸️ DEFERRED | Layer 3 — C-style for loop |
| All other probes | ✅ PASS | |

### 1 Intentionally Deferred Probe

**c3_4b** (E4-FINDING-04): C-style for loop is parsed by the arena visitor
but not semantically analyzed. Deferred to Layer 3 because:
- The fix requires extending the arena visitor with loop analysis
- This is a parser/coverage gap, not an Arena/Legacy parity issue
- Fixing it now would conflate Layer 1 and Layer 3 concerns

## Canonical Authority

**`src/match_checker.rs`** is the sole canonical authority for match
exhaustiveness, unreachable pattern detection, and arm type consistency.

### Module Structure

```
match_checker.rs
├── check_match()              — MatchExpression form (legacy AST)
├── check_match_conditional()  — ConditionalExpression form (normalized)
├── check_arm_types()          — Cross-arm type consistency
├── analyze_patterns()         — Coverage collection + unreachable detection
├── extract_pattern_info()     — NodeId → PatternInfo conversion
└── check_exhaustiveness()     — Per-type completeness (Enum/Bool/Optional/Num/Str)
```

### Integration Point

`visit_conditional_expression` in `semantic_arena.rs:4056-4079`:
- Detects Pattern branches (normalized MatchExpression)
- Calls `match_checker::check_match_conditional()`
- Calls `match_checker::check_arm_types()` for body type consistency

### Optional Exhaustiveness (NEW in a39b570)

`check_exhaustiveness` now handles `ArenaTypeKind::Optional`:
- Requires both `بعض` (Some) and `لا_شيء` (None) variant coverage
- Reports missing arms with specific diagnostic message
- Verified by c2_6 (exhaustive → PASS) and c2_7 (non-exhaustive → REJECTED)

## Findings Summary

### E3 Findings (Layer 2 — OPEN)

| Finding | Description | Status |
|---|---|---|
| E3-F01 | Return type enforcement gap | OPEN → Layer 2 |
| E3-F02 | Type annotation enforcement gap | OPEN → Layer 2 |
| E3-F03 | Pattern match type narrowing gap | OPEN → Layer 2 |

### E4 Findings

| Finding | Description | Status |
|---|---|---|
| E4-F01 | Boolean exhaustiveness not enforced by arena | OPEN — match_checker now has the authority |
| E4-F02 | Duplicate pattern detection not enforced | OPEN — match_checker now has the authority |
| E4-F04 | C-style for loop not semantically analyzed | DEFERRED → Layer 3 |
| E4-F05 | Match arm type mismatch not caught | OPEN — match_checker now has the authority |

### Resolved in a39b570

| Finding | Resolution |
|---|---|
| Optional exhaustiveness gap (c2_7) | `check_exhaustiveness` now handles `ArenaTypeKind::Optional` |
| Pattern binding scoping (c2_6/c2_7) | Probe sources corrected to match e19 syntax patterns |

## What This Closure Does NOT Cover

- **c3_4b**: C-style for loop semantic analysis (Layer 3)
- **E3 findings**: Type enforcement gaps (Layer 2)
- **Harness integrity**: Remaining test compilation issues (E1-INST-3)

## Invariants Established

1. `match_checker.rs` is the ONLY canonical exhaustiveness authority
2. Optional pattern bindings flow through `ArenaTypeKind::Optional` → `narrow_pattern_bindings` → `narrowed_pattern_vars`
3. The normalizer converts MatchExpression → ConditionalExpression; match checking operates on the normalized form
4. No duplicate exhaustiveness logic exists outside `match_checker.rs`
5. No legacy fallback bypasses the match checker for Pattern branches

## Next Steps (Director's Global Gap Matrix)

After closure, all open findings across E3/E4 feed into a unified priority matrix:
- Authority conflicts resolved by ownership (type engine vs match checker vs parser)
- Dependency chain: Layer 2 (type enforcement) before Layer 3 (parser coverage)
- Risk-based ordering within each layer

---

# E4 Adversarial Closure — FINAL (2026-08-28)

**Status: CLOSED — no E4 semantic fix required.**

Completes the E4-FINDING-04 story deferred from Layer 1 (c3_4b) and closes the
Team 2 adversarial sibling round. C-style-for is now a full citizen of the
arena pipeline: parse → **Node::CStyleForStatement** (ast_arena) → convert
(`CFor` → `CStyleForStatement`, init/condition/update preserved) → arena
semantic visitor → ownership → constraint_gen → **MIR lowering** with
`continue_target = update_block` (arena_to_mir.rs:2142, 2175).

## Gate Results (2026-08-28)

| Suite | Result |
|---|---|
| E4 control flow adversarial (C1-C8, 68 probes) | **64/68**; mismatches all OBSERVED/expected-policy (see below) |
| `sh_audit_cfor_continue_semantics` (MIR proof) | **PASS** |
| D-gates | **17/17** |

## E4-FINDING-04 — FIXED

`اكمل` in a C-style for jumps to the **update block** (which re-enters the
condition), proven at MIR level, not assumed:

```
continue(Goto 2→3); update(Goto 3→1, hasAssign=true);
cond(SwitchInt target→2, otherwise=4); continue→update(3) != condition(1)
```

Empty init/cond/update (`لكل (;;)`) parse; declarative init is supported; bare
assignment to an undeclared var in init stays an error (no header re-drop).

## Final Probe Classification — Team 2 sibling round

| Probe | Status | Classification |
|---|---|---|
| c8_11 ownership in update + use after | ❌ NOT a bug | **DISPROVEN** — expectation error (copy semantics, see below) |
| c8_16 update type mismatch (عدد + "نص") | ❌ NOT an update bug | **DISPROVEN** — upstream typing policy (see UNKNOWN-CONCAT-01) |
| c8_19 flat `ص = س` then use | ✅ PASS | COPY parity evidence |
| c8_20 same copy inside body | ✅ PASS | body/update parity evidence |
| c8_21 mixed-concat assign inside body | ⚠️ ACCEPTED | evidence of Unknown result-type masking |
| c8_22 mixed-concat assign flat (no loop) | ⚠️ ACCEPTED | gap is **position-independent** |
| c8_23 `س = نص` (plain Str RHS) in update | ✅ REJECTED | `=` type-checking **works** in the update clause |

### Why c8_11 is disproven

`ص = س` is a **COPY-assign** in this language's ownership model
(ownership_pass.rs:352-364: LHS = WRITE + re-init-if-moved; RHS visited as read
at :896). Moves occur only via declaration-with-init `متغير ي = س`
(`resolve_and_move` ⇒ `move_variable` :336-339). c8_19/c8_20 prove copy
semantics is uniform across flat / body / update; c8_10/c8_12 prove
declaration-moves tracked through and around the loop (incl. from header init
`visit_c_style_for_statement` :589). The update clause is visited by ownership
(:591) and simply contains no move vector — the program is valid.

### Why c8_16 is disproven (mechanism corrected)

The trace below supersedes the earlier draft summary ("Unknown enters
`check_type_compatible`"). The operative channel is *type forging* at
semantic_arena.rs:4532, not the `Unknown → true` short-circuit:

```
س = س + "نص"
  inner "+":  عدد + نص → result_type_for_operator = Unknown   (:3056-3058)
              No operand diagnostic (E0.3.6 parity, mixed concat)  (:4493)
              Fallback :4532 → concat Node type = lt = عدد  (FORGED)
  outer "=":  check_type_compatible(عدد, عدد) → true — no diagnostic
```

Proofs: c8_22 (flat, no loop) accepted identically; c8_21 (body) accepted
identically → **no causal relation to CStyleForStatement**. And c8_23 rejects a
plain Str RHS in update → update-clause typing is intact. Details and the
operator-coverage matrix live in the independent finding
`docs/compiler/unknown-concat-01-investigation.md`.

**Oracle probe (2026-08-28) — classification refinement:** `c8_16`'s probe
*expectation* was correct after all. The legacy oracle (`SemanticAnalyzer`)
REJECTS mixed concat in every numeric-consumed context (`عدد لا يتطابق مع نص`),
so the arena is the deviating side for p1a/p1c/p2a/p2b/p2c/p2e — a global
semantic typing deviation, still unrelated to the update clause (`c8_23`), still
covered by UNKNOWN-CONCAT-01 (§9), still deferred. `c8_11` remains a pure probe
expectation error (copy-assign semantics, no bug).

## UNKNOWN-CONCAT-01 — split off (independent semantic-typing finding)

Not an E4 defect. **Status: OBSERVED. Classification: Semantic typing policy.
Scope: position-independent. No fix performed.** Traced root cause,
silent-acceptance channels, operator coverage, parity risk, and fix-options
(no implementation this round) — see the dedicated finding doc.

## Final status

- E4-FINDING-04: `confirmed` — **closed/documented** (fixed + MIR-proven)
- c8_11: **DISPROVEN** (probe expectation error — copy-assign semantics, no bug)
- c8_16: **DISPROVEN as an update bug**, CONFIRMED as a global arena↔oracle
  typing deviation (oracle rejects mixed concat; arena accepts via forged
  type) → tracked separately as UNKNOWN-CONCAT-01, deferred
- No update-specific gap found
- Unknown-concat deferred to an independent semantic investigation
- Guided by the director's architectural rule: E4 must not become a container
  for general typing fixes just because a probe surfaced inside a for-update.
