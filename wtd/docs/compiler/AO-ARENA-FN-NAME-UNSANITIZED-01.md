# AO-ARENA-FN-NAME-UNSANITIZED-01 — Arena keys a plain callee by its raw Arabic MIR name while call sites use the sanitized symbol, blinding the gate's interprocedural release summaries (unsound Accept of a double-release)

**Defect ID:** AO-ARENA-FN-NAME-UNSANITIZED-01
**Filing date:** 2026-11-13
**Track:** #18 (W2 double-release verdict split) — Arena adoption blocker
**Severity:** Soundness gap (unsound Accept on a genuinely unsafe program; evidence completeness, not a runtime crash)
**Status:** FIX IMPLEMENTED + functionally verified; full chain re-measured green (G2/G3/suite/observable, §6); W2 verdict split CLOSED. Arena still NOT ratified (claim limits §5).
**Binary under measurement:** `target/debug/shahin.exe` sha256 `eec6725512b66de8166c32c679359f9fc31739ffe4edbd3069c2e80f86e2211d`

---

## 0. ملخص تنفيذي (عربي)

المسار الافتراضي (Legacy) يرفض برنامج التحرير المزدوج `tests/gate_reject_double_release.sha` رفضاً صحيحاً (`OGA-DBLFREE Failed`، خروج 1). مسار Arena كان **يقبله قبولاً غير سليم** (`Satisfied`، خروج 0) مع سطر «موقع واحد خارج نطاق الأدلة المرساة، يُبلّغ ولا يُحكم: unknown-callee:1».

السبب الجذري **مقاس وليس تخمينياً**: في lowering الدالة العادية في Arena (`arena_to_mir.rs::lower_function`) كان اسم الدالة في MIR يُترك **خاماً** بالعربية (`ك`)، بينما كل مواقع الاستدعاء تُعقّم الاسم إلى `w_x643` (عبر `NameSanitizer::sanitize`). فصار MIR غير متسق داخلياً: التعريف `ك` والاستدعاء `w_x643`. بوابة الملكية تبني ملخصات التحرير بين-الإجرائية بمفتاح `func.name` (`ownership_gate.rs:5490`) وتبحث عنها برمز الاستدعاء (`:5413`)؛ فلا يتطابق المفتاح → يسقط الاستدعاء في فرع «مجهول» (`:5457`) → لا يُنشر أثر تحرير المُستدعى إلى متغير المستدعي → قبول غير سليم.

لماذا لم يظهر العيب وقت التشغيل؟ لأن مولّد الشفرة يعقّم الاسم مرة أخرى (`mir_to_ir::sanitize_name`): `ك`→`w_x643` و`w_x643` تبقى `w_x643`، فيتطابق الطرفان في LLVM IR ويعمل التنفيذي. العيب موجود **فقط على مستوى MIR** — وهو بالضبط ما تستهلكه البوابة. أي أنه فجوة «اكتمال أدلة» لا فجوة تشغيل.

الإصلاح: تعقيم اسم التعريف في `lower_function` ليطابق مواقع الاستدعاء وLegacy (سطر واحد + تعليق). هذا **لا يُضعف أي قاعدة ملكية**؛ بل يُكمل الأدلة كي ترى آلة البوابة الحالية المُستدعى فتحكم بالرفض الصحيح. بعد الإصلاح: المساران يرفضان بأدلة متطابقة بايت-ببايت (4 مواقع مفحوصة، 0 فجوات، U1+R1).

---

## 1. Witness and measured verdict split (BEFORE fix)

Fixture `tests/gate_reject_double_release.sha` (363 bytes):

```shahin
// Probe: a callee releases a by-value parameter; the caller then reads it.
دالة ك(س: نص) { تحرير(س); }
دالة الرئيسية() {
    متغير أ = "س";
    ك(أ);
    اطبع(أ);
}
```

The program is genuinely unsafe: `ك` frees its by-value string parameter `س` (a shallow copy of the caller's `أ`), then the caller reads `أ` (`اطبع`) and drops it at scope exit — use-after-release + double-release.

| Route | Verdict | Exit | OGA-DBLFREE | Sites | Evidence gap |
| --- | --- | --- | --- | --- | --- |
| Legacy (default) | **Reject** | 1 | Failed (U1@block1 + R1@block2) | 4 checked | 0 |
| Arena (`--arena`) | **Accept** (unsound) | 0 | Satisfied | 3 verified | `unknown-callee:1` (reported, not judged) |

MIR dumps (`.temp/regress/w2_18/legacy.mir`, `arena.mir`, captured pre-fix):

- Legacy callee `name: Some("w_x643")`; caller calls `String("w_x643")` → **consistent**.
- Arena callee `name: Some("ك")` (raw); caller calls `String("w_x643")` → **inconsistent**.
- Both callers otherwise identical: `أ` shallow-copied (`Copy`, no `Move`), `شahin_free` in callee block0, print in caller block1, `Drop(local0)` in caller block2.

---

## 2. Root cause (measured, code-level)

1. `arena_to_mir.rs::lower_function` set `func_name = self.sym_str(name)` (the **raw** symbol) and, for non-main functions, assigned `mir.name = Some(func_name)` unsanitized.
2. Every Arena call site sanitizes: `lower_call` → `NameSanitizer::sanitize(&raw_func_name)` (`arena_to_mir.rs:8054`, also :7871/:7958), producing `w_x643`.
3. The gate builds interprocedural release summaries keyed by the raw MIR name:
   - `compute_release_summaries` (`ownership_gate.rs:5486`): `summaries.entry(name.clone())` where `name = func.name` (:5490-5491).
   - Call-site application (:5413): `if let Some(summary) = summaries.get(sym)` where `sym` is the call symbol.
   - On miss, the `else` branch (:5442) records `DBLFREE_UNANCHORED_UNKNOWN_CALLEE` (:342, :5457) — "reported, not judged".
4. Therefore the Arena callee's summary was keyed `"ك"` but looked up as `"w_x643"` → miss → the callee's `shahin_free(س)` was never propagated to the caller's `أ` → no U1/R1 evidence → unsound Accept.

**Why legacy is correct:** `ast_to_mir.rs` sanitizes the definition name too (e.g. :961), so legacy MIR is internally consistent and the summary matches.

**Why codegen hid it:** `mir_to_ir::sanitize_name` (:269-278) skips re-sanitization for names already starting `w_`/`shahin_`/`print_`/`read_`, else sanitizes. So Arena's raw `"ك"` definition → `w_x643` at IR, and the `"w_x643"` call → unchanged. Both converge at codegen; the executable links and runs. The inconsistency lives only in the MIR the gate consumes.

**Scope of the defect:** only the plain user-function definition path (`lower_function`). Generic instances (`mangle_name` → `mangling.rs:154` sanitizes), methods (`lower_method` :4700 sanitizes), and the entry (`shahin_main`) were already consistent. Closures use a self-consistent ASCII `closure_N` scheme (definition and call both raw), so they are not this defect.

---

## 3. Fix (producer-side, minimal, no rule weakened)

`src/arena_to_mir.rs::lower_function` — sanitize the non-main MIR name to match call sites and legacy:

```rust
let ir_name = if is_main {
    "shahin_main".to_string()
} else {
    // AO-ARENA-FN-NAME-UNSANITIZED-01: ... (consistency with call sites + legacy)
    crate::name_sanitizer::NameSanitizer::sanitize(&func_name)
};
mir.name = Some(ir_name);
```

`func_name` stays raw for the semantic lookups above it (`fn_return_types`, `is_main`). This is a **name-consistency / evidence-completeness** repair, not an ownership-rule change: the gate's existing summary machinery now sees the callee and judges the release. The correct verdict (Reject) is reached by the *unchanged* gate logic.

### Tests restated (defect pins → corrected contract, NOT weakened)

Lib (2):

- `arena_to_mir::tests::test_arena_to_mir_empty_function`: `Some("foo")` → `Some("w_foo")` (the sanitized symbol; legacy-aligned).
- `arena_to_mir::tests::split_borrow_deref_lowers_to_a_real_dereference` (B3): function lookup `Some("اختبار_الاقتراض_المقسم")` → `Some(sani("اختبار_الاقتراض_المقسم"))`. The test's purpose (real `Rvalue::Dereference` lowering) is untouched.

Integration (6 tests across 5 files) — each pinned Arena's **raw plain-name emission** (the defect) via a `normalize_name(n) == "<arabic>"` / `contains("<arabic>")` check. `normalize_name` only folds Arabic letters; it does not decode the sanitized `w_x…` symbol, so the fix surfaced these pins. Each was restated to the corrected sanitized-symbol contract while **every intent-bearing assertion was left untouched**. Verified: all 6 pass; the 3 other reds in those targets (`e16_11`, `e16_p14`, `mfc_a4_08`) are pre-existing members of the 17-name baseline, not caused by this fix.

- `e16_monomorphization_authority::e16_p13_annotated_functions_keep_plain_emission`: plain-name check → `n == &plain_symbol("جمع")` (new helper = `NameSanitizer::sanitize(&normalize_name(raw))`, mirroring lexer-fold → lower_function-sanitize). **`count_specializations(...,"جمع")==0` unchanged** — still proves no monomorphization instance (specialization mangling uses the raw folded base + `__`, a separate path untouched by this fix, proven by `e16_01/02/03` staying green).
- `e17_type_inference_authority::e17_08_annotated_functions_keep_legacy_emission`: plain-name check → `plain_symbol("جمع")`. **`cache_keys.is_empty()` unchanged** — still proves no inference/instantiation machinery.
- `mfc_a4_array_literal_substitution::a4_03_v4_non_generic_list_return_still_lowers` and `a4_04_v5_non_generic_array_int_return_still_lowers`: plain-name checks → `plain_symbol("ثابتة")` / `plain_symbol("مصفوفة_عدد")`. **`!iced` and `!has_e20018` unchanged** — still prove the non-generic returns lower cleanly.
- `arabic_fold_roundtrip::declaration_and_reference_with_different_spellings_still_resolve`: `contains("مكتبه")` → `n == &NameSanitizer::sanitize("مكتبه")`. Resolution is still proven by `to_mir`'s `errors.is_empty()` and the untouched `variant_spelling_is_pipeline_equivalent_to_canonical` (fold equivalence holds: `sanitize(fold("مكتبة")) == sanitize("مكتبه")`).
- `sh_unification_01_parity_v2::parity_v2_mir_observation_captures_semantic_shape_without_claiming_equivalence`: the **function-spelling axis** `assert_ne!(legacy_shape[0].function, arena_shape[0].function)` pinned the defect itself (Arena raw vs Legacy sanitized). Restated to `assert_eq!` (both now emit the same sanitized symbol) via deliberate contract review — exactly the precedent of the alias-defect pin restated earlier in this same file. **INV-14 honored: the full-shape `assert_ne!(legacy_shape, arena_shape)` is PRESERVED** and still passes (the instruction axis genuinely differs: Legacy `StorageDead×4` vs Arena none), as are both `instruction_kinds` `assert_eq!` pins. The test still "captures semantic shape without claiming equivalence". Test name kept for red-name ledger parity.

### Tests added

- `arena_to_mir::tests::arena_fn_name_matches_call_symbol_for_arabic_callee` (producer pin): lowers the W2 program, asserts the callee MIR name == `sanitize("ك")` == `w_x643`, no raw non-ASCII definition name survives, and the entry's call symbol resolves to a defined MIR name (definition/call consistency).
- `tests/ownership_gate_e2e_halt.rs::reject_double_release_halts_at_gate_arena` (driver pin): Arena route on the W2 fixture must exit 1, `verdict=Reject`, `[OWNERSHIP GATE] REJECT`, `OGA-DBLFREE Failed`, U1+R1, **no** `unknown-callee`/`reported, not judged`, and `4 ... site(s) checked, 0 evidence gap(s)` — matching legacy.

---

## 4. Functional verification (AFTER fix, measured)

Both routes on `tests/gate_reject_double_release.sha`, `--stop-after mir --dump-gate-report`, from repo root:

| Route | Verdict | Exit | OGA-DBLFREE | Sites | Gaps | Diagnostics |
| --- | --- | --- | --- | --- | --- | --- |
| Legacy | Reject | 1 | Failed | 4 | 0 | U1@shahin_main b1s0 + R1@b2s0 |
| Arena | **Reject** | 1 | Failed | 4 | 0 | U1@shahin_main b1s0 + R1@b2s0 |

The Arena gate report is now byte-identical to legacy's evidence; `unknown-callee` count = 0. Fixed Arena MIR (`.temp/regress/w2_18/arena_fixed.mir`): callee `name: Some("w_x643")` (line 6) == call symbol `"w_x643"` (line 135).

- Lib suite: **2055 passed / 0 failed / 7 ignored** (baseline 2054 + 1 new producer test; the two restated tests pass).
- `ownership_gate_e2e_halt`: **6 passed / 0 failed** (was 5; +1 Arena driver test).

---

## 5. Claim limits

- This closes the W2 *verdict split* by restoring evidence completeness. It is **not** a claim that Arena ownership coverage is complete (owner: «صفر أخطاء ملكية» ≠ «اكتمال تغطية الملكية»).
- The fix makes Arena reach the same sound Reject as legacy on this witness; it does not certify Arena as a ratified single authority.
- No ownership rule was weakened, no diagnostic silenced, no test assertion relaxed (INV-14 preserved; the two restatements move defect pins to the corrected, legacy-aligned contract).

---

## 6. Full chain re-measurement (fresh freeze, post-fix)

Measurement root: `.temp/regress/w2_18_fix/` (harness re-pathed from the proven `mircfg20/postfix`). Fresh freeze: shipping `eec67255…`, parity_compare `3efefb42…`, manifest sources reflect the fix. No src edits during sweeps; no concurrent cargo jobs.

| Stage | Baseline | Result | Status |
| --- | --- | --- | --- |
| G2 semantic parity (ownership NOT RUN) | 137 AGREE / 9 SAME_VERDICT_DIFF_SET, byte-identical | **137 / 9, byte-identical, changed_rows=[]** | MEASURED |
| G3 runtime parity (146, 13 windows) | 145 MATCH / 1 MISMATCH, byte-identical | **145 / 1 (combined.sha), byte-identical, changed_rows=[]** | MEASURED |
| Full suite (258 integration targets) | 17 red names == baseline | **258 targets / 4417 passed cells / 17 red names set-identical to baseline (added=[], removed=[]) / 43 ignored; source drift=0; binary==frozen** | MEASURED |
| Observable contract (146, legacy↔arena) | 16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED | **16 / 107 / 23 byte-identical (histogram UNCHANGED); 0 gate-verdict changes; legacy observable byte-identical; 5 section-transitions classified (§6.2)** | MEASURED |
| Gate coverage corpus (#119) | per #119 matrix | gate detector targets green in suite (`ownership_gate_e2e_halt` 6/6); 0 gate-verdict changes in 146-corpus (§6.1); fix touches no gate logic | PRESERVED (via suite) |

G2 is byte-identical because the name change is a MIR-lowering detail downstream of the semantic verdict. G3 is **measured byte-identical** (145/1, `changed_rows=[]`): codegen already converged the names (`mir_to_ir::sanitize_name`), so the fix has zero runtime effect on the 146-program corpus — the defect was purely a MIR-level evidence gap. Any further delta will be reported row-by-row.

### 6.1 Observable comparison vs the immediate pre-#18 state (postfix) — MEASURED

`compare_vs_postfix.py` + `identify6.py` on the 146-program corpus, frozen `parity_compare.exe` (`3efefb42…`), post-fix shipping `eec67255…` vs `mircfg20/postfix` (immediate pre-#18). 246 observable pairs compared (123 legacy + 123 arena; 23 programs NOT-OBSERVED per route = unavailable evidence, not parity).

- **`gate_verdict_changes = 0`** across all 246 pairs (both routes). The fix changes **no safety verdict** anywhere in the corpus.
- **240 MATCH / 6 CONTRACT-DIFF.** All 6 changed pairs are **arena-route only** (legacy route: zero drift, as expected — the fix touches only `arena_to_mir.rs`). Every change is attributable:

| Program (arena) | Divergence sections | Attribution |
| --- | --- | --- |
| `math.sha` | function-set | name axis: `جمع,ضرب` → `w_x62cx645x639,w_x636x631x628` |
| `span.sha` | function-set | name axis (4 fns raw→sanitized) |
| `lexer_state.sha` | function-set | name axis (5 fns) |
| `شبكة.sha` | function-set | name axis (`ip_من_بتات,ip_نص` → `w_ip_…`) |
| `diagnostic.sha` | function-set + gate-diagnostics | name axis; the single `OGA-DROP-MISSING-DROP` diagnostic is **identical** (local 5, type id 7, AC-DROP-I-5/OAD-D-5b) — only the referenced function symbol is sanitized |
| `combined.sha` | function-set + gate-stats + gate-obligations | name axis **plus a genuine evidence-completeness improvement** (below) |

**`combined.sha` evidence-gap closure (the #18 defect repaired inside the corpus):** the arena `OGA-DBLFREE` gate-stats moved from `dblfree_sites_checked=473, dblfree_unanchored=1, dblfree_unanchored_reasons=unknown-callee:1` (pre-#18) to `dblfree_sites_checked=474, dblfree_unanchored=0, reasons=<empty>` (post-#18). The callee release that the raw-name mismatch silently dropped as `unknown-callee` ("reported, not judged") is now **anchored and verified**. The obligation stays `Satisfied` (reason text `473→474 sites verified`); the verdict is unchanged. This is exactly the owner's "Complete Evidence" goal: one fewer unanchored site, zero verdict change. It also confirms the defect was **not** confined to the W2 witness — it was live in `combined.sha`, masked because the unanchored site was reported rather than judged.

**Instrument note:** the prior capture's `function_statuses = {ENCODING-ERROR: 298}` was a mislabeled `FileNotFoundError` — `corpus_capture.py:93` calls `investigate.run` which needs `probe.exe`, absent from the re-pathed freeze. The observable `.json`/`.mir` artifacts themselves were captured correctly by the shipping CLI; only the MirCfg probe cross-check failed. `probe.exe` (`7525c66a…`, identical to the postfix instrument) has been restored and the corpus re-captured cleanly (see §6.2).

### 6.2 Clean re-capture + legacy↔arena parity classification — MEASURED

**Clean re-capture (probe.exe present).** `observable_chain.sh` re-captured the 146-program corpus fresh with `probe.exe` (`7525c66a…`) present, after preserving the prior probe-missing capture as `corpus_probe_missing_backup`. `corpus_capture2.log`: both routes OBSERVED 123 / NOT-OBSERVED 23; 298 functions; `function_statuses = {MATCH: 278, ENCODING-ERROR: 20}`; `reference_idom_inversion_functions = 18`; `nonzero_entry_functions = 0`; `diff_axes = {}`. The 20 ENCODING-ERROR are the known raw-only encoding-gap family, independently validated by the MirCfg probe: `raw_only_statuses = {MATCH: 20}` (20/20). This replaces the prior mislabeled `{ENCODING-ERROR: 298}` (a `FileNotFoundError` from the absent probe, §6.1 instrument note) — the observable artifacts were always captured correctly by the shipping CLI; only the probe cross-check had failed.

**Legacy↔arena histogram UNCHANGED — pre-registered hypothesis refuted.** `compare_shipping.py` (frozen `parity_compare.exe` `3efefb42…`) on the fresh corpus: `{MATCH: 16, CONTRACT-DIFF: 107, NOT-OBSERVED: 23}` — byte-identical to the pre-#18 `mircfg20/postrepair` baseline. The line-39 baseline assert **passed unchanged**; no restatement, no weakening. The expectation that name-alignment would move the legacy↔arena histogram is **refuted by measurement**: every program that was CONTRACT-DIFF before remains CONTRACT-DIFF after, because the divergence is driven by sections other than (or in addition to) the function-name axis.

**Transition matrix (`classify_observable_shift.py`, read-only, frozen binary).** 5 programs show a legacy↔arena divergence-*section* transition; **all 5 are `CONTRACT-DIFF → CONTRACT-DIFF`** (no outcome change):

| Program | Pre-#18 sections | Post-#18 sections |
| --- | --- | --- |
| `combined.sha` | gate-stats, gate-obligations, gate-diagnostics, function-set, fn:shahin_main:contract | gate-stats, gate-obligations, gate-diagnostics, **20× fn:w_…:contract**, fn:shahin_main:contract |
| `lexer_state.sha` | gate-stats, gate-obligations, function-set | gate-stats, gate-obligations, **5× fn:w_…:contract** |
| `math.sha` | function-set | **fn:w_x62cx645x639:contract (جمع), fn:w_x636x631x628:contract (ضرب)** |
| `span.sha` | gate-stats, gate-obligations, function-set | gate-stats, gate-obligations, **4× fn:w_…:contract** |
| `شبكة.sha` | gate-stats, gate-obligations, function-set | gate-stats, gate-obligations, **2× fn:w_ip_…:contract** |

**Mechanism (name-convergence reveals previously-masked evidence).** Before #18 the arena raw-Arabic definition names never matched the legacy sanitized names, so the `function-set` section diverged and the per-function encoding/contract comparison was **skipped**. After #18 the names align, `function-set` converges, and the per-function comparison **runs** — revealing `fn:<sanitized>:contract` divergences that pre-existed but were masked by the name mismatch. This is **more** evidence (the owner's "Complete Evidence" goal), not a regression: the fix unmasked real legacy↔arena encoding differences; it did not create them, change any verdict, or weaken any rule.

**`diagnostic.sha` (the 6th arena-artifact change, NOT a transition).** Its arena observable changed pre/post (§6.1: function-set + the function symbol referenced in gate-diagnostics), but its legacy↔arena divergence section-set is **stable** — `gate-stats, gate-obligations, gate-diagnostics, function-set` both pre and post (measured directly with the frozen comparator). Its `function-set` divergence persists after names align, i.e. it is a genuine residual legacy↔arena structural difference, not a naming artifact. Hence 6 arena-artifact changes (§6.1) vs 5 legacy↔arena section transitions.

**Binding regression invariants — all held, never relaxed:**

- `into_verdict_split = []` — no program transitioned INTO VERDICT-SPLIT (no safety-verdict regression).
- `legacy_route_observable_drift = []` — the legacy observable is byte-identical pre/post (confirms the fix is arena-only).
- NOT-OBSERVED availability stable: 23 == 23 (pre-gate failures unchanged; NOT-OBSERVED = unavailable evidence, not parity).
- `gate_verdict_changes = 0` across all 246 pairs (§6.1).

**Old-vs-new per-route (both comparisons agree).** `compare_shipping.py` (vs `postrepair`) and `compare_vs_postfix.py` (vs `postfix`) each report 246 pairs: **240 MATCH / 6 CONTRACT-DIFF**, all 6 arena-route only, zero legacy drift, zero availability drift, zero gate-verdict changes. `source_manifest_unchanged = true`. The full suite (§6 table) is green on the same frozen binary (`eec67255…`) with the 17-red baseline set-identical. **Net: the #18 fix changes no safety verdict, no runtime behavior, and no legacy observable anywhere in the 146-program corpus; it restores MIR name-consistency, closes the W2 unsound Accept (§4), and unmasked previously-hidden per-function evidence in 5 programs.**

---

## 7. References

- `src/arena_to_mir.rs::lower_function` (fix), `lower_call` (:8054 sanitization).
- `src/ownership_gate.rs`: `compute_release_summaries` (:5486), call-site summary (:5413), unknown-callee (:342/:5457).
- `src/mir_to_ir.rs::sanitize_name` (:269) — why codegen hid the defect.
- `src/name_sanitizer.rs` — `ك` → `w_x643`.
- Witnesses: `.temp/regress/w2_18/{legacy,arena}.mir` (pre-fix), `arena_fixed.mir` (post-fix), `{legacy,arena}_after.{out,err}`.
- Owner discipline: Stage-0 review 2026-11-12 (Correct + Complete Evidence + Deterministic + Single Authority; no weakening; measured deltas).