# E3-G2 — `نتيجه<T,E>` First-Class Result: Team 2 Adversarial Contract + Pre-Implementation Baseline

- **Round**: E3 closure protocol, G2 (Result) — Team 2 adversarial contract.
- **Engine of record**: `shahin::check` (arena). Verified: on all 46 probes the
  arena verdict equals the `check` verdict exactly (check OK=10 / REJECT=36 ==
  arena ACCEPT=10 / REJECT=36). Legacy `SemanticAnalyzer` is kept as a
  differential oracle only.
- **Run**: `.\setup_env.ps1 | Out-Null; cargo test --test sh_audit_e3_g2_team2_result -- --nocapture --test-threads=1`
  → **PASSES** (46 probes; the test asserts only structural sanity: probe list > 30).
- **Date**: 2026-08-30. **Baseline = PRE-IMPLEMENTATION** (G2 not built).

---

## 1. Trigger (this is a TRIGGER, NOT the spec)

`e3_c15_result_eq_same_type_ok` at `tests/e3_type_system_hardening.rs:626-631`:

```
دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { ارجع نجاح(x) }
دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }
```

Pre-implementation verdict: **REJECT** and the suite tracks it via probe **p9c**
(exact same source). The gate only proves `==` on two identifiers of one
concrete `نتيجه` type; the contract in §3 is defined strictly independently of
it. After G2, the full matrix (not just p9c) is the acceptance bar.

---

## 2. Oracle (declared contract for G2)

1. **Naming**: canonical `نتيجه<T,E>` always (no English aliases). Both spelling
   families `نتيجه`/`نتيجة` must normalize to the same type identity
   (lexer folds ة→ه, canonical = `نتيجه`).
2. **Constructors**: نجاح(T) = Ok payload, فشل(E) = Err payload — reserved
   follow the `بعض`/`لا_شيء` architecture (or arena-special nodes), NOT
   user-function lookups.
3. **Identity**: `نتيجه<T,E>` is first-class and DISTINCT from `خيار<T>`,
   `عدد`, `نص`, `منطق`, and from `نتيجه` with different type args — including
   for identical payloads.
4. **Payload binding**: نجاح/فشل payloads are checked against the declared
   T/E; wrong payload REJECTS.
5. **Inference**: bare `متغير ر = نجاح(1)` infers `نتيجه<عدد, E>` WITHOUT a lazy
   Unknown fallback; annotation context closes the free E.
6. **Equality**: NO `==` logic edits — same-type Result equality ACCEPTs and
   cross-type REJECTs automatically from structural identity.
7. **Return propagation**: `نتيجه`-returning fns return نجاح/فشل (all paths);
   Result values/calls are not numbers.
8. **`==` / `?` / pattern-matching on نجاح**: unchanged scope (see §6 C5).

---

## 3. Probe matrix (46 probes, pre-implementation observed)

Legend: **check/legacy/arena** = `shahin::check` verdict / legacy oracle / arena
oracle (ACCEPT or REJECT; PANIC=none on any probe). Contract column is the
oracle from §2. Class: `✓` = matches contract, `FR` = FALSE-RED (contract-OK
rejected), `FG` = FALSE-GREEN (contract-REJECT accepted), `MX` = MATCH but for
the wrong reason, `NA` = parse artifact.

| probe | parse | check | legacy | arena | contract | class |
|---|---|---|---|---|---|---|
| ctl1_opt_annot_some_ok | ok | OK | REJ | ACC | OK | ✓ (cf. legacy gap) |
| ctl2_option_eq_literals | ok | OK | ACC | ACC | OK | ✓ |
| ctl3_none_into_opt | ok | OK | REJ | ACC | OK | ✓ (cf. legacy gap) |
| ctl4_num_eq_control | ok | OK | ACC | ACC | OK | ✓ |
| p1a_var_annot_num_init | ok | OK | REJ | ACC | REJ | **FG** |
| p1b_fn_return_annot | ok | REJ | REJ | REJ | OK | FR |
| p1c_fn_param_annot | ok | OK | ACC | ACC | OK | ✓ |
| p1d_nested_2level | ok | OK | REJ | ACC | REJ | **FG** |
| p1e_nested_3level | ok | OK | REJ | ACC | REJ | **FG** |
| p1f_struct_field | ok | REJ | REJ | REJ | OK | FR |
| p1g_opt_payload_type_param | ok | REJ | REJ | REJ | REJ | MX (wrong reason) |
| p2a_ok_const_num | ok | REJ | REJ | REJ | OK | FR |
| p2b_err_const_str | ok | REJ | REJ | REJ | OK | FR |
| p2c_ok_in_fn_body_return | ok | REJ | REJ | REJ | OK | FR |
| p2d_err_in_fn_body_return | ok | REJ | REJ | REJ | OK | FR |
| p3a_infer_t_from_payload | ok | REJ | REJ | REJ | OK | FR |
| p3b_infer_e_from_payload | ok | REJ | REJ | REJ | OK | FR |
| p3c_bare_ok_infer | ok | REJ | REJ | REJ | OK | FR |
| p3d_bare_err_infer | ok | REJ | REJ | REJ | OK | FR |
| p3e_bare_ok_used_as_num | ok | REJ | REJ | REJ | REJ | MX |
| p4a_num_result_str_payload | ok | REJ | REJ | REJ | REJ | MX |
| p4b_err_payload_number | ok | REJ | REJ | REJ | REJ | MX |
| p5a_ok_into_num | ok | REJ | REJ | REJ | REJ | MX |
| p5b_ok_into_option | ok | REJ | REJ | REJ | REJ | MX |
| p5c_err_into_option | ok | REJ | REJ | REJ | REJ | MX |
| p5d_err_into_num | ok | REJ | REJ | REJ | REJ | MX |
| p5e_some_into_result | ok | OK | REJ | ACC | REJ | **FG** |
| p5f_none_into_result | ok | OK | REJ | ACC | REJ | **FG** |
| p6a_self_eq_var | ok | REJ | REJ | REJ | OK | FR (≤ gate) |
| p6b_eq_ok_ok | ok | REJ | REJ | REJ | OK | FR |
| p6c_eq_err_err | ok | REJ | REJ | REJ | OK | FR |
| p6d_eq_ok_err_diff | ok | REJ | REJ | REJ | REJ | MX |
| p6e_eq_ok_payload_diff | ok | REJ | REJ | REJ | REJ | MX |
| p6f_eq_annot_diff_type | ok | REJ | REJ | REJ | REJ | MX |
| p7a_if_branch_ok | ok | REJ | REJ | REJ | OK | FR |
| p7b_if_else_ok_err | ok | REJ | REJ | REJ | OK | FR |
| p7c_result_in_num_fn | ok | REJ | REJ | REJ | REJ | MX |
| p7d_lossless_call_propagation | ok | REJ | REJ | REJ | OK | FR |
| p8a_ok_vs_option_same_payload | ok | REJ | REJ | REJ | OK | FR |
| p8b_cross_cmp | ok | REJ | REJ | REJ | REJ | MX |
| p8c_fail_payload_none | ok | REJ | REJ | REJ | REJ | MX |
| p8d_fail_vs_none_interchange | ok | REJ | REJ | REJ | REJ | MX |
| p9a_option_of_result | ok | REJ | REJ | REJ | OK | FR |
| p9b_result_of_option | **ERR** | REJ | REJ | REJ | OK | NA (parse gap) |
| p9c_gate_call_shape | ok | REJ | REJ | REJ | OK | FR (**gate**) |
| p9d_call_mismatch_annot | ok | REJ | REJ | REJ | REJ | MX |

### Totals (check == arena on all 46)

- probes **46**, parse errors **1**, engine PANICs **0** (check 0).
- legacy: ACCEPT **3**, REJECT **43**; arena: ACCEPT **10**, REJECT **36**.
- **Legacy↔arena disagreements: 7** — ctl1, ctl3, p1a, p1d, p1e, p5e, p5f
  (in every disagreement arena ACCEPTs while legacy REJECTs).

### Classification

| class | count | probes |
|---|---|---|
| ✓ match (contract met) | 5 | ctl1 ctl2 ctl3 ctl4 p1c |
| FALSE-RED (contract-OK, engine REJECTs) | 19 | p1b p1f p2a p2b p2c p2d p3a p3b p3c p3d p6a p6b p6c p7a p7b p7d p8a p9a p9c |
| FALSE-GREEN (contract-REJECT, arena ACCEPTs) | 5 | p1a p1d p1e p5e p5f |
| MATCH but wrong reason | 16 | p1g p3e p4a p4b p5a p5b p5c p5d p6d p6e p6f p7c p8b p8c p8d p9d |
| PARSE artifact (unexpressible) | 1 | p9b |

---

## 4. Engine root-cause findings — Arena (authority)

1. **No Result in `ArenaTypeKind`** (`src/semantic_arena.rs:217`, enum ~61-89):
   there is `Optional(TypeId)` but no `Result(T,E)` variant, and
   `type_name_to_kind` (`:2886`) has no `نتيجه` entry → every Result annotation
   degrades to `Unknown`.
2. **Generic params are dropped before semantic analysis**: `convert.rs:85-96`
   builds `Node::TypeAnnotation { name, params: Vec::new() }` — the arena only
   ever sees the base name. So `نتيجه<...>`/`خيار<...>` are checked by base name
   alone; `check_type_compatible` (`:2947`) then ACCEPTs anything when
   `expected==Unknown` (same punch-through that disarmed F02 type-annotation
   enforcement). This is the FALSE-GREEN mechanism (p1a/p1d/p1e/p5e/p5f).
3. **نجاح/فشل are not recognized**: they parse as `CallExpression` to plain
   identifiers; `visit_identifier` emits `متغير غير معرّف: نجاح`
   (`semantic_arena.rs:3860/3876`). Observed arena messages (decoded from
   codepoints): `متغير غير معرّف: نجاح` and `متغير غير معرّف: فشل`. This alone
   REJECTs all constructor probes (and drives the 19 FALSE-REDs).
4. **MECH-PIN evidence** (probe harness, arena public API):
   - `متغير ن: نتيجه<عدد، نص> = 1` → ann_str="نتيجه<عدد, نص>",
     ann_arena_type=`Some(Unknown)`, value=NumberLiteral→`Some(Number)`.
   - `متغير ن: نتيجه<عدد، نص> = نجاح(42)` → ann=`Unknown`, value=
     `CallExpression{function, arguments:[...]}` → `Some(Unknown)`.
   - `متغير ر = نجاح(1)` → CallExpression → `Some(Unknown)`.
   - `متغير ن: نتيجه<خيار<عدد>، نص> = نجاح(بعض(1))` → annotation string intact
     (mixed nesting parses) yet ann=`Unknown`; the call converts with
     `arguments: []` (see §5).

## 5. Parser artifact (hand to G1/parser owner)

p9b `متغير م: نتيجه<خيار<عدد>، نص> = نجاح(بعض(1))` is **PARSE_ERR**; decoded
message: `"خطأ: <لنا...> RParent لكننا وجدنا EOF (pos:19)"`
(codepoints `22 62e,637,623,3a,20,... ,52,50,61,72,65,6e,20,... ,45,4f,46,20,28,70,6f,73,3a,31,39,29,22`).
Mechanism: a `بعض(1)` **SomeExpression used as a call argument consumes the
call's closing `)`**, leaving the outer call at EOF. This is a **pre-existing
parser gap independent of Result** — it blocks *any* function that takes a
`بعض(...)` argument (Option-payload-in-Result is therefore UNEXPRESSIBLE today).
Note `بعض(نجاح(1))` (p9a, SomeExpression *wrapping* a call) parses fine.

## 6. Legacy (`src/semantic/mod.rs`) — where legacy stands

1. `string_to_type` fallback (`:1749`, case `~:1846-1954`): `نتيجه<عدد، نص>` →
   `Generic("نتيجة", [Number, Str])` via Arabic normalization (ه→ة in
   `trait_checker.rs:74-76`). Legacy therefore knows `نتيجه` only as an
   un-tracked generic — observed message `تضارب في الأنواع: نتيجة<عدد, نص> ...`.
2. The **only** name-based Result recognition is the `?`-operator unwrap
   (`:6526-6620`): `is_result` at `:6548` and `:6570` accept
   نتيجة/نتيجه/Result/nahja. That path is unreachable by this matrix (no `?`).
3. `analyze_var_statement` (`:4101`) enforces annotation-vs-initializer via
   `unify`; Generic-vs-Number/Optional → mismatch → legacy REJECTs
   annotation-only probes (p1a/p1d/p1e/p5e/p5f — the 5 FALSE-GREENs in arena
   are **DISAGREEMENTS**: legacy REJECTs, arena ACCEPTs).
4. Unknown function call → ownership error `خطأ داخلي في الملكية: توقيع الملكية
   مفقود للدالة 'نجاح'` (`:5343`). So legacy REJECTs every نجاح/فشل call for a
   *different reason* than the arena (ownership vs undefined-identifier) — the
   two engines "agree" only on the REJECT verdict, never on mechanism.
5. ctl1/ctl3: legacy has no `خيار` canonical identity either —
   `تضارب ... خيار<عدد>` / ownership for `لا_شيء()` → the whole Option
   identity mismatch with arena predates G2.

## 7. Status of the 5 director conditions (base state)

| # | Condition | Status pre-G2 |
|---|---|---|
| C1 | Basic Result object values (نجاح/فشل constructors, payload binding) | **FAIL** — نجاح/فشل undefined identifiers (arena) / ownership errors (legacy); payload never modeled. |
| C2 | المصدر ownership-signature property on نجاح/فشل calls | **FAIL (unreachable)** — calls never resolve, so no signature can be attached. |
| C3 | Nested-generic chaining — a generic type argument is freed when the preceding annotation closes (`نتيجه<خيار<عدد>، نص>`, depth-2/3) | **Vacuously not violated but functionally UNMET** — params dropped at conversion, all nests collapse to `Unknown`; nothing is *checked*. |
| C4 | `==` by structural identity; **no `==` logic edits** | **FAIL** — same-type Result self-equality (p6a/b/c) currently REJECTs for the wrong reason; G2 must make it ACCEPT purely via a concrete type identity. |
| C5 | `?` operator and english Result naming are NOT targets | **SATISFIED by scope** — no `?` in the matrix; naming rule handled by existing lexer folding (ة→ه) once نتيجه becomes a type. |

## 8. Hand-off / ambiguities for the coordinator

1. **Constructor mechanism**: نجاح/فشل must NOT remain user-function lookups.
   Recommend reservation in the arena (`Result(T,E)` kind + Ok/Err nodes at the
   same level as `OptionalValue`/Some/None), OR first-class magic identifiers —
   a contract decision; G2 must pick one.
2. **Inference without lazy Unknown**: p3c/p3d (bare نجاح(1)/فشل("x")) require
   `نتيجه<عدد, E>` with the free side left as a *type variable/E*, not `Unknown`
   (Unknown would disarm every downstream check — the exact FALSE-GREEN bug in §4-2).
3. **Legacy parity is broken today**: legacy models نتيچه only as an untagged
   `Generic("نتيجة",…)`. After G2, legacy parity tests (shadow) will need a
   deliberate stance: extend legacy or accept known divergence.
4. **Naming/data**: stdlib `src/stdlib/نتائج.sha` declares `هيكل نتيجة<T,E>`
   with constructors `نجح`/`فشل` (note `نجح` ≠ `نجاح`). It is NOT loaded in
   harness runs; reconcile `نجاح`/`فشل` reserved names with it.
5. **Parser blocker**: §5 (`بعض(...)` in call argument) must be fixed before any
   `نتيجه<خيار<..>>`-containing code can be written; hand p9b to the parser
   owner.