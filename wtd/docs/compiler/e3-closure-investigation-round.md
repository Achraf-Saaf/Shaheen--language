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

### G4 — F02-2/3 aliases + Unknown masking: INVESTIGATION (2026-08-30) — no fix applied

**Scope:** decide (via evidence, no auto-fix) whether عشري = 42 and friends are green due
to Unknown fallback (semantic_arena.rs type_name_to_kind _ => Unknown, :2972) and whether
unknown annotations diagnose anything. Differential matrix probed per
alias × payload {42, 1.5, "abc", صحيح}: shahin::check verdict + arena analyzer errors +
legacy analyzer errors (scratch probe, deleted).

**Alias inventory — legacy string_to_type (semantic/mod.rs:1967-1978, µة-folded) vs arena
	ype_name_to_kind (:2961).**
| canonical kind | legacy names | arena names (present/missing) |
|---|---|---|
| Number | عدد رقم int | عدد Number Int64 i64 (missing رقما) |
| Int32 | عدد32 int32 i32 | Int32 i32 (missing عدد32) |
| Int64 | عدد64 int64 i64 | (none — Int64 flattened to Number) |
| Float | عشري عائم float | عدد_عشري Float Float64 f64 (missing عشري عائم) |
| Float32 | عشري32 float32 f32 | Float32 f32 (missing عشري32) |
| Float64 | عشري64 float64 f64 | (missing عشري64) |
| Boolean | منطقي بوليان bool | منطق Bool Boolean (missing منطقي بوليان) |
| Char / Byte / Str / Void | حرف / بايت / نص / فارغ | present (حرف بايت نص فارغ) |

**Evidence (var annotations, متغير س: A = P):**
- REAL (correctly typed, non-Unknown): عدد="abc" REJECT; عدد=42/=1.5 ACCEPT (numeric
  family, real); منطق="abc" REJECT (arena strict — legacy does NOT know منطق, accepts).
- FALSE-GREENS (arena ACCEPTS via Unknown, legacy REJECTS): رقم="abc", عشري="abc",
  عائم="abc", عدد32="abc", عدد64="abc", عشري32="abc", عشري64="abc",
  منطقي={42,1.5,"abc"}, بوليان="abc" — arena_errs=0 each (zero diagnostics).
- MASKED-BY-NUMERIC payloads (director's hypothesis CONFIRMED): عشري=42 green with
  arena_errs=0 — passes via UNKNOWN, not coercion; legacy also green but via Float~Number.
- Both-engines-silent (typos): عشرة and ورقة ACCEPT any payload in BOTH (legacy also
  Unknown) — parity, but silent (F02-3 fix is STRICTER than legacy → policy).
- fn-return annotations replicate the same masking: -> عشري {رجع "abc"}, -> منطقي {رجع 42},
  -> منطقي {رجع "abc"}, -> عائم {رجع "abc"}, -> عشري {رجع 42} ALL check=true.
  -> عدد {رجع "abc"} check=false (real). Param annotations(س: عشري) likewise silent.
- F02-5 re-check at HEAD (CORRECTED 2026-08-30 after concrete probe):
  بايت/حرف are REAL arena kinds and Char/Byte are IN is_numeric (:3131), yet the
  var-assignment path still REJECTS بايت=42 / حرف=42 (legacy ACCEPTS) — the Byte↔Number /
  Char↔Number int-COERCION parity gap is OPEN at HEAD. NOT part of G4-A (aliases only).

**Root-cause mechanism (single):**
1. Arena annotation resolution does raw match on the annotation text with NO Arabic
   normalization (legacy folds ة→ه and carries the full alias set); missing aliases fall to
   _ => Unknown.
2. check_type_compatible (:3023-3025) returns TRUE unconditionally when either side is
   Unknown, and NO unknown-annotation diagnostic is emitted anywhere (var/param/return).

**Classification:** F02-2 = **(a) arena implementation gap** (alias table parity). F02-3 =
**(a) gap + policy**: unknown-annotation diagnostic is a deliberate STRICTNESS beyond legacy
(legacy is equally silent on typos) — fix requires director policy call. IFLET-01 (separate,
from G3) remains OBSERVED/unfixed.

**Fix-decision candidates (NOT implemented):**
- **A (parity, low-risk):** merge legacy alias set into 	ype_name_to_kind mapping to the
  closest existing arena kind (رقم→Number, عشري/عائم→Float, عدد32→Int32, عشري32→Float32,
  عشري64→Float64, منطقي/بوليان→Boolean; note عدد64 has no arena Int64 — arena already
  flattens "Int64"/"i64" into Number, so عدد64→Number is the minimal-consistent choice).
  Consequence: عشري="abc", منطقي=42, etc. flip to REJECT (legacy parity); عشري=42
  stays ACCEPT but now via numeric coercion (kills the false-green); p0b_num_coercion_int_float_ok
  stays green (mechanism becomes real). No existing green test asserts the false-greens
  (متغير س: عشري = "مرحبا" etc. are REJECT-expected probes only).
- **B (policy):** after A, add unknown-annotation diagnostic so true typos (عشرة, ورقة,
  منطق? no — منطق is arena-strict and should stay) REJECT with a coded message. STRICTER
  than legacy (which is silent) ⇒ director approval required. Keeps arena's existing extra
  strictness منطق→Boolean.
- **C (fidelity note, separate finding):** arena flattens "Int64"/"i64"→Number and lacks a
  true Int64; عدد64 fidelity is a distinct follow-up if numeric widths matter.

### G4-A — F02-2 alias parity merge: IMPLEMENTED (2026-08-30) — awaiting closure ruling

**Director decision (accepted):** G4-F02-2 GO (A only). G4-F02-3 (unknown-annotation
diagnostic) DEFERRED (policy). F02-4/INT-WIDTH-FIDELITY DEFERRED (do not change the
Int64→Number flattening). Do NOT touch Unknown compatibility in this commit.

**Implementation (type_name_to_kind only, semantic_arena.rs:2961-2974):**
رقم→Number, عشري→Float, عائم→Float, عدد32→Int32, عشري32→Float32, عشري64→Float64,
منطقي→Boolean, بوليان→Boolean, عدد64→Number. Existing mappings untouched (منطق remains
Boolean, Int64/i64 still flatten to Number, no unknown-annotation diagnostic added).

**Evidence:**
- Global overview after A: legacy-alias annotations now resolve to canonical kinds; the
  false-green mechanism (missing alias → Unknown → unconditional ACCEPT) is gone for the
  merged set. رقم/عشري/عائم/عدد32/عدد64/عشري32/عشري64/منطقي/بوليان all REJECT wrong
  payloads with real diagnostics and ACCEPT correct payloads.
- عشري=42 ACCEPTS via REAL numeric-family coercion (Number↔Float in check_type_compatible
  :3032), not Unknown — false-green→real-coercion inversion proven; existing
  p0b_num_coercion_int_float_ok stays green.
- All annotation surfaces route through type_name_to_kind: variable (LetStatement),
  parameter (ParamDeclaration), return (fn signature), and generic inner
  (خيار<عشري>, نتيجه<عشري، نص>) — covered by tests.
- F02-type audit (sh_audit_e3_f02_team1, report-only): 32/37 matched (was 29/37) — A2, A4,
  A5 flipped ACCEPT_INVALID → MATCH. Remaining mismatches are exactly the deferred scope:
  A1 (ورقة typo), D4 (fn Unknown return), I1 (const annotation dropped in convert) = B-policy
  deferred; B1/B2 (بايت=42 / حرف=42 int-coercion parity, open, NOT aliases).

**Open / out of scope (recorded, not fixed here):**
- F02-5 remainder: Byte↔Number / Char↔Number int-coercion (بايت=42, حرف=42): legacy ACCEPT,
  arena REJECT — parity gap at HEAD, independent of aliases (see §9 correction).
- Array literal binding to مصفوفة<..> annotations (legacy ACCEPT, arena REJECT even with
  non-alias element names) — pre-existing arena gap, unrelated to aliases (generic-context
  closure criterion applied only to supported خيار/نتيجه paths).
- F02-3 (B): unknown-annotation diagnostic DEFERRED (policy). Int64 width DEFERRED.

**Regression (15 binaries, all green):** audit_independent 1/1; e032 9/9; e1_inst 17/17;
e3_g1 8/8; e3_g2 12/12; e3_g3 9/9; e3_g4 (NEW, tests/e3_g4_f02_alias_parity.rs) 9/9;
e3_type_safety_closure 37/37 (incl p0b_num_coercion_int_float_ok); e3_type_system_hardening
115/115 (incl e3_c15); lang_validation 3/3 (E4); sh e2_g2_team2/g3_team2/g2_team2_result/
enforcement_team2/f02_team1/e4_control_flow all pass. cargo check --lib clean (95 pre-existing
warnings). Legacy/oracle for F02-2 = legacy string_to_type alias set (differential, matches).

### G5 — F03-2 + F03-3: INVESTIGATION (2026-08-30) — no fix applied

**Director pre-decision:** investigate both, decide whether they share one root; if two
different causes → split gates. Baseline HEAD = 7ab597d. Probe evidence: scratch probe
(print-only, deleted) at HEAD plus code tracing. ASCII of Arabic diag messages masked; rows
below show verdict + diag_count only.

**F03-2 — unannotated arm-consistency silently skipped (probe e1).**
Source: unannotated fn, طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع \"نص\" } }.
HEAD verdict: **ACCEPT, diag_count=0** (should REJECT per E4-F05). Annotated twin (e2,
-> عدد) REJECTs with 1 diag — via the ارجع-vs-declared-return check (visit_return_statement
:4036-4039), NOT via arm consistency.
Mechanism (verified empirically): the normalized arm consequence is a Block; 
visit_block_statement (:4007) never calls set_node_type → node_types.get(block)=None ⇒
body_types = [Unknown,…] (:4306-4309); check_arm_types (:261-268) early-returns when
body_types[0] is skippable (Unknown/TypeVar) ⇒ **consistency check NEVER fires (0 diags)**.
Also nested gate: the caller only runs the block when the scrutinee itself is not
Unknown/TypeVar (:4283-4286); for e1 scrutinee Optional(Number) passes that gate, so the
sole blocker is the untyped-block/Unknown-first sink.
Control kept green: { اطبع(س) } vs { اطبع(\"x\") } arms (no returns, side-effect match):
ACCEPT (must stay ACCEPT — a no-result match is not a type error).

**F03-3 — invalid patterns silently accepted (probes m1/m2/n1).**
- m1 بعض(س) arm on user enum لون{أحمر،أخضر} + _ default: **ACCEPT, diag_count=0**.
- m2 لون::أخضر_داكن(س) (nonexistent variant) + _: **ACCEPT, diag_count=0**.
- n1 نتيجة::نجاح(ق، ص) (2 bindings vs 1 field) + _: **ACCEPT, diag_count=0**
  (ارجع ص passes even in -> عدد fn — ص is the UN-NARROWED extra binding → fresh TypeVar).
- m3 twin فشل(ق، ص) REJECTs with 1 diag — only because the FIRST binding نarrows ق→Str and
  ارجع ق collides with the declared return; the arity error itself is still not emitted.
Mechanism:
1. check_match_conditional counts covered variants but NEVER validates that a pattern's
   variant exists in the scrutinee enum (:77-108).
2. _/wildcard/default sets has_catch_all → check_exhaustiveness is SKIPPED entirely
   (:99-105), so even coverage cannot incidentally surface the bogus variant.
3. narrow_pattern_bindings zip-truncates pattern args vs variant fields — extra bindings
   silently dropped with no arity diagnostic (:3091, :3103).
4. visit_pattern_identifier (:5204-5212) registers every binding as a FRESH TypeVar BEFORE
   narrowing; un-narrowed bindings stay TypeVar → skippable in every check (check_arm_types,
   check_type_compatible, return checks) → fully polymorphic silent escape.
Oracle note: legacy binds nothing (normalizer rewrites طابق → ConditionalExpression,
bypassing analyze_match_expression) so legacy ACCEPTs m1/m2/n1 too — legacy is NOT the oracle;
the contract is that nonexistent variants / wrong arity on a REAL enum must be diagnosed by
the engine that DOES model narrowing (arena). Classification (a) arena implementation gap.

**Classification — DIFFERENT ROOTS (two gates):**
- F03-2 root: arm-result types are never computed (blocks untyped) and check_arm_types is fed
  block-node types + Unknown-first sink → consistency is dead code for statement matches.
  Fix scope = unannotated fns only (annotated already rejects via ارجع-check).
- F03-3 root: no variant-existence/arity validation in pattern handling + TypeVar fallback
  for un-narrowed bindings masks it. Fix scope = validate pattern against scrutinee enum + arity
  + do not leave extra/un-narrowed bindings as live TypeVars.
Monolithic fix would blend: check_arm_types rework (result-type extraction, block typing or
arm-scoped result scan) with pattern-validation (match_checker + narrow + binding fallback).
Recommend splitting: G5 = F03-2 (arm consistency), G6 = F03-3 (pattern validity).

**Fix candidates (NOT implemented; awaiting director):**
- F03-2: (A1) type Block via last-statement (global behavior change, widest blast radius —
  asserts block types might flip other checks); (A2) arm-scoped result-type extraction in
  visit_conditional_expression (scan each arm for its terminating ارجع value type; skip arms
  with no return; consistency only among returning arms) + relax the Unknown-first sink to
  only skip genuinely result-less matches. A2 is narrower; needs the mixed-arm policy rule.
- F03-3: (B1) in check_match_conditional / narrow: when scrutinee is a concrete Enum, validate
  each EnumVariant pattern (name exists, arg count == field count) with coded diagnostics;
  (B2) visit_pattern_identifier binds a fresh TypeVar for pattern identifiers that are NOT
  narrowed and not handled by a known variant — emit "binding لا ينتمي لأي متغير في النوع" or
  leave-unresolved so uses error; (B3) guard that extra pattern args beyond the variant field
  count produce a diagnostic rather than silent zip truncation.

### G5 (F03-2) — EXECUTED / CLOSED (2026-08-30)

**Ruling accepted:** F03-2 arm result-type consistency implemented; F03-3 (G6) stays separate.
Policy ratified: an arm without a value-return does NOT participate in consistency; with <2
returning arms the check is skipped; annotated-fn ارجع-vs-declared-return behavior untouched.
No void/control-flow semantics redefinition.

**Implementation (src/semantic_arena.rs):**
- helper arm_result_type (:3115): returns the ارجع VALUE type of an arm whose body block
  terminates in ارجع value (inspecting the ReturnStatement node_type directly; None when
  the arm has no terminal value-return).
- visit_conditional_expression (:4326): pattern-arm consistency now feeds check_arm_types
  ONLY the participating (returning) result types + their nodes; Unknown/TypeVar results are
  still excluded (leniency preserved), and the old Unknown-first sink is unreachable for
  participating arms since they carry real value types.

**Adversarial suite tests/e3_g5_f03_arm_consistency.rs — 8/8 green:**
عدد+عدد ACCEPT، نص+نص ACCEPT، عدد+نص REJECT (x3: option, option-str, bool)؛ result from
نarrowed payload (بعض(س)->ارجع س vs نص REJECT؛ vs 0 ACCEPT)؛ mixed ارجع+no-return ACCEPT
(incl. director 3-arm A-ارجع1/B-اطبع/C-ارجع2)؛ no-return-only ACCEPT؛ non-terminal return
not counted (rule locked)؛ annotated preserved (->عدد mismatch REJECT via ارجع-check؛ same-
type ACCEPT؛ mixed ACCEPT؛ trailing ارجع 0 ACCEPT)؛ user-enum 3-variant all-عدد ACCEPT /
ز-نص REJECT. (Note: و/م are operator keywords → cannot be enum variant names.)

**Regression — 15/15 targets green:** audit_independent 1/1؛ e032 9/9؛ e1_inst 17/17؛ e3_g1 8/8؛
e3_g2 12/12؛ e3_g3 9/9؛ e3_g4 9/9؛ e3_g5 8/8 (new)؛ e3_type_safety_closure 37/37؛
e3_type_system_hardening 115/115؛ sh audits (f02_team1, f03_team2, g2_team2, enforcement_team2,
e4_control_flow) all pass. No new lib warnings.

**Explicitly NOT touched (findings remain independent):** G4-B unknown policy، F02-5 byte/char
coercion، اذا_دع، array literal binding، Int64 fidelity، UNKNOWN-CONCAT، Result/Option.
Scratch probes deleted. Next: G6 (F03-3) variant-existence + payload-arity validation.

### G6 (F03-3) — CLOSED upstream; reconciliation of G5/G6 arity semantics (2026-08-31)

G6 was landed as 4b3d971 (strict enum-pattern variant-existence + payload-arity validation,
wildcard does not bypass it, invalid bindings cannot escape as TypeVars), followed by
G7 (2e5f577 mixed-+ soundness), G8 (a5a7f5f if-let lifecycle) and G9 (ded3530 array parity).

**Regression found and fixed here:** 4b3d971's strict rule rgs.len() != fields.len() also
rejected BARE payload-variant patterns (ثلاثي::أحمر on أحمر(عدد)) — a leniency the
director-approved G5 suite (e3_g5_f03_arm_consistency, cd40a47) depends on. Reconcile in
src/match_checker.rs validate_pattern: a bare 0-arg pattern on a payload variant remains
legal (binds nothing); arity diagnostics apply only when the pattern CARRIES arguments that
do not fill the payload. 0 < args < fields REJECTED (أفل), args > fields REJECTED (أكثر),
exact match ACCEPTED, and بعض still requires exactly 1 payload (some() REJECTED). Proven by
tests/e3_g6_f03_pattern_validity.rs (9 tests: variant-exists ACCEPT, non-existent REJECT,
أفل/أكثر REJECT, narrow correctness, invalid-binding no-escape, _ does not bypass, arm-scope
preservation, scalar-disc REJECT). e3_g5 suite back to 8/8; all gate suites (g6 6/6, g7 8/8,
g8 9/9, g9 8/8) + audits green.

**Pre-existing at HEAD (NOT mine, NOT touched — UNKNOWN-CONCAT policy):**
e3_type_system_hardening rows e3_c1_str_add_num_is_concat / e3_c1_num_add_str_is_concat
(assert Str+Number ACCEPT) now fail because G7 deliberately makes mixed-+ sound. They
belong to G7 closure / UNKNOWN-CONCAT maintenance, not to F03-3.