# E3 TYPE-ENFORCEMENT CLOSURE — CONSOLIDATED INVESTIGATION ROUND (2026-08-28)

Investigation-only round. Entry criteria: FAIL → REPRODUCE → ROOT CAUSE → ORACLE → MINIMAL FIX → ADVERSARIAL → REGRESSION. **NO fixes applied; classification required from director before any implementation.** Three independent strands: F01 (return-type enforcement), F02 (type-annotation enforcement), F03 (pattern-match narrowing).

Evidence artifacts:
- `tests/zz_e3f01.rs`, `tests/zz_c5_vs_optional.rs`, `tests/zz_f01_return_gaps.rs`, `tests/zz_f01_return_oracle.rs` (coordinator probes)
- `tests/sh_audit_e3_f01_team1.rs`, `tests/sh_audit_e3_enforcement_team2.rs` (F01 adversarial)
- `tests/sh_audit_e3_f02_team1.rs` (F02 audit)
- `tests/sh_audit_e3_f03_team2.rs` (+ `docs/compiler/e3-f03-team2-narrowing-investigation.md`)
- `docs/compiler/e3-f01-investigation.md` (full F01 adjudication)

---

## 1. F01 — Return-type enforcement (coordinator + both teams)

**Gate `e3_c15_result_eq_same_type_ok` failure mechanism (decided):** `نجاح(x)` is an unresolvable arena identifier (semantic_arena.rs:3876-area error `متغير غير معرّف: نجاح`); the `==` node is never reached. Root = arena does not model `نتيجه<T,E>` (type → Unknown) nor constructors نجاح/فشل. Legacy models both (semantic/mod.rs:6570-6574) and accepts `ر==ر` (unify→Boolean, :5133-5136). Classification **(a) arena implementation gap**; the gate is genuinely valid. Fix (both parts, never alone): model Result generic with E1-INST-3 canonical identity + resolve نجاح/فشل like بعض/لا_شيء. Full detail and adversarial matrix in `e3-f01-investigation.md`.

**Return-enforcement authority oracle matrix (coordinator, `zz_f01_return_oracle.rs`):** all parity with legacy EXCEPT one deliberate strictness:

| case | legacy | arena | disposition |
|---|---|---|---|
| void fn `ارجع 42` / `ارجع g()` | ACCEPT | ACCEPT | legacy-parity, no fix (policy note) |
| non-void, returns only inside اذا/bينما, no final return | ACCEPT | ACCEPT | legacy-path-insensitive parity, no fix (documented limitation) |
| non-void fn with NO return at all | ACCEPT | **REJECT** | intentional P0-A hardening (`الدالة 'foo' تعلن نوع الإرجاع Number لكن جسمها لا يرجّع...`); regression-watch only |

No new F01 fix candidates beyond the Result gate.

## 2. F02 — Type-annotation enforcement (Team 1, `sh_audit_e3_f02_team1.rs`: 28/37, 7 ACCEPT_INVALID, 2 REJECT_VALID)

Severity-ordered findings, all classification **(a) arena/parser implementation gap** unless noted:

- **F02-1 CRITICAL — silent code loss via `>>` (C10).** `متغير أ: خيار<خيار<عدد>> = بعض(بعض(1)); متغير ص: عدد = 99;` → lexer merges `>>`→`Token::Shr` (lexer.rs:895-904); `parse_type_name` (parser.rs:2143-2192) cannot terminate on Shr, eats to EOF, returns bare `خيار` (parser.rs:2173), **initializer AND following statements silently swallowed** (stmt_count=1, zero diagnostics). Any `مصفوفة<مصفوفة<T>>` / double-nested generic is affected. Minimal fix: handle Shr/Shl in type context AND error on EOF instead of silently returning base. **Highest severity in the round** (~code-destruction bug, not merely a type gap).
- **F02-2 — legacy type-alias table missing in arena (A2/A4/A5).** `عشري`→Unknown (type_name_to_kind semantic_arena.rs:2886 vs legacy string_to_type semantic/mod.rs:1749; also منطقي/رقم/بوليان/عائم/عدد32/عدد64). Consequence: `متغير س: عشري = "مرحبا"` ACCEPTED wrong; existing green `p0b_num_coercion_int_float_ok` (`عشري = 42`) passes via **Unknown fallback — a false-green**, not coercion. Fixed by merging legacy alias set.
- **F02-3 — Unknown-annotation wildcard silently disarms everything (A1/D4).** Typos (`ورقة`) and unknown fn-return annotations (`-> ورقة`) resolve Unknown → any initializer/assignment accepted; **no unknown-annotation diagnostic exists anywhere**. Minimal fix: diagnose unknown annotation names.
- **F02-4 — const annotation dropped (I1).** `ثابت س: عدد = "نص"` — convert.rs:79-83 loses the annotation on ConstStatement; uncheckable. (a)+(c: legacy also accepts) → policy+gap.
- **F02-5 REJECT_VALID — missing numeric-family pairs (B1/B2).** `بايت = 42`, `حرف = 42` wrongly REJECTED vs legacy: types_compatible (semantic_arena.rs:2204-2219) lacks Byte↔Number / Char↔Number. (a)/(c).
- **F02-6 — red-claw optional structural arm absent.** Optional(a)↔Optional(b) and `لا_شيء()` as Optional(Unknown) not modeled → valid `خيار<عدد> = لا_شيء()` at risk of REJECT_VALID and bare `عدد = لا_شيء()` at risk of accept. Add structural Optional arm + type لا_شيء() = Optional(Unknown).
- **F02-7 — same-scope redeclare not checked (G1)**; legacy rejects.

## 3. F03 — Pattern-match narrowing (Team 2, `sh_audit_e3_f03_team2.rs`: 32 probes, 21 matched, 0 REJECT_VALID, 10 ACCEPT_INVALID)

- **F03-1 HIGH — narrowed-var scope leak (a1-a4, x1-x2).** semantic_arena.rs:4124-4128 visits the arm PATTERN before `push_scope()` (4158) → pattern bindings are declared in the ENCLOSING scope and survive the match as bare TypeVar (visit_pattern_identifier:5063). Escaped bindings are then **type-polymorphic** (usable as نص, in `*`), silently skippable in infix/annotation/return checks. Classification (a); minimal fix = bind patterns inside the arm scope (order swap) so post-match references are out-of-scope errors.
- **F03-2 — unannotated arm-consistency gap (e1).** match_checker.rs:261-267 early-returns when the first arm body is Unknown; `ارجع`-ending blocks never get a node type → unannotated functions skip arm-consistency entirely (annotated path e2 does reject). (a).
- **F03-3 — invalid variants/payload arity silently accepted (m1, m2, n1).** Non-existent variants and extra payload bindings fall back to TypeVar when a `_` arm suppresses exhaustiveness — no invalid-pattern diagnostic. (a).
- **Legacy-oracle note:** legacy does NOT bind payloads at all (normalizer rewrites طابق→ConditionalExpression, bypassing legacy analyze_match_expression :6214); arena is genuinely stricter in d2/d5/bl1 — those stricter points are fine (intended).

## 4. Cross-cutting synthesis (coordinator)

Shared root behind F01(Result), F02-2/3/4, and much of the Unknown-masking: **the "Unknown" escape hatch eats any unmodeled type or unknown annotation name, and nothing ever reports it.** Fixing F02-3 (diagnose unknown annotations) plus the Result modeling (F01) would close the largest acceptance surface. The `>>` lexer/parser bug (F02-1) is independent and highest severity — recommend its own gate.

Regression-watch set (must stay green): test e3_type_safety_closure 37/37; e3_type_system_hardening 114 (e3_c15 excluded — expect it turns green after F01 fix); e032_differential_parity 9/9; a6_array identity; Optional structural probes (a1_optional_cross_*).

Deferred to director (policy, no code): void-fn-value-return legality (R1), path-insensitive conditional-return coverage (R2), enum cross-variant == (S3), Optional(Unknown)== masking latent (S4), fn-return generic-annotation parser asymmetry (نتيجه parses, خيار does not, S2).

## 5. Recommended implementation order (awaiting classification)
1. F02-1 `>>`/EOF parser bug (independent, code-destruction class)
2. F01 Result modeling (نجاح/فشل + نتيجه<T,E> canonical)
3. F02-2/3/6/4 alias+Unknown-diagnostic+Optional structure+const-annotation bundle
4. F03-1 scope-order fix, then F03-2/F03-3
5. F02-5 numeric-family pairs; F02-7 redeclare
Each gets its own adversarial + regression gate per entry criteria; no commits yet.

## 6. IMPLEMENTATION STATUS (2026-08-30)

### G1 — F02-1 parser fix: CLOSED ✅
- **Root cause (confirmed at HEAD):** `parse_type_name` handled ONLY the bracket form
  `مصفوفة[...]` — angle-bracket generics (`خيار<عدد>`, `نتيجه<عدد، نص>`) never parsed at
  all: annotations truncated to the bare base identifier, initializers dropped, and
  `>>` (lexer-merged Shr) let the loop run to EOF, silently swallowing every following
  statement. Fixed in `src/parser.rs` (parse_type_name): full angle/`>>` handling with
  `bracket_nesting` guard (shift ops inside `[...]` const-exprs stay TEXT), `>>` as two
  folded closers, EOF now raises `خطأ: نوع غير مكتمل...` instead of truncating, and cur
  is left ON the last token of the type (parser contract).
- **Regression suite:** `tests/e3_g1_parser_shr.rs` 8/8 (nested optional/array/depth3-4,
  spaced `> >`, shift expressions `1 << 2`/`8 >> 2`, bracket `1 >> 2` text preservation,
  EOF diagnostics). `zz_g1_repro` now shows `stmts=2 var_types=["خيار<خيار<عدد>>","عدد"]`
  (full annotation, no code loss).
- **Baseline parity check:** full `e3_type_system_hardening` = 114 pass / 1 fail BOTH on
  HEAD and post-fix (identical) — zero regression. `e3_type_safety_closure` 37/37,
  `e032_differential_parity` 9/9, `e1_inst_and_unicode` 17/17, `audit_independent`
  (lexer LEX-045 `<< >>` + bitwise FEAT-009) pass. `sh_audit_e3_f02_team1`,
  `sh_audit_e3_f03_team2`, `sh_audit_e3_enforcement_team2` all pass; C10 rewrite +
  note updated to the fixed contract.
- **e3_c15 note:** pre-existing red on HEAD (fn-return `-> نتيجه<عدد، نص>` could not
  parse → LBrace/Lt error). Post-fix it parses fully and now fails for the TRUE reason
  (`متغير غير معرّف: نجاح` = unmodeled نتيجه/نجاح) — the exact G2 gate target. Not a
  regression; verified identical failure count before/after (114/1).
- **Enabled surface:** generic annotations now parse in var, fn-return, struct-field, and
  param positions (angle support was absent everywhere on HEAD).
- **Next gate:** G2 (F01): model Result as first-class generic (E1-INST-3) + نجاح/فشل
  constructors together.

### G2 — F01 Result modeling: CLOSED ✅ (2026-08-30)

**Director rulings that shaped implementation:**
- **D3 (legacy differential parity):** legacy has NO Result model (no channel
  `semantic/mod.rs` Result path; no Result sources in e032); differential parity for G2
  is **N/A — Arena-authoritative**. Legacy `semantic/mod.rs` untouched.
- **D2 (stdlib collision):** stdlib `نتائج.sha` (`نجح`/`فشل`) is NOT loaded by
  `shahin::check` → the `نجاح`/`فشل` constructor names win unconditionally. Proceed.
- **Patterns (`نجاح(خ)` / `فشل(رسالة)`) deferred to F03** — not a G2 acceptance criterion.

**Model (mirrors `خيار<T>`/`بعض` architecturally):**
- `ArenaTypeKind::Result(TypeId, TypeId)` in `src/semantic_arena.rs`; base names
  `نتيجه|نتيجة|result|Result`; T/E split via `split_generic_annotation` (Arabic comma
  `،` captured as ASCII `,`).
- **P2 constructor typing:** `نجاح(x)` → `Result(type_of_x, Unknown)`; `فشل(e)` →
  `Result(Unknown, type_of_e)`. Slots close against annotations/assignments/returns/params
  via recursion in `types_compatible` (Result AND Optional arms added). Typed numeric
  family stays interchangeable (`نتيجه<عدد>` accepts `نجاح(1.5)` — same policy as plain
  numbers/`بعض(1.5)`).
- **No `==` operator-logic edits (condition 1).** Equality is strict structure:
  `نجاح(1)==نجاح(1)`/`فشل(1)==فشل(1)` pass by identically-interned unclosed literals;
  same binding `ر == ر` passes; cross-constructor (نجاح vs فشل, نجاح vs بعض، vs لا_شئ)
  rejected via concrete identity. **By design:** a closed variable `أ: نتيجه<عدد،نص>`
  compared to an unclosed literal `نجاح(1)` (`Result(Num,Str)` vs `Result(Num,Unk)`) is
  REJECTED — smoke tests assert `أ == أ`/`ر == ر`, never closed-vs-unclosed.
- **MIR (`src/arena_to_mir.rs`):** `map_semantic_type` Result→
  `ShahinType::Generic("نتيجه",[ok,err])` (no new ShahinType variant); constructor
  lowering = `StructConstruct{struct_type:"enum_نتيجه", fields:[tag,data]}` mirroring
  `enum_خيار`; `فشل`→tag 1; discriminant fallback نتيجه: نجاح=0, فشل=1 (خيار path
  untouched).
- **p9b parser fix (included, `src/parser.rs` `parse_some_expression`):** the
  some-expression NEVER consumes its own `)`, and ALWAYS lands cur ON it via one
  `expect_peek(RParen)` — works for `نجاح(بعض(1))` (call-arg), `بعض(نجاح(1))`
  (call payload), `بعض(بعض(3))` (nested), and bare `بعض(1)`.

**Implementation artifacts:** `semantic_arena.rs` (Result variant,
`is_result_base`/`resolve_result_annotation`/`resolve_annotation_kind`/`resolve_element_kind`
recursion, `types_compatible`/`check_type_compatible` arms, `visit_call_expression` نجاح/فشل
short-circuit, `type_id_to_shahin_type`/`arena_kind_to_shahin` arms; `==` guard untouched);
`arena_to_mir.rs` (3 sites above); `parser.rs` (some-expression cursor fix);
`tests/e3_g2_result_smoke.rs` (new 12-test assertion suite).

**Regression results (all green):** `e3_g2_result_smoke` **12/12**; `e3_type_system_hardening`
**115/0** (e3_c15 gate ✅ — the exact trigger now passes); `e3_type_safety_closure` 37/37;
`e3_g1_parser_shr` 8/8; `e032_differential_parity` 9/9; `e1_inst_and_unicode` 17/17;
`sh_audit_e3_f02_team1` / `sh_audit_e3_f03_team2` / `sh_audit_e3_enforcement_team2` /
`sh_audit_e4_control_flow` / `sh_audit_e3_g2_team2_result` / `audit_independent` all pass.

**G2 gate record:** full matrix rows live in `tests/e3_g2_result_smoke.rs` (constructors,
arity, inference with open-slot close, return propagation, nesting incl.
`خيار<نتيجه<..>>`/`نتيجه<نتيجه<..>>`, Result≠Option identity, equality same/cross-type,
wrong-payload diagnostic is semantic not parser). Gate closed; implementation + regression
evidence delivered.
### G3 — F03-1 pattern-binding scope lifecycle: CLOSED ✅ (2026-08-30)

**Root cause (classification (a) — arena implementation gap):** isit_conditional_expression
in src/semantic_arena.rs handles the normalized match arm (ConditionalBranchKind::Pattern)
by visiting the pattern (→ isit_pattern_identifier → egister_declaration) and calling

arrow_pattern_bindings while current_scope was still the ENCLOSING scope; push_scope()
came AFTER, around the body only. Pattern bindings were thus declared in the function scope and
survived the match as a visible bare TypeVar — usable after the match, usable in OTHER arms,
and type-polymorphic (س * 2 on a string payload ACCEPTED).

**Reproduced at HEAD (c6d61eb)** with a print-only probe (scratch, deleted before commit):
single use-after-match, rm-to-arm use, and polymorphic escape all VERDICT=OK (leak);
narrowing itself was verified correct WITHIN arms.

**Minimal fix (src/semantic_arena.rs, ~15 lines):** one arm scope now wraps
pattern declare → narrow_pattern_bindings → body; pop_scope() discards the bindings at arm
exit. Non-pattern branches (Condition/IfLet/SwitchValue/Default) keep byte-identical scope
behavior; E4 exhaustiveness/arm-consistency block (reads stored node types after the loop)
untouched; isit_match_arm already had the correct order.

**Adversarial suite 	ests/e3_g3_f03_scope_lifecycle.rs (9/9):** single binding (in-arm OK /
after-match REJECT متغير غير معرّف), multiple bindings (enum tuple مزدوج::زوج(س، ص) in-arm
OK / both REJECT after), arm-to-arm isolation both directions, nested match inner-scope
isolation, loop-in-arm / match-in-loop, narrowing preserved in-arm (نص annot on numeric payload
REJECT, عدد/عائم lenient per G2 numeric policy), no TypeVar escape (polymorphic use REJECT),
shadow-after-match clean redeclare, non-pattern arms/exhaustiveness untouched.

**Legacy/oracle comparison:** legacy is NON-oracle for F03-1 — the legacy normalizer rewrites
طابق to ConditionalExpression and legacy never binds payloads (nalyze_conditional_expression
area), so there is no legacy notion of pattern-binding scope to diff against. Oracle basis =
director contract + E1-INST-3 canonical lexical scope semantics; arena-authoritative.

**Regression from HEAD c6d61eb (all green, no suite flipped):** e3_g3_f03_scope_lifecycle 9/9;
e3_g1_parser_shr 8/8 (G1); e3_g2_result_smoke 12/12 + e3_type_system_hardening 115/0 (G2);
lang_validation 3/3 + sh_audit_e4_control_flow 2/2 (E4); e1_inst_and_unicode 17/17 (E1-INST-3);
e3_type_safety_closure 37/37; e032_differential_parity 9/9; sh_audit_e3_f02_team1 /
sh_audit_e3_f03_team2 / sh_audit_e3_enforcement_team2 / audit_independent all pass.

**Observations for future gates (NOT implemented, per director rule):** اذا_دع (IfLet)
bindings are never declared by the arena walker at all (only the init is visited) — a candidate
separate finding (likely REJECT_VALID inside if-let bodies), independent of F03-1. F03-2 and
F03-3 remain untouched.
