# AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01 — Arena never loads or lowers imported-module functions, so part of the program never enters the analysis/ownership path (#19, ast.sha)

**Defect ID:** AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01
**Filing date:** 2026-11-13
**Track:** #19 (ast.sha lowering completeness) — Arena adoption blocker (independent of #18/#22, never merged into Option B)
**Severity:** Evidence-completeness gap (imported functions silently absent from Arena MIR/analysis/ownership; not a runtime crash)
**Status:** CLOSED for the named imported-function omission and imported-source-position loss (2026-11-13); final verification complete, with the original exact-availability failure explicitly adjudicated as ONE evidence gain (§5.1), not relabelled green. A=L=4, 7 import pins green, G2/G3 baseline-identical; full suite 4424 passed / 17 unchanged known reds / 43 ignored; position-only Observable delta 247/247 MATCH. Arena still NOT ratified; no claim of globally complete ownership coverage (§3).
**Final verified binary:** `target/debug/shahin.exe` sha256 `96e674210ee684a718296f74c90f57f8d576b83609c758d8b6c6afd887e8c3b3`; initial loading repair `8d809e9c650ed61749f18a2b4c674b0d260428a781a623982006ee5a788fb88d`; pre-fix baseline `eec6725512b66de8166c32c679359f9fc31739ffe4edbd3069c2e80f86e2211d` (post-#18, frozen).

---

## 0. ملخص تنفيذي (عربي)

الشاهد `compiler/ast.sha` يستورد `compiler/span` (التي تعرّف 4 دوال: `نطاق_جديد، نطاق_وهمي، دمج_النطاقات، نطاق_إلى_نص`). **مقاس على الثنائي الحالي بعد #18:**

| المسار | دوال MIR | الحكم |
| --- | --- | --- |
| Legacy | **4** (دوال الوحدة المستوردة، بلا entry) | Accept |
| Arena | **1** (`shahin_main` فارغ فقط) | Accept |

أي أن Arena **تُسقط دوال الوحدة المستوردة الأربع بالكامل** — جزء من البرنامج **لا يدخل أصلاً** مسار التحليل والملكية. هذا مانع اعتماد حتى إثبات اكتمال lowering (ليس شكلياً): هدف المالك **Complete Evidence** يقتضي أن تدخل الدوال المستوردة التحليلَ والملكيةَ على Arena كما على Legacy.

**السبب الجذري (مقاس، على مستوى الشفرة):** خط أنابيب Arena **لا يحمّل الوحدات المستوردة إطلاقاً**:
- `convert_program_with_resolver` (`src/convert.rs:35`) يحوّل جمل البرنامج الرئيسي فقط؛ الاستيراد يصبح عقدة `Node::ImportStatement` دون قراءة/تحليل/تحويل الوحدة.
- `SemanticArena::visit_import_statement` (`src/semantic_arena.rs:11716`) **يتحقق فقط من وجود الملف** (لحكم `AO-ARENA-IMPORT-NOTFOUND-01`) ولا يقرأ/يحلل/يخزّن الوحدة.
- `ArenaToMir::generate_mir` (`src/arena_to_mir.rs:2081`) يتكرر على `statements` الجذر فقط ⇒ لا دوال مستوردة تُنزَل.

بالمقابل، Legacy **يحمّلها ويُنزلها**: `SemanticAnalyzer::analyze_import_statement` (`src/semantic/mod.rs:4366`) يقرأ ويحلل الوحدة ويخزنها في `imported_programs`؛ ثم `main.rs:2553-2583` يجمعها في `all_programs` (المستورد أولاً) ويمررها إلى `generate_mir_from_program`. **الفرق ليس في تعقيم الأسماء (#18) بل في غياب مسار تحميل/تنزيل الاستيراد في Arena.**

**فرق ثانوي مقاس:** Arena تُركّب `shahin_main` فارغاً لبرنامج بلا `رئيسية` وبلا جمل تنفيذية عليا؛ Legacy لا يُركّب entry لـast.sha. يُقاس أثره على تكافؤ function-set بعد إصلاح #19 ويُعالج إن كان فجوة تكافؤ حقيقية (لا يُخلط مع السبب الجذري الأساسي).

---

## 1. Witness and measured gap (current binary, post-#18)

Reproduced with the frozen shipping CLI from repo root (import `compiler/span` resolves):

```
shahin.exe        --dump-observable ast.L.json --dump-after ast.L.mir --stop-after mir compiler/ast.sha
shahin.exe --arena --dump-observable ast.A.json --dump-after ast.A.mir --stop-after mir compiler/ast.sha
```

Artifacts: `.temp/regress/w2_19_ast/ast.{L,A}.{json,mir,out,err}`.

- `ast.L.mir`: `; functions: 4` — `w_x646x637x627x642_x62cx62fx64ax62f` (نطاق_جديد), `…_x648x647x645x64a` (نطاق_وهمي), `w_x62fx645x62c_…` (دمج_النطاقات), `…_x627x644x64a_x646x635` (نطاق_إلى_نص). No `shahin_main`.
- `ast.A.mir`: `; functions: 1` — `shahin_main` only. The 4 imported functions are absent.
- Both routes `gate_verdict=Accept`; the gap is **lowering completeness**, not a verdict split (the imported functions are simply never analyzed on Arena).

The original Stage-0 instrument capture agrees: `.temp/regress/instrument_upgrade/parity_driver/inspect/ast.{L,A}.json` (L=4, A=1). #18 (name sanitization) did **not** change this — re-measured identical on `eec67255…`.

## 2. Root cause (measured, code-level)

| Step | Legacy | Arena |
| --- | --- | --- |
| Import resolution | `analyze_import_statement` resolves via shared `import_paths` | `visit_import_statement` resolves via shared `import_paths` (existence only) |
| Load imported module | reads + parses + analyzes with sub-analyzer (stdlib prepended) → `imported_programs` | **none** — file never read/parsed |
| Expose for lowering | `main.rs` merges `imported_programs` into `all_programs` (imported first) | **none** — root statements only |
| Lower | `generate_mir_from_program(&all_programs[..])` lowers imported + main | `generate_mir(&arena,&sema,root)` sweeps root statements only |

Consequence: on Arena the imported module's functions never become `MirFunction`s, never get ownership signatures, and never enter the gate's analysis. A program that imports a module is only partially analyzed — the exact "zero errors ≠ coverage completeness" trap the owner forbids.

**Scope:** only the import-loading/lowering path. Plain in-unit functions already lower on Arena (proven by #18 and the 146-corpus). Generic instances/methods/closures are unaffected. This is a **missing completeness path**, not a regression and not a name-identity issue.

## 3. Claim limits

- Closing #19 means **Arena lowers the same imported-module functions as legacy and they enter analysis/ownership** — measured, not assumed.
- It is **not** Arena ratification, **not** a claim of complete ownership coverage («صفر أخطاء ملكية» ≠ «اكتمال تغطية الملكية»), and **not** Option B (#21). #22 (Arena lvalue) stays independent.
- No ownership rule may be weakened, no diagnostic silenced, no assertion relaxed (INV-14). CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains.

## 4. Fix design (pre-registered, before implementation)

**Goal:** mirror legacy's proven mechanism with the smallest correct Arena-side change, reusing the **one shared import resolver** (`import_paths`, D-4 single authority) and the same parse service.

**Chosen approach — load + lower imported modules on the Arena route:**
1. Add an Arena import-loading step that, for each resolvable `ImportStatement`, reads + parses the imported module (stdlib header prepended, exactly as legacy `analyze_import_statement`), recursively (cycle-guarded by a visited-path set, dedup by canonical path), and converts its top-level declarations into the arena.
2. Expose the imported declarations to `SemanticArena.analyze` and `ArenaToMir.generate_mir` so the imported functions are registered, analyzed (ownership signatures), and lowered — imported **first**, mirroring legacy's `all_programs` ordering so signatures precede main-program calls.
3. Reuse `import_paths::resolve_import_path_from` with the file-relative `import_base` (D-5/#85) so resolution is identical on both routes and independent of cwd.
4. Keep the unresolvable-import fail-closed verdict (`AO-ARENA-IMPORT-NOTFOUND-01`) unchanged.

**Design decision to verify during implementation (no speculative choice):** whether to (a) append imported statement-ids to the root `Program` (minimal, no `generate_mir` signature change) or (b) carry separate imported roots swept alongside the root (faithful to legacy's separate `imported_programs` scopes). The corpus measurement (§5) decides: if (a) introduces any scope/parity regression on the 146 corpus, fall back to (b). **Correctness over speed** — no approach is accepted that weakens ownership or moves a verdict.

**Secondary (entry synthesis):** after the imported functions lower, re-measure the function-set. If Arena still synthesizes an empty `shahin_main` where legacy emits none, align the entry-synthesis condition (only synthesize when there are top-level executable statements / an explicit entry), measured — do not assume.

**Tests (pins, not weakened):**
- Producer pin: Arena lowers `compiler/ast.sha` to the **same 4 imported function symbols** as legacy (set-equal), each with a real body; no silent drop.
- Driver pin: shipped `--arena` on ast.sha emits the 4 imported functions in `--dump-observable`, matching legacy's function-set.
- Regression: the unresolvable-import cells (`sh_uni01_import_parity`) stay green; no existing assertion relaxed.

## 4.1 Implementation results (measured 2026-11-13)

**Design (a) chosen and verified** — inline each imported module's OWN non-import declarations into the arena root (imported first, dependency order), keeping the main program's `ImportStatement` nodes for the fail-closed notfound verdict. No scope/parity regression appeared on the witness or G2, so no fallback to (b) was needed.

New module `src/arena_imports.rs` (`expand_program_imports` / `load_recursive`), registered in `src/lib.rs` and re-exported in `src/main.rs`; called before `convert_program_with_resolver`. Loading errors are injected into `sema.diagnostics` as a hard barrier. `Node::ImportStatement` added to the Phase-4 entry-synthesis exclusion list (`src/arena_to_mir.rs`) so an import alone never synthesises a spurious `shahin_main`.

**Two corrections found by measurement (not speculative):**
1. The bin re-export `pub use shahin::arena_imports;` was missing in `src/main.rs` (the bin is a separate crate from the lib); the first build failed `E0433` and the tested binary was stale. Added; rebuild clean.
2. The first draft prepended the stdlib header to each imported module before parsing (mirroring legacy's isolated sub-analyzer). On the inline path this leaked the **entire stdlib prelude** into the arena root — measured: stdlib structs/functions appeared and 5 spurious `Calling an extern function requires an explicit unsafe block` diagnostics fired. Removed: the inline path parses each module's OWN source only; the stdlib prelude already lives once in the main arena program (`combined_source`), so imported functions resolve against it during `SemanticArena.analyze`. This is the `AO-IMPORT-AUTHORITY-SCOPE-01` boundary (the file's own declarations).

**Witness re-measured (post-fix binary `8d809e9c…`):**

| Route | MIR functions | Function-name set | gate_verdict | diags |
| --- | --- | --- | --- | --- |
| Legacy | 4 | {نطاق_جديد، نطاق_وهمي، دمج_النطاقات، نطاق_إلى_نص} (sanitized `w_…`) | Accept | [] |
| Arena | **4** | **identical set** (byte-equal names) | Accept | [] |

No spurious `shahin_main`. Artifacts: `.temp/regress/w2_19_ast_fix/ast.{L,A}.{json,mir,out,err}`. Arena `gate_stats` carries richer ownership evidence than legacy on the same functions (`uam_checked=2`, `moves_classified=2`, `dblfree_sites_checked=11` vs legacy `0/0/9`) — the Arena engine classifies more, an evidence-completeness characteristic, not a verdict change.

**Historical measured divergence — legacy nested-import lowering gap:** on a transitive import chain (main→a→b), Arena lowered the full closure {b_fn, a_fn, main_fn}=3 while legacy lowered only {a_fn, main_fn}=2. This was an independent Legacy lowering defect, not part of the original Arena repair. It was subsequently closed without weakening Arena; see §5.2.

**Regression pins (`tests/ao_arena_import_lowering.rs`, 5 cells, all green):**
- `ao19_01` both shipped routes lower the identical imported function-name set (count 2), no spurious entry.
- `ao19_02` declarations-only main (the ast.sha shape): imported function lowered, no `shahin_main` from an import alone.
- `ao19_03` originally pinned Arena transitive (3) vs legacy direct-only (2); the follow-up now requires parity on both routes (§5.2).
- `ao19_04` originally pinned producer-side diamond deduplication; the follow-up also verifies both shipped routes lower the shared module once (§5.2).
- `ao19_05` producer: a genuine cycle is a fail-closed `استيراد دائري` loading error.

**G2 semantic parity (ownership RUN):** 137 AGREE / 9 SAME_VERDICT_DIFF_SET, 0 UNPARSED, 0 VERDICT_SPLIT — **byte-identical to the post-#18 baseline** (`check_g2.py`: `baseline_byte_identical=true`, `changed_rows=[]`). The fix changes no semantic verdict bucket.

## 4.2 Full-suite result and the M5 baseline restatement (measured 2026-11-13)

**Full suite (259 targets = 258 + the new `ao_arena_import_lowering`):** 4421 passed cells / 43 ignored / source drift = 0 / binary == frozen. Red names = 18 = the 17-baseline **plus one** new red: `m5_diagnostic_surface_baseline::arena_analysis_rows_are_fewer_and_uncoded_where_legacy_codes_them`. `added_red=[that one]`, `removed_red=[]`. The other 17 red are set-identical to the baseline (the known open defects, unchanged).

**The one new red is a measured-baseline pin, restated — not a regression (INV-14 preserved).** The M5 count-axis cell pinned the PRE-#19 arena analysis surface for the two import-programs. Loading imported modules legitimately moves that surface, in the direction of correctness:

| Program | Arena analysis rows (pre → post #19) | Legacy rows | Mechanism |
| --- | --- | --- | --- |
| ast_printer | 5 → **28** | 33 (unchanged) | imported functions now enter analysis → real per-use-site diagnostics revealed (Complete Evidence); 28 < 33 still holds |
| lexer | 111 → **0** | 245 (unchanged) | pre-#19 the unloaded import produced 111 SPURIOUS undefined-symbol bullets (مفرده ×85، تقدم_الحاله ×26); loading it resolves the symbols → analysis succeeds `diags=0`, verdict=accept, 20 MIR functions → empty error surface. False evidence removed, not a regression |

The cell was restated to the new measured values **with its intent preserved** (arena bullets stay uncoded and remain fewer than legacy's coded rows; the `a.len() < l.len()` count axis is now an explicit assertion). The other four M5 cells (uncoded surface, real legacy positions, family subsets) passed unchanged on the new binary. `tests/m5_diagnostic_surface_baseline.rs` re-run: **5 passed / 0 failed**. `docs/compiler/M5-DIAGNOSTIC-DIFF.md` §2 carries the restatement note; the historical table is labelled pre-#19. The focused rerun removes this added failure; the SECOND FULL SUITE has now verified **259 targets / 4422 passed / 43 ignored / 17 red names set-identical to baseline (added=[], removed=[]) / source_changes=[]** on `8d809e9c…`. The first run is preserved in `suite_take1/`. This result predates the source-position follow-up and does not verify that later repair.

**Lexer correctness gain (witness beyond the pin):** post-fix `compiler/lexer.sha --arena` reports `✅ التحليل الدلالي (Arena) ناجح`, `[SH-UNI-WALK] verdict=accept diags=0`, `تم توليد 20 دالة MIR` — the 111 spurious diagnostics are gone and 20 functions lower (15 lexer functions plus five imported functions, as the subsequent contract classification proves). This is the fix delivering Correct + Complete Evidence on a real corpus program, not just the ast.sha witness.

## 4.3 G3 and Observable: measured results, not a blanket green claim

G3: all 13 windows freshly measured, 146 unique rows, **145 MATCH / 1 MISMATCH** (`combined.sha`, legacy CODEGEN-LLC). `g3/summary.json`: byte-identical to post-#18, `changed_rows=[]`.

**Manifest incident disclosed:** the original freeze manifest preceded the M5 test restatement. Its integrity assert caught exactly that test file, with no production/corpus changes or missing files. Observed file mtime was 1794581179; G3 started at 1794581200 (21 seconds later). The manifest source hash was amended with old/new hashes and timing evidence in `amendments`; `amend_manifest_19.py` records the procedure. This is a retrospective manifest correction, not a pristine contemporaneous freeze. Shipping binary remained `8d809e9c…`.

Observable: **16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED**, unchanged pair histogram. Among 246 previously observed route contracts: **244 MATCH / 2 CONTRACT-DIFF**. Legacy contracts byte-identical; no gate verdict change on previously observed routes, no new pair VERDICT-SPLIT; 20 raw-only CFG checks MATCH.

| Program | Arena evidence delta | Attribution |
| --- | --- | --- |
| ast.sha | 1 → 4 functions; UAM/moves 0→2, Drop 0→4, double-free sites 0→11 | Four imported span functions added, empty shahin_main removed. Every imported function contract equals its standalone span.sha contract (ignoring only function index). Accept unchanged. |
| diagnostic.sha | 11 → 14 functions; UAM/moves 0→2, Drop 6→10, double-free sites 8→19 | Same four imported functions added, empty entry removed; all retained function contracts unchanged. Reject and diagnostic set unchanged. |
| lexer.sha | NOT-OBSERVED → OBSERVED on Arena; Accept, 20 functions | Five imported functions have contracts identical to their standalone providers, plus 15 lexer functions. 132 moves/UAM checks, 239 Drop sites, 466 double-free sites, 2 NLL checks. Previously absent evidence, NOT an old gate Reject→Accept. |
| ast_printer / ast_validator / token_array | Still NOT-OBSERVED | No ownership-completeness claim can be made from the missing contracts. |

**The exact per-route availability invariant FAILED.** `compare_19.py` exits 1 because lexer Arena gained an observable artifact. No observation was lost. Pair-level NOT-OBSERVED remains 23 because lexer Legacy is still unobserved. Keeping the histogram unchanged does NOT mean availability was unchanged. The original assert remains intact; `classify_import_delta_19.py` separately records this one evidence gain and verifies its contracts without relabelling the original assertion green. Files: `observable_summary.json`, `import_delta_classification.json`.

Before comparison, the checker was strengthened to actually assert no new verdict split (previous code only printed the count), complete capture, unchanged Legacy contracts, raw CFG validity, and binary identity. These checks do not modify production or ownership rules.

## 4.4 Open follow-up: imported source positions are lost (measured)

Read-only review found that `arena_imports::load_recursive` creates each parser with `FileId::default()` and discards its local session. The CLI resolver's SourceManager contains only the main input, so imported AST positions have no registered source to resolve against.

Frozen-binary witness in `.temp/regress/w2_19_ast_fix/span_probe/`: `module.sha` defines `imported_probe` returning `absent_imported_symbol` on line 2. Compiling that module standalone prints `متغير غير معرّف: absent_imported_symbol (السطر 2، العمود 12)`; importing it from `main.sha` prints the same error **without any position**. This witness proves position loss, not fabricated coordinates and not yet a changed ownership verdict.

Therefore the current fix establishes function inclusion but NOT complete source-position evidence. **#19 remains OPEN.** Next repair must register each imported source with a unique FileId in the same SourceManager used by conversion; retain real byte ranges and route diagnostics to the correct file. Do not replace missing positions with made-up coordinates or weaken lifetime checks. No production edits during the currently running suite.

### 4.4.1 Source-position repair implemented; new freeze under verification

After the second full suite completed, the loader signature was changed to accept the CLI's shared `SourceManager`. Each canonical imported path and its exact source text is registered with `add_file`, and the returned FileId is used by the parser. Nested imports share that manager; conversion now resolves their real byte ranges. `FileId::default()` did allocate a unique ID, NOT zero; the defect was missing registration, not a proven ID collision. Semantic and walk diagnostic renderers now add an imported-file `--> path:line:column` line while leaving main-file formatting unchanged.

Two additive pins: `ao19_06` checks three distinct file identities, snippets and real positions through AST→Arena conversion with transitive/diamond imports; `ao19_07` checks that the standalone and nested-import CLI diagnostic both say line 2/column 12 and the imported diagnostic names the actual module path. All **7 import tests** pass. Position suite 2/2, import parity 4/4, decision-source 7/0/3, M5 5/5, library **2055/0/7**.

M5's historical `no --> anywhere` pin was restated, not removed: `arena_surface_stays_uncoded_and_reports_exact_imported_positions` keeps the uncoded-axis check and pins the exact multiset of **23 source paths/lines/columns** for ast_printer. The other three programs still require zero arrows. The measured list lives in `w2_19_source_positions/surface_positions.json` and in the test; no count-only or permissive nonempty replacement.

New freeze `.temp/regress/w2_19_source_positions/`, captured AFTER all code/test edits: **shahin `96e674210ee684a718296f74c90f57f8d576b83609c758d8b6c6afd887e8c3b3`**, parity comparator `5ed3553e…`, 36892 source files. Exactly four source/test files changed relative to the post-load freeze: arena_imports.rs, main.rs, ao_arena_import_lowering.rs, m5_diagnostic_surface_baseline.rs. No manifest amendment on this new freeze. Pre-registration: `preregister.json`.

G2 remeasured **137 AGREE / 9 SAME_VERDICT_DIFF_SET**, byte-identical to the post-load baseline, ownership RUN. Observable/G3/full-suite confirmation subsequently completed on this newer binary; final results are in §5.1. The original post-#18 exact-availability failure remains documented; the new position-only comparison uses the measured post-load baseline separately, never overwrites the failed original assertion.

## 5. Pre-registered measurement plan (fresh freeze, post-fix)

No src edits during sweeps; no concurrent cargo. Reuse the proven `.temp/regress/w2_18_fix` harness pattern on a new freeze root `.temp/regress/w2_19_ast_fix/`:

| Stage | Baseline | Acceptance |
| --- | --- | --- |
| ast.sha witness | L=4 / A=1 | **A lowers the same 4 imported symbols as L** (set-equal), bodies present |
| G2 semantic parity (ownership RUN) | 137 AGREE / 9 SAME_VERDICT_DIFF_SET | byte-identical OR every moved row classified (name/scope), no verdict split |
| G3 runtime parity (146, 13 windows) | 145 MATCH / 1 MISMATCH | byte-identical OR every delta attributed |
| Full suite (258 targets) | 17 red names == baseline | red names set-identical (added=[] removed=[]), 0 source drift |
| Observable contract (146) | 16 / 107 / 23 | histogram change **classified per program** (imported functions now revealed = expected evidence gain), 0 gate-verdict regressions, legacy byte-identical where the fix is arena-only |
| Lib suite | 2055 / 0 / 7 | green + new pins |

**Binding invariants (never relaxed):** no program transitions INTO VERDICT-SPLIT; NOT-OBSERVED availability stable; no ownership rule weakened; every observable delta attributed (imported-function lowering is an evidence-completeness gain, not a parity regression). Any delta is reported row-by-row, never silently re-baselined.

## 5.1 Final closure decision and measured chain (2026-11-13)

**الحكم الهندسي وقت التجميد الموضح أعلاه:** أُغلق #19 بحدوده المحددة: إدخال الدوال المستوردة في تحليل Arena وMIR وحفظ مصدر مواضعها. لم يكن نقص الاستيراد المتداخل في Legacy قد أُغلق حينها؛ أُغلق في متابعة مستقلة موثقة في §5.2. لا يغلق ذلك #22، ولا يعني اكتمال تغطية الملكية أو تصديق Arena.

| Final stage on `96e67421…` | Measured result |
| --- | --- |
| Imported-function and source-provenance pins | 7 passed / 0 failed |
| Adjacent positions, M5, import parity, decision-source | 18 passed / 0 failed / 3 ignored |
| Library | 2055 passed / 0 failed / 7 ignored |
| G2 (ownership RUN) | 146 rows, 137 AGREE / 9 SAME_VERDICT_DIFF_SET; byte-identical, changed_rows=[] |
| G3 | 13 fresh windows / 146 unique rows, 145 MATCH / 1 MISMATCH (combined.sha); byte-identical, changed_rows=[] |
| Full suite (lib included, do not add it again) | 259 targets / **4424 passed / 17 known red names unchanged / 43 ignored**; added_red=[], removed_red=[] |
| Position-only Observable comparison vs `8d809e9c…` | **247/247 MATCH**, no changed route, gate verdict or availability; Legacy byte-identical; 20 raw-only CFG checks MATCH |
| Final legacy↔arena Observable | **16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED** |
| Integrity | 36892 source hashes unchanged; shipping compiler AND comparator equal frozen hashes; 13 windows fresh, zero stale windows |

**Adjudication of the original availability condition (not hidden):** the original pre-registration demanded exact per-route availability stability. It FAILED because lexer Arena moved from absent evidence to a real Accept contract with 20 functions; no evidence was lost. Requiring that artifact to disappear would restore the defect, contrary to Correct + Complete Evidence. Under the owner's engineering-decision delegation, this one named, fully attributed gain is accepted for closure. The original assertion, nonzero result, and classification are retained unchanged in `w2_19_ast_fix`; it is NOT claimed to have passed. This does not permit arbitrary observation changes: the subsequent position-only sweep used the measured post-load baseline and passed strict availability identity. Pair-level NOT-OBSERVED remains 23 because lexer Legacy is still unavailable; that is not agreement.

**Full #19 delta versus post-#18:** two existing Arena contracts change (ast, diagnostic: imported span functions and counters); one new Arena contract appears (lexer); all 246 previously observed routes were compared, 244 unchanged and two attributed differences. The position follow-up preserves all 247 post-load contracts. No observed gate verdict change or new verdict split; no ownership rule weakened. M5 was transparently restated twice to repaired behavior (counts, then exact imported positions); all original failed runs remain available. The initial retrospective manifest amendment is disclosed in §4.3; the FINAL freeze was captured after all edits and has no amendment.

Artifacts: `.temp/regress/w2_19_source_positions/{final_chain.log,g3/summary.json,suite_summary.json,observable_summary.json,freeze_manifest.json,regression_final.log,lib.log}`; initial delta attribution `.temp/regress/w2_19_ast_fix/import_delta_classification.json`. Register §11.35; one-path plan §6.9. CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains.

## 5.2 Follow-up closure: Legacy transitive and diamond imports

The independent Legacy gap recorded in §4.1 was closed by propagating each imported module's already-analyzed dependency programs into the parent analyzer before the parent module itself. A parallel resolved-path list preserves dependency order and prevents the same module from being emitted more than once when reached through a diamond import. The existing per-file import base and circular-import checks remain unchanged.

Regression evidence in `tests/ao_arena_import_lowering.rs` now requires:
- `ao19_03`: both Legacy and Arena lower the exact transitive set `{b_fn, a_fn, main_fn}`.
- `ao19_04`: both routes lower a diamond graph as `{c_fn, a_fn, b_fn, main_fn}`, with the shared dependency exactly once.

These are focused route-parity pins; they do not amend the historical full-suite measurements in §4.2/§5.1, which predate this follow-up. The follow-up must receive its own test/certification run before broader qualification claims.

## 5.3 Follow-up closure: imported callable signatures

A Legacy replay of an imported function returning `نتيجة<عدد, نص>` failed
because the `طابق` payload binding was undefined. `SemanticAnalyzer::analyze`
used a temporary `SemanticArena` but carried only enums and structs back into
its pending buffers; the import boundary's later `for_each_function` therefore
had no analyzed function signatures to propagate. The analyzer now preserves
those registrations before the temporary arena is dropped. Existing
`file_declared` and public-symbol filters still control what crosses a module
boundary.

The reproducer now passes both Legacy and Arena without an annotation at the
call site. The same test target also verifies the imported-struct and
module-wrapped JSON cases. Verification on this isolated candidate:
`ao_arena_import_lowering` 10/10; adjacent import, Result, and call-boundary
targets 29/29; Daftar JSON/package target 17/17. The earlier full RWQ and P5
certificate do not cover this follow-up.

## 6. References

- `src/convert.rs:35` (`convert_program_with_resolver`), `src/semantic_arena.rs:11716` (`visit_import_statement`), `src/arena_to_mir.rs:2081` (`generate_mir`).
- Legacy: `src/semantic/mod.rs:4366` (`analyze_import_statement`), `:1149` (`imported_programs`), `src/main.rs:2553-2583` (`all_programs` → `generate_mir_from_program`).
- Shared resolver: `src/import_paths.rs` (`resolve_import_path_from`).
- Witness: `compiler/ast.sha`, `compiler/span.sha`; artifacts `.temp/regress/w2_19_ast/`.
- Owner discipline: Stage-0 review 2026-11-12 (Correct + Complete Evidence + Deterministic + Single Authority; #19 blocker until lowering completeness proven).