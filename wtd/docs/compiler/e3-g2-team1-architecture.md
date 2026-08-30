# E3 Closure — G2 Team 1: نتيجه<T,E> First-Class Architecture

Status: RESEARCH COMPLETE — architecture plan only (NO source changes; another team builds).
Date: 2026-08-30
Gate: E3-F01 (`e3_c15_result_eq_same_type_ok`) + E1.9 (`tests/e19_option_result_contract.rs`)
Scope: model `نتيجه<T,E>` (نجاح(T)/فشل(E)) at the SAME architectural level as the modeled
`خيار<T>` (بعض/لا_شيء); preserve E1-INST-3 canonical identity and the D-gates.

---

## 0. Executive Summary

`نجاح`/`فشل` are plain identifiers today. They convert to ordinary `CallExpression`s of
functions named `نجاح`/`فشل` that never exist in the arena registry, so semantic analysis
emits `متغير غير معرّف: نجاح` **before any** `==` check (root cause established in
`docs/compiler/e3-f01-investigation.md:12-27`; refutes GLOBAL_GAP_MATRIX F-01's "`==`
operator" claim, matrix line 84).

The fix surface is **not** equality (`semantic_arena.rs:4510-4516` already allows same-type
`==`), **not** the return annotation (a `نتيجه<عدد، نص>` annotation is currently just a raw
string that resolves to `Unknown`). It is three piers, each mirroring a place where Option
already works:

1. **Type kind** — a new `ArenaTypeKind::Result(Ok, Err)` so annotations, constructors and
   inference converge on one canonical interned `TypeId` (the same mechanism that gives
   `خيار<عدد>` its E1-INST-3 canonical identity).
2. **Constructors** — `نجاح`/`فشل` recognized as Result constructors, seeded exactly like
   builtins but with the payload type inferred.
3. **Composites** — patterns (`نجاح(خ)`/`فشل(رسالة)`), match exhaustiveness, payload
   narrowing, and MIR lowering mirroring the Option/`enum_خيار` path.

---

## 1. Pipeline Trace — where Option lives today, where Result taps in

### 1.1 Lexing
- `بعض`→`Token::Some` (src/lexer.rs:403), `لا_شئ`→`Token::None` (src/lexer.rs:406).
- `خيار`/`نتيجه`/`نجاح`/`فشل` are NOT keywords — plain identifiers. `نتيجة` (with ة,
  if present in the keyword table ~lexer.rs:416) is DWARF'd in `read_identifier` by
  ة→ه folding (audit_runner.rs:425; ast_to_mir.rs:773 does the reverse ه→ة); only the ه
  spelling survives normal source.

### 1.2 Parsing
- `بعض(...)`→`parse_some_expression` (src/parser.rs:1260, 1536); `لا_شئ`→`NoneExpression`
  (parser.rs:1253-1259).
- Generic type annotations (`خيار<عدد>`) are captured as ONE raw string
  `format!("{}<{}>", base, parts.join(", "))` leaving cur on the last token
  (parser.rs:2180-2227). `متغير`/`دالة`/parameter/return annotations all funnel through it.
- Match patterns: `بعض(ق)`→`Pattern::EnumTuple{enum_name:"خيار", variant:"بعض"}`,
  `لا_شئ`→`Pattern::EnumUnit{enum_name:"خيار", variant:"لا_شئ"}` (parser.rs:3338-3372).
  A bare identifier pattern `نجاح(خ)` currently falls to `Pattern::Binding("نجاح")`
  (parser.rs:3276-3330) and does NOT parse as a variant tuple.

### 1.3 Conversion
- `SomeExpression`→`Node::OptionalValue{inner:Some}` (src/convert.rs:570-573);
  `NoneExpression`→`Node::OptionalValue{inner:None}` (convert.rs:489-491).
- `TypeAnnotation` ALWAYS interns the whole raw string into `name` with
  `params: Vec::new()` (convert.rs:75-94) — generic params are NOT carried to semantic.
- `Pattern::EnumTuple{enum_name:_, variant, bindings}`→`PatternEnum{name:intern(variant),
  variant:intern("")}` (convert.rs:790-794). Note the quirk: the ENUM name is dropped and the
  VARIANT name lands in the `name` field (see §3.7/§4 risk).

### 1.4 Semantic analysis (arena engine)
- Entry: `analyse()` = register primitives (semantic_arena.rs:446) → register builtins (:502)
  → pre-register fn signatures (:552) → walk (:968-979).
- **Annotation path**: `visit_type_annotation` (:4962) → `resolve_annotation_kind` (:2341)
  → `split_generic_annotation` (:2528) → `is_optional_base` (:2571, matches
  `خيار|اختياري|option|Optional` after `normalize_arabic_name`) →
  `resolve_element_kind` (:2378) → `ArenaTypeKind::Optional(self.intern_type(inner))` (:2353).
  Any other generic name (e.g. `نتيجه<عدد، نص>`) falls to `resolve_named_type` (:2356,
  :2902) → `type_name_to_kind` (:2886) → **Unknown**. This is the exact annotation gap.
- **Constructor path**: `visit_optional_value` (:4750-4763): `بعض(x)` →
  `Optional(intern_type(tid(x)))`; bare `لا_شئ` → `Optional(intern_type(Unknown))`.
- **Identity/E1-INST-3**: `intern_type` interning (semantic_arena.rs:467-486) + derived
  `PartialEq` on `ArenaTypeKind` (derives at :60) — both `خيار<عدد>` and `بعض(1)` produce
  `Optional(intern_type(Number))`, i.e. the SAME `TypeId`. `types_compatible` (:2204),
  `check_type_compatible` (:2947) and the `==` guard (:4510-4516) all use exact kind
  equality, so canonicalization is value-based, not key-table-based.
- **Calls**: `visit_call_expression` (:4308) visits the callee identifier; the non-generic
  path looks up `function_registry.get(name)` (see :4426 region); on miss,
  `visit_identifier`'s final `else` (:3874) emits `متغير غير معرّف` (:3860). `نجاح`/`فشل`
  hit this today.
- **Patterns**: `narrow_pattern_bindings` (:2992) — `PatternEnum` vs
  `ArenaTypeKind::Enum(..)` binds arm payloads (:2994-3007); vs `Optional(inner)` binds the
  `بعض(ق)` payload (:3008-3017, note no variant-name filtering — see §3.7).
- Match exhaustiveness: `match_checker.rs:225-239` hardcodes the two Option arms
  بعض/لا_شئ for `ArenaTypeKind::Optional`.

### 1.5 MIR (arena_to_mir.rs)
- `mir_type_of` (:618) — the arena `TypeId` IS the MIR type id; passes through.
- `map_semantic_type` (:289) — `Optional(inner)`→`ShahinType::Optional` (:331-334);
  `Generic(sym, args)`→`ShahinType::Generic(name, args)` (:387-396, comment: "Phase F will
  resolve these to concrete types during call/struct lowering").
- `TypeVar` substitution during monomorphization (:367-386): concrete from
  `current_type_mapping`, else `[M-1]` panic. Result payloads flowing through generics reuse
  this untouched.
- Constructor lowering for Option: `Node::OptionalValue` →
  `StructConstruct{ result_ty, struct_type:"enum_خيار", fields:[("tag",disc),
  ("data",payload)] }` (:3185-3215), variant hardcoded "بعض"/"لا_شئ", discriminant via
  `find_variant_discriminant("خيار", variant)` (:3538, lookups `lookup_type_id_by_name`
  semantic_arena.rs:2751). Instance enum name "enum_خيار<عدد>" is the E1.9 dump assertion
  (tests/e19_option_result_contract.rs:120) and the Result twin must be
  "enum_نتيجه<عدد، نص>" (:190).
- Pattern lowering: `Node::PatternEnum` reads `name` (→ struct_type `format!("enum_{}",
  name)`), fetches discrimimant via `find_variant_discriminant`, extracts `data{i}` payload
  fields, `SwitchInt` on tag (:3483-3528). Depends on the §1.3 quirk (name==variant name).

### 1.6 Legacy engine (src/semantic/mod.rs — parity oracle)
- `ShahinType` (semantic/mod.rs:108-139) has NO Result variant.
- `string_to_type` (:1749) parses `Type<T,U>` strings; its base-name arms cover
  مصفوفة/اختياري/مؤشر/منطقة/مستقبل (:1807-1845) but **not** خيار or نتيجه — both fall to
  the `_ =>` generic-enum arm (:1846). Legacy Optional is spelled `اختياري` only.
- `unify` (:1565): `Optional(i1)==Optional(i2)` recurses (:1589); `Generic` by name+params
  (:1596-1606); `==`/comparison calls unify (:5133-5136). Result-vs-Result needs an arm;
  Result-vs-Optional is naturally unequal (distinct names/structs).
- `?` operator recognizes Result/Option only as user-defined Struct/Enum base names
  نتيجه/نتيجة/Result/nahja (:6527-6628) and constructor method-calls `نتيجة.نجاح(...)`
  (:6630-6740). No standalone `نجاح(x)`/`فشل(x)` first-class handling.

### 1.7 Stdlib encoding (compatibility pressure)
- `src/stdlib/نتائج.sha` models Result as a STRUCT `نتيجة<T,E>` with fields
  `نجاح:منطقي, قيمة:T, خطأ:E` plus FREE FUNCTIONS `نجح<T,E>` and `فشل<T,E>`.
  `فشل(...)` is already called by stdlib/خيارات.sha:39 and عمليات.sha:18.
- Consequence: `فشل` is a NAME IN USE (legacy stdlib). Treating `فشل` as a builtin/constructor
  in the arena engine is fine in test harnesses (no stdlib loaded), but collisions must be a
  coordinator decision (§4-D2).

---

## 2. Candidate Change List (ordered; ~A-only first)

**P1 — Arena type kind (no ripple to other engines)**
1. Add `ArenaTypeKind::Result(TypeId, TypeId)` at semantic_arena.rs:61-89 (Ok-tid, Err-tid;
   derived `PartialEq/Eq/Hash` give structural identity — no other change for equality).
2. `intern_type` (:467) already dedups by value → annotations/constructors/inference converge.
   Register nothing extra: nothing about E1-INST-3 instance keying is touched.

**P2 — Annotation resolution**
3. `is_result_base` next to `is_optional_base` (:2571): `matches!(normalize(base),
   "نتيجه" | "نتيجة" | "Result")` — canonical spelling is نتيجه; ة folds to ه via
   `normalize_arabic_name` (same policy as D2's عدد vs عددی, никогда two kinds).
4. `resolve_annotation_kind` (:2341): after the optional branch add
   `Result(intern_type(elem(parts[0])), intern_type(elem(parts[1])))`, each `Unknown` when the
   part is absent. Nested `خيار<..>`/`مصفوفة<..>` elements reuse `resolve_element_kind` (:2378).

**P3 — Constructors (Minimal, per F-01 option A)**
5. Seed the arena `function_registry` with `نجاح`/`فشل` (1 param `Unknown`) via
   `register_builtins` (:502) — kills the `متغير غير معرّف` for the callee identifier.
6. In `visit_call_expression` (:4308), before the registry-return fallback, special-case the
   callee name: `نجاح(x)` → set call type `Result(intern(tid(x)), intern(Unknown))`;
   `فشل(x)` → `Result(intern(Unknown), intern(tid(x)))`. Payload is concrete; the other side
   stays `Unknown` until constrained (ان annotation/return/==/inference), mirroring
   `لا_شئ` = `Optional(Unknown)` (E-open default policy, §4-D1).
   (Alternative B = lexer tokens `Token::Ok/Err` + AST nodes + `visit_result_value`, deferred.)

**P4 — Patterns & match (E1.9 hard requirement)**
7. `parse_match_pattern` (parser.rs:3338-3372): special-case bare `نجاح(...)`/`فشل(...)`
   → `Pattern::EnumTuple{enum_name:"نتيجه", variant:"نجاح"/"فشل"}` (مثل `بعض` for خيار).
8. `match_checker.rs`: add an `ArenaTypeKind::Result(..)` arm to `check_exhaustiveness`,
   demanding `نجاح`/`فشل` coverage (mirror :225-239).
9. `narrow_pattern_bindings` (semantic_arena.rs:2992-3017): add a `Result(ok, err)` arm tying
   the pattern's variant to the correct payload tid (variant name is available in the `name`
   field per the convert quirk — confirm before writing; see §4-D4).

**P5 — MIR lowering**
10. `arena_to_mir.rs` constructor path: special-case calls to `نجاح`/`فشل` (mirror
    `Node::OptionalValue`, :3185-3215) → `StructConstruct{ result_ty, struct_type:
    "enum_نتيجه", fields:[("tag",disc),("data",payload)] }` with variants نجاح/فشل.
11. Register canonical meta-enums `خيار` (بعض/لا_شئ, discrimintants 0/1) and `نتيجه`
    (نجاح/فشل) into `named_types` (or hardcode discriminants in `find_variant_discriminant`)
    so the MIR tag switching is correct (:3538, :3483-3528).
12. `map_semantic_type` (:289): add `Result(ok,err)` → (recommended) `ShahinType::Generic(
    "نتيجه", vec![ok,err])` reusing the existing Phase-F concrete-generic resolution —
    NO new `ShahinType::Result` variant (avoids the Display/unify/substitution ripple in
    semantic/mod.rs). Verify `shahin_type_encoding` renders "enum_نتيجه<عدد، نص>" before
    committing to Generic vs a dedicated variant (R4).

**P6 — Legacy parity (decide, §4-D3)**
13. If parity: add `نتيجه|نتيجة|Result` base arm to legacy `string_to_type` (:1749,
    :1846) producing a new `ShahinType::Result` (with unify arm :1589 region) — larger ripple;
    otherwise arena-only and document the差異.

---

## 3. Identity / Compatibility / Inference Algorithms

**Canonical identity (E1-INST-3 preserved).** The Option identity is NOT a key table; it is
`intern_type` value interning (semantic_arena.rs:467-486) + derived `PartialEq` over
`ArenaTypeKind`. `خيار<عدد>` (annotation, :2353) and `بعض(1)` (constructor, :4762) both
reduce to `Optional(Number_interned)` → one `TypeId`. For Result the same holds
structurally:
`Result(Number_tid, Str_tid)` from annotation == from `نجاح(1)` in a `نتيجه<عدد، نص>`
return == from inference — one canonical type, deduped in the arena table. Distinctness of
Result vs Optional is automatic (different variants, non-equal).

**Compatibility.** `check_type_compatible` (:2947) = Unknown-wildcard, TypeVar-wildcard,
exact `==`, numeric cross; no arm needed for Result. `types_compatible` (:2204) = exact
`==` + numeric list; no arm needed. `==` operator (:4510-4516): already
`if !lt_unresolved && !rt_unresolved && lt != rt ... error` — equal Results pass without ANY
equality change; Result-vs-Number/خيار/فشل-payload-mismatch → "لا يمكن مقارنة".

**Inference.** Payload side concrete at construction (نجاح(1) → Result(Number,Unknown);
فشل("قسمة") → Result(Unknown,Str)). The open E side satisfies checks via Unknown-wildcards
then sticks to the eventual annotation/return constraint. Generic functions returning
`نتيجه<T,E>` monomorphize through the existing TypeVar→`current_type_mapping` machinery
(map_semantic_type :367-386) — no new inference path.

**E1-INST-3 D-gates unaffected.** InstanceKey derivation (arena_to_mir.rs:1136 →
`shahin_type_encoding`) and `instantiation_cache` are untouched; Result types are plain
interned kinds feeding those channels just like Optional. `name_to_shahin_type`
(arena_to_mir.rs:1130) needs نتيجه → `Generic("نتيجه", args)` if explicit `::<...>` type args
are used, mirroring how struct/generic names resolve there (:1143-1151).

---

## 4. Design Decisions for Coordinator

- **D1 (E-open default)** — for `فشل(x)` with no constraint, E = `Unknown` (parallel to
  `لا_شئ`→`Optional(Unknown)`); error ONLY on an observable contradiction (annotation,
  return check, `==`, match payload). Do NOT hard-fail "cannot infer E".
- **D2 (stdlib collision)** — `فشل` (and `نجح`) already exist as free functions in
  src/stdlib/نتائج.sha (`فشل` is called by two other stdlib files). Decide whether the arena
  engine's `فشل` constructor and the stdlib `فشل` function must coexist (recommend: yes, and
  do NOT add `نجح`/`نجاح`-function to the builtin registry if stdlib keeps it; confirm with
  stdlib owner).
- **D3 (legacy parity path)** — today legacy `string_to_type` doesn't even recognize `خيار`
  (Option = `اختياري`); arena recognizes both. Accept arena-first-only for نتيجه (recommended),
  or add a `ShahinType::Result` (+unify). Parity has real ripple (Display/ownership/type_inference
  `CompoundType`).
- **D4 (pattern-naming quirk)** — convert.rs:790-794 stores the VARIANT name in
  `PatternEnum.name` and drops enum_name (it's discarded in `Pattern::EnumTuple{enum_name:_,
  ..}`). MIR pattern lowering (arena_to_mir.rs:3484-3496) formats `enum_{name}` from that —
  for Option matches this only "works" if the variant name is used as the enum name for the
  lookup. Decide: (a) keep quirk and special-case نجاح/فشل by variant-name; or (b) carry the
  real enum name in `name` (wider change). Recommendation: (a) for the minimal slice; file (b).
- **D5 (MIR type mapping)** — prefer `Generic("نتيجه",[ok,err])` over a new `ShahinType::Result`
  (§2-P5.12); coordinator approves the encoding check on `enum_نتيجه<عدد، نص>` dump for E1.9.
- **D6 (MIR meta-enums)** — registering canonical خيار/نتيجه enums for discriminants (§2-P5.11)
  is shared MIR/team territory; timetabling is on the building team.

## 5. Risks & Mitigations

- **R1 Builtin-name change audit** — making `نجاح`/`فشل` resolve as builtins alters any gate
  that asserts them as unknown identifiers (F-01 B-series probes). Mitigation: mirrored
  probes updated in the SAME change; document in the Team 1 change report for Team 2's
  unfreeze protocol (e1-inst3-acceptance-contract.md:37-40).
- **R2 Order discipline** — `نتيجه<نص، عدد>` vs `نتيجه<عدد، نص>` are distinct Result kinds
  (structural). B4 probe (F-01 report :47) + E1.9 "order swap" case must stay REJECT.
- **R3 Phase-F coupling** — mapping to `Generic("نتيجه",..)` depends on Phase F resolving a
  builtin generic with no user struct. If Phase F requires a registered struct, fall back to
  a dedicated `ShahinType::Result` or register a canonical `نتيجه` struct in the registry.
- **R4 MIR dump naming** — "enum_نتيجه<عدد، نص>" (E1.9 :190) and "enum_خيار<عدد>" (:120)
  must be produced identically; validate the encoding path before building P5.
- **R5 `==` with Unknown sides** — `نجاح(1) == فشل(1)` → Result(Number,Unknown) vs
  Result(Unknown,Number) are UNEQUAL kinds → rejected (B-series wants reject). A later
  "latent Unknown masking" (S4, e3-closure-investigation-round.md:53) is a known accepted
  risk (matches today's Option behavior).
- **R6 Result-vs-Optional cross equality** — always unequal (distinct kinds), never a silent
  subtype jump.
- **R7 Exhaustiveness** — only `Result` without wildcard/`فشل`/`نجاح` arm is flagged
  (вои поправка mirrors Optional; `_` counts as catch-all at match_checker.rs:166-168).

## 6. Test Plan (maps Team-2 E1.9 + E3-F01 dims)

| # | Dim | Observable | Anchor |
|---|---|---|---|
| t1 | Identity | `نتيجه<عدد، نص>` annotation and `نجاح(1)`/`فشل("x")` share ONE TypeId (arena table dedup); `خيار<عدد>` remains its own | intern_type :467 |
| t2 | Annotation | let/return/param annotations accept matching constructors; wrong payload (`نجاح("نص")` vs نتيجه<عدد,نص>) rejected like e19_05b | visit_let :3226, visit_return :3932, check_type_compatible :2947 |
| t3 | Equality | ننجاح(1)==نجاح(1) OK; فشل("x")==فشل("x") OK; ننجاح(1)==فشل(x)/ننجاح(1)==1/نتيجه<عدد,نص> swap REJECT | == guard :4510 |
| t4 | Patterns | `طابق` نجاح/فشل arms bind+print payloads; missing-variant diagnostic; wildcard allowed | match_checker :225+, narrow :2992 |
| t5 | Inference | `متغير ر = نجاح(1)` → Result(Number,Unknown); return-position E constrained by annotation | visit_optional path analog :4750, return :3932 |
| t6 | MIR | dump contains `enum_نتيجه<عدد، نص>`; نجاح/فشل → tagged StructConstruct with distinct discriminants | arena_to_mir :3185, :3483, :3538 |
| t7 | Negatives | context-free misuse diagnosed, never ICE, never silently defaulted (mirror e19_05) | visit_call :4308 |
| t8 | Capstone | E1.9 runnable executable prints payloads from both نجاح and فشل arms (mirror e19_02b/e19_06) | e19 harness |
| t9 | E1-INST-3 regression | D1/D2/D3 stay green; `instance_cache`/`الهوية__*` names unchanged; a5 (vestigial encoding) pinned | e1-inst3-acceptance-contract.md |
| t10 | Option regression | بعض/لا_شيء suite unaffected (خيار/option/Optional still canonical) | is_optional_base :2571 |

## 7. E1-INST-3 Preservation Statement

The Result addition must reuse — and therefore not disturb — the ONE mechanism that makes
Option's identity canonical: `intern_type` value interning + `ArenaTypeKind` derived
equality (semantic_arena.rs:467-486). It must NOT introduce a new named-type cache, a second
normalization table, or a Result-specific InstanceKey. Everything below the arena stays
unchanged: `ast_arena` nodes, `TypeId` = MIR TypeId, `current_type_mapping` monomorphization,
`name_to_shahin_type`→`shahin_type_encoding` instance derivation (arena_to_mir.rs:1136),
`instantiation_cache`, and the eslint D-gate observables. The only added names are the
canonical `نتيجه` base (نتيجة folds to it — one spelling, one instance, same rule as عدد vs
عددی) and the `نجاح`/`فشل` constructor resolution inside the semantic arena visitor.

Invariants: E4 = 45/45, FINDING-04 = FIXED + MIR-PROVEN, E1-INST-3 = CLOSED, E1.9 = target.
No source file was modified during this investigation.