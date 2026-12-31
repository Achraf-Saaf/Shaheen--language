# AO-LEGACY-PATTERN-BINDING-LOST-01 — `طابق`/`اذا دع` arm bindings never existed on the shipping front-end

Status: **CLOSED** (repair implemented, regression cells pinned, full-tree sweep re-measured)
Date: 2026-11-04
Branch: `milestone/i9.3` (no branch change, no commit, working tree preserved)
Baseline for attribution: `03d7ce2a` and the older `shahin_snap.exe`

## 1. Finding

`normalize_program` rewrites every `طابق` into a `ConditionalExpression` whose arms are
`ConditionalBranchKind::Pattern(..)` (`src/normalizer.rs::match_to_conditional`), and the
semantic walk receives the **normalized** program while MIR lowering receives the
**original** one (`src/main.rs`: `analyzer.analyze_with_arena(&normalized_program, ..)`).

In `SemanticAnalyzer::analyze_conditional_expression` the pattern arm was
`crate::ast::ConditionalBranchKind::Pattern(_) => {}` — a silent no-op — and the `اذا دع`
arm analysed only its initialiser, never declaring the binding name. The only visitor that
declared pattern bindings, `analyze_match_expression` → `analyze_pattern`, is unreachable on
the default CLI because the normalized program contains no `MatchExpression`.

This is present verbatim at `03d7ce2a` (line 6374) and reproduces on `shahin_snap.exe`, so it
is a pre-existing shipping-path defect, not a regression from the current working tree.

Measured consequence (identical on both):

| Source shape | Before | Now |
|---|---|---|
| `طابق ش { شكل::دائره(ن) => ن }` | `[errorE20001] المتغير 'ن' غير معرّف` | Accept, runs, prints `7` |
| `طابق خ { بعض(ص) => ص }` (Option value) | E20001 on `ص` | Accept, runs, prints `42` |
| `طابق ن { نجاح(ق) => ق }` (user `نوع نتيجة`) | E20001 on `ق` | Accept |
| `طابق ن { نتيجه::نجاح(ق) => ق }` vs `نوع نتيجة` | false reject `نمط التعداد 'نتيجه' لا يتطابق مع النوع المطبوق 'نتيجة'` (6 cells) | Accept |
| `اذا دع س = خ { ص: عدد = س }` | E20001 on `س` | Accept |
| `طابق خ { لا_شئ => 0 }` (Option discriminant) | `نمط التعداد يتطلب تعبير من نوع تعداد` | Accept |

Because the binding never existed, an arm body that used its payload name was **rejected**, while
an arm body that invented any *other* name was accepted only because nothing checked the
pattern — never because it was validated. This is the reason SRP-01 kept Option/Result payload
features in isolated probes rather than in the composite `sis_*.sha` programs.

## 2. Repair

`src/semantic/mod.rs`:

1. `analyze_conditional_expression` now declares the arm's bindings **inside the per-arm scope**
   it already opened (`push_scope()` … `pop_scope()` with ownership snapshot/restore), so a
   payload name is visible to that arm's body and dies with the arm.
2. Pattern arms are typed from `resolve_type(disc_type)` — the same resolved discriminant
   `analyze_match_expression` feeds to `analyze_pattern`.
3. `analyze_pattern` learned the builtin option/result shapes. The parser spells `بعض(ص)`/`لا_شئ`
   with `enum_name:"خيار"` and `نجاح(ق)`/`فشل(خ)` with `نتيجه` (`src/parser.rs`), while this layer
   carries the value as `Optional(inner)`, `Generic(base, params)` or an instantiated
   `Enum("نتيجة<..>", ..)`. Payload types are read from whichever shape the scrutinee has; the
   accepted spellings and the one-payload arity rule are the same sets `match_checker.rs` and
   `arena_to_mir.rs` (`builtin_variant_discriminant`) already apply on the arena path.
4. Builtin name families fold (`pattern_names_type` / `is_builtin_option_name` /
   `is_builtin_result_name`), so `نتيجه` vs `نتيجة` and `خيار<عدد>` vs `خيار` are the same type.
   A user enum keeps the exact-name rule, so `لون::أخضر_داكن` is still a real reject.
5. `اذا دع` binds the narrowed payload (`نarrowed_iflet_type`): `خيار<T>`→`T`,
   `نتيجه<T,_>`→`T`, unresolved stays unresolved. A non-option/result initialiser is
   **rejected**, not bound to the whole value — `اذا دع س = 5` must not become a silent accept.

No new rejection was invented for a program that used to compile: the only added diagnostics are
for payload-arity mismatches and for `اذا دع` on a non-option/result value, both of which the
arena path already reported.

## 3. Evidence

Probes (`.temp/adj65/`), default CLI, after the repair:

| Probe | Shape | Exit | Result |
|---|---|---|---|
| `p_enum_bind.sha` | user enum tuple payload arm | 0 | compiles, links, runs |
| `some_bind.sha` | Option value + `بعض(ص)`/`لا_شئ` | 0 | compiles, links, runs |
| `p_opt_bind.sha` | `خيار<عدد>` **parameter** | 1 | two E20003 left, see §4 |
| `p_result_bind.sha` | `نجاح(9)` call | 1 | one E30010 left, see §4 |
| `ok_typed.sha` | `نتيجه<عدد، نص>` binding | 1 | one E30010 left, see §4 |

Regression cells: `tests/legacy_pattern_arm_bindings.rs` (PB1–PB8), all passing —
payload arms accept, builtin name families accept, Option arms accept, `اذا دع` narrowing
accepts, arm bindings do not escape the arm, payload arity is still rejected, `اذا دع` on a
scalar is rejected, and the repaired program reaches MIR with `[GATE-REPORT] verdict=Accept`
and no `errorE20001`.

Family movement (`cargo test --no-fail-fast`, same tree before/after):

| Suite | Before | After |
|---|---|---|
| `e3_g3_f03_scope_lifecycle` | 5 failed | 0 failed (9 passed) |
| `e3_g6_f03_pattern_validity` | 3 failed | 0 failed (9 passed) |
| `g6_pattern_validation_gates` | 1 failed | 0 failed |
| `g8_iflet_gates` | 6 failed | 3 failed (6 passed) |
| `e3_g2_result_smoke` | 8 failed | 8 failed (all blocked by E30010, §4) |
| `e3_type_system_hardening` | 4 failed | 4 failed (unrelated, §4) |

## 4. What is still not done

The repair closes the binding-declaration hole. It does **not** make Option/Result a complete
feature on the shipping path; three separate defects remain, all of them the residual cause of
the cells listed above:

1. **AO-LEGACY-RESULT-CTOR-SIG-01** — `نجاح(x)` / `فشل(e)` are plain `CallExpression`s and no
   ownership signature is registered for them, so every Result-producing program is rejected with
   E30010 `توقيع الملكية مفقود للدالة 'نجاح'`. The arena path special-cases these constructors
   (`src/semantic_arena.rs`, G2/F01-2: arity 1, `Result(payload, Unknown)`). 13 of the remaining
   failures in `e3_g2`/`e3_g4`/`g8` are this one defect. Fixing it needs a decision between
   registering builtin constructor signatures and adding a first-class Result constructor node the
   way `SomeExpression` exists for `بعض`.
2. **AO-LEGACY-OPTIONAL-TYPE-SPLIT** — `بعض(5)` evaluates to `ShahinType::Optional(Number)`
   (displayed `اختياري[عدد]`) while the annotation `خيار<عدد>` resolves to a `Generic`/`Enum`
   whose display is `خيار<عدد>`; unification fails, so passing an Option literal into a
   `خيار<عدد>` parameter is rejected even though the program lowers and runs. This is a
   type-representation defect, not a pattern defect.
3. **`e3_type_system_hardening`** — the remaining 4 cells are `صحيح && خطأ` boolean
   short-circuit typing (3) and Result equality (1); neither touches pattern arms.

`golden_test` fails 2 cells with `normalized LoopExpression reached the legacy AST→MIR lowering`
on `mir/control_flow.sha`. That is a loop-lowering expectation owned by the loop workstream and
is unchanged by this repair (it fails identically with and without the `analyze_pattern` call).

Full-tree sweep after the repair: see §5.

## 5. Whole-tree verification

Sweep log: `.temp/srp68_sweep.log`. Recorded baseline before this slice (same moving tree,
20 targets): 3967 passed / 71 failed / 35 ignored.

After the repair, the same 20-target sweep, compiled and run while the tree was being edited
concurrently (measured 2026-11-04 19:00):

| | before | after | delta |
| --- | --- | --- | --- |
| passed | 3967 | **4013** | +46 |
| failed | 71 | **38** | −33 |
| ignored | 35 | 34 | −1 |

Breakdown, taken as the set difference of the two runs' failed lists (`.temp/sweep65_failed.txt`
vs `.temp/sweep68_failed.txt`, stored in `.temp/pb66_fixed.txt`): **35 cells fixed, 2 cells newly
red, 36 cells still red**. The failed-list difference is the authoritative attribution here,
because the two sweeps compiled different source trees.

Of the 35 fixed cells, **19 are pattern cells** and are closed by this repair:
`cross_return_option_narrow`, `g5_mixed_return_and_noreturn_accept`, `g5_noreturn_only_accept`,
`g5_result_from_narrowed_payload`, `g6_nested_pattern_keeps_arm_scope`,
`g6_valid_binding_narrows`, `g6_valid_variant_accept`, `narrowing_preserved_within_arm`,
`nested_match_scope`, `non_pattern_arms_untouched`, `p0c_option_some_arithmetic`,
`p0c_option_some_comparison`, `p0c_option_some_num_used_as_num`, `single_binding_lifecycle`,
`multiple_bindings_lifecycle`, `test_g6_valid_patterns_narrow_bindings`, `test_g8_1_optional_narrowing`,
`test_g8_6_nested_isolation`, `test_g8_7_shadowing`.
The other 16 (`arena_to_mir::tests::test_default_method_*` / `test_i6_2_5_*` / `test_i9_1_*` /
`test_i9_3_*` — 14 unit tests, `a1_04_mutual_recursion_*`, `gate_c_missing_return_no_backend_crash`,
`element_projection_move_is_still_rejected_at_the_transfer`) were closed by the concurrent
generics/monomorphization work, not by this slice.

`passed` moved +46, which the name-level arithmetic explains as 35 fixed − 2 newly red + 8 cells
from the new `tests/legacy_pattern_arm_bindings.rs` (all 8 green in the sweep, lines 8767-8779 of
the log) = 41. The residual +5 comes from the same concurrent edits and is not attributed to this
slice.

The 2 newly red cells are **not** pattern cells, and are not caused by this repair:

1. `e16_p16_annotated_param_mismatch_is_diagnosed` — asserts zero specializations for
   `مزيج(س: عدد، ص)` called with `("نص"، 2)`. The mismatch *is* diagnosed (the first assertion
   passes); the failing assertion is `count_specializations(...) == 0` against
   `["shahin_main", "مزيج__ad"]`. The fixture contains no `طابق` and no `اذا دع`, so
   `analyze_pattern` / `analyze_conditional_expression` are unreachable for it.
2. `gate_c_arity_overflow_no_backend_crash` (`tests/e1_or_adv.rs`) — asserts that
   `هوية(1, 2)` (generic call with more value arguments than parameters) produces no LLVM IR.
   Its first assertion (diagnostics exist) passes; it fails at the "LLVM IR must NOT be
   generated when MIR has errors" line. Again no pattern arm in the fixture.

Both sit in the GEN-SOUND-01 surface (invariants #2 call-type soundness, #10 invalid-call
barrier). Their source files were written between the baseline compile and this compile —
`src/mangling.rs` 18:11:04, `src/arena_to_mir.rs` 18:14:15, `src/semantic_arena.rs` 18:14:54 —
while this slice only touches `src/semantic/mod.rs` (18:31:59). `gate_c` is now tracked as its
own open defect: the arena records value-argument arity overflow in
`generic_function_value_arity` (`src/semantic_arena.rs:591-595`) but does not set
`generic_soundness_failed`, so `ArenaToMir::generate_mir` (barrier at `src/arena_to_mir.rs:1747`)
does not fire and the pipeline keeps lowering.
