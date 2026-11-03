# SHAHIN Orthography-Collision Walk — Reserved Word System
Audit type: READ-ONLY forensic. Repo: `A:\wtd\wtd` (working tree, uncommitted state; `src/lexer.rs` +35 lines and `src/parser.rs` ~941 lines differ from HEAD `df1efa2`-chain, last lexer-touching commit 5756e22 2026-10-12). Nothing under `A:\wtd\wtd` was modified. Helper scripts/intermediates live in `A:\wtd\.shahin_tmp\` (`kw_extract.py`, `orth_walk.py`, `mk_inventory.py`, `keywords_extract.json`, `analysis_out.txt`).

Tag legend: **OBSERVED (file:line)** = read directly from working-tree file; **INFERRED** = derived by computed model of observed code; **UNKNOWN** = not verifiable read-only.

---

## 0. Headline counts (all OBSERVED via extraction of lexer.rs:306–422)

| Metric | Value |
|---|---|
| Keyword table location | `src/lexer.rs` lines **306–422** inside `Lexer::new` (300–435). *Prior citation "307–388" is stale.* |
| `keywords.insert(...)` lines | **111** |
| Distinct keyword literals | **110** (only exact duplicate: `نوع` at L359 and L360, both → `Token::Enum`) |
| Distinct Arabic-script literals | **100**; distinct ASCII/Latin literals **10** (`switch, case, default, as, dyn, closure, fn, move, some, none`) — *prior "99 distinct keywords" is stale* |
| Distinct token variants mapped | **49** |
| Live keys (literal == its own fold, i.e. actually matchable by lookup) | **92** distinct / 93 entries |
| Dead keys (literal ≠ fold; reachable only because some other live key exists) | **18** |
| Fold-collision groups (≥2 distinct literals folding to one form) | **17** — all same-variant; **0** cross-variant merges |
| Duplicate literal → *different* variants | **0** |
| Persian-variant acceptance among 32 live keys containing ي/ك | **1 ACCEPT / 31 REJECT** |
| Lexer diagnostics anywhere on the keyword path | **0** (grep `diagnostic|push_error|warn|reserved` in lexer.rs: no matches) |

---

## 1. Exact keyword table extraction (111 entries, verbatim with codepoints and reachability)

Reachability: `read_identifier` (lexer.rs:564–590) emits a per-char normalized string; lookup at lexer.rs:965 is an exact `HashMap` match against the table keys. A key is **dead** if it contains a char that folding always rewrites (أ إ آ → ا; ة → ه; ى → ي; ٠–٩ → 0–9) *and* the table stores it unfolded — no input can ever produce it. "dead-key (folds to X)" means the literal itself is unmatchable, but inputs spelled that way fold onto live key X.

| L | keyword literal | codepoints | maps to | reach |
|---|---|---|---|---|
| 306 | داله | U+062F U+0627 U+0644 U+0647 | Token::Function | LIVE |
| 307 | دالة | U+062F U+0627 U+0644 U+0629 | Token::Function | dead-key (folds to داله) |
| 308 | وظيفه | U+0648 U+0638 U+064A U+0641 U+0647 | Token::Function | LIVE |
| 309 | عمل | U+0639 U+0645 U+0644 | Token::Function | LIVE |
| 310 | وظيه | U+0648 U+0638 U+064A U+0647 | Token::Function | LIVE |
| 311 | وظيفة | U+0648 U+0638 U+064A U+0641 U+0629 | Token::Function | dead-key (folds to وظيفه) |
| 312 | وظايف | U+0648 U+0638 U+0627 U+064A U+0641 | Token::Function | LIVE |
| 313 | غير_امن | U+063A U+064A U+0631 U+005F U+0627 U+0645 U+0646 | Token::Unsafe | LIVE |
| 314 | مباشر | U+0645 U+0628 U+0627 U+0634 U+0631 | Token::Unsafe | LIVE |
| 315 | متغير | U+0645 U+062A U+063A U+064A U+0631 | Token::Var | LIVE |
| 316 | دع | U+062F U+0639 | Token::Var | LIVE |
| 317 | اطبع | U+0627 U+0637 U+0628 U+0639 | Token::Print | LIVE |
| 318 | اذا | U+0627 U+0630 U+0627 | Token::If | LIVE |
| 319 | إذا | U+0625 U+0630 U+0627 | Token::If | dead-key (folds to اذا) |
| 320 | غير_إذا | U+063A U+064A U+0631 U+005F U+0625 U+0630 U+0627 | Token::ElseIf | dead-key (folds to غير_اذا) |
| 321 | غير_اذا | U+063A U+064A U+0631 U+005F U+0627 U+0630 U+0627 | Token::ElseIf | LIVE |
| 322 | وإلا | U+0648 U+0625 U+0644 U+0627 | Token::Else | dead-key (folds to والا) |
| 323 | والا | U+0648 U+0627 U+0644 U+0627 | Token::Else | LIVE |
| 324 | غير | U+063A U+064A U+0631 | Token::Else | LIVE |
| 325 | ارجع | U+0627 U+0631 U+062C U+0639 | Token::Return | LIVE |
| 326 | أعد | U+0623 U+0639 U+062F | Token::Return | dead-key (folds to اعد) |
| 327 | اعد | U+0627 U+0639 U+062F | Token::Return | LIVE |
| 328 | رجع | U+0631 U+062C U+0639 | Token::Return | LIVE |
| 329 | بينما | U+0628 U+064A U+0646 U+0645 U+0627 | Token::While | LIVE |
| 330 | طالما | U+0637 U+0627 U+0644 U+0645 U+0627 | Token::While | LIVE |
| 331 | كرر | U+0643 U+0631 U+0631 | Token::Repeat | LIVE |
| 332 | صحيح | U+0635 U+062D U+064A U+062D | Token::True | LIVE |
| 333 | صح | U+0635 U+062D | Token::True | LIVE |
| 334 | نعم | U+0646 U+0639 U+0645 | Token::True | LIVE |
| 335 | خطا | U+062E U+0637 U+0627 | Token::False | LIVE |
| 336 | خطأ | U+062E U+0637 U+0623 | Token::False | dead-key (folds to خطا) |
| 337 | لا | U+0644 U+0627 | Token::False | LIVE |
| 338 | كاذب | U+0643 U+0627 U+0630 U+0628 | Token::False | LIVE |
| 339 | و | U+0648 | Token::And | LIVE |
| 340 | او | U+0627 U+0648 | Token::Or | LIVE |
| 341 | أو | U+0623 U+0648 | Token::Or | dead-key (folds to او) |
| 342 | اكسر | U+0627 U+0643 U+0633 U+0631 | Token::Break | LIVE |
| 343 | أكمل | U+0623 U+0643 U+0645 U+0644 | Token::Continue | dead-key (folds to اكمل) |
| 344 | اكمل | U+0627 U+0643 U+0645 U+0644 | Token::Continue | LIVE |
| 345 | ليس | U+0644 U+064A U+0633 | Token::Not | LIVE |
| 346 | خارجي | U+062E U+0627 U+0631 U+062C U+064A | Token::Extern | LIVE |
| 347 | ادخل | U+0627 U+062F U+062E U+0644 | Token::Input | LIVE |
| 348 | لكل | U+0644 U+0643 U+0644 | Token::For | LIVE |
| 349 | لِ | U+0644 U+0650 | Token::For | LIVE (requires typed kasra — see §2, defect D3) |
| 350 | من | U+0645 U+0646 | Token::From | LIVE |
| 351 | الي | U+0627 U+0644 U+064A | Token::To | LIVE |
| 352 | إلى | U+0625 U+0644 U+0649 | Token::To | dead-key (folds to الي) |
| 353 | الی | U+0627 U+0644 U+06CC | Token::To | LIVE (contains **Persian yeh U+06CC**) |
| 354 | إلي | U+0625 U+0644 U+064A | Token::To | dead-key (folds to الي) |
| 355 | هيكل | U+0647 U+064A U+0643 U+0644 | Token::Struct | LIVE |
| 356 | هيكلة | U+0647 U+064A U+0643 U+0644 U+0629 | Token::Struct | dead-key (folds to هيكله) |
| 357 | هيكله | U+0647 U+064A U+0643 U+0644 U+0647 | Token::Struct | LIVE |
| 358 | هياكل | U+0647 U+064A U+0627 U+0643 U+0644 | Token::Struct | LIVE |
| 359 | نوع | U+0646 U+0648 U+0639 | Token::Enum | LIVE |
| 360 | نوع | U+0646 U+0648 U+0639 | Token::Enum | LIVE — **exact duplicate insert, HashMap overwrite, same variant** |
| 361 | طابق | U+0637 U+0627 U+0628 U+0642 | Token::Match | LIVE |
| 362 | مطابقه | U+0645 U+0637 U+0627 U+0628 U+0642 U+0647 | Token::Match | LIVE |
| 363 | اختر | U+0627 U+062E U+062A U+0631 | Token::Switch | LIVE |
| 364 | حسب | U+062D U+0633 U+0628 | Token::Switch | LIVE |
| 365 | switch | ascii | Token::Switch | LIVE |
| 366 | حالة | U+062D U+0627 U+0644 U+0629 | Token::Case | dead-key (folds to حاله) |
| 367 | حاله | U+062D U+0627 U+0644 U+0647 | Token::Case | LIVE |
| 368 | case | ascii | Token::Case | LIVE |
| 369 | افتراضي | U+0627 U+0641 U+062A U+0631 U+0627 U+0636 U+064A | Token::Default | LIVE |
| 370 | default | ascii | Token::Default | LIVE |
| 371 | تنفيذ | U+062A U+0646 U+0641 U+064A U+0630 | Token::Impl | LIVE |
| 372 | جرب | U+062C U+0631 U+0628 | Token::Try | LIVE |
| 373 | التقط | U+0627 U+0644 U+062A U+0642 U+0637 | Token::Catch | LIVE |
| 374 | رم | U+0631 U+0645 | Token::Throw | LIVE |
| 375 | رمّ | U+0631 U+0645 U+0651 | Token::Throw | LIVE (requires typed shadda — defect D3) |
| 376 | ك | U+0643 | Token::As | LIVE |
| 377 | كـ | U+0643 U+0640 | Token::As | LIVE (contains **tatweel U+0640**) |
| 378 | as | ascii | Token::As | LIVE |
| 379 | كـ_غير_آمن | U+0643 U+0640 U+005F U+063A U+064A U+0631 U+005F U+0622 U+0645 U+0646 | Token::AsUnsafe | dead-key (folds to كـ_غير_امن) |
| 380 | كـ_غير_امن | U+0643 U+0640 U+005F U+063A U+064A U+0631 U+005F U+0627 U+0645 U+0646 | Token::AsUnsafe | LIVE (tatweel) |
| 381 | ثابت | U+062B U+0627 U+0628 U+062A | Token::Const | LIVE |
| 382 | تزامني | U+062A U+0632 U+0627 U+0645 U+0646 U+064A | Token::Async | LIVE |
| 383 | تزامن | U+062A U+0632 U+0627 U+0645 U+0646 | Token::Async | LIVE |
| 384 | انتظر | U+0627 U+0646 U+062A U+0638 U+0631 | Token::Await | LIVE |
| 385 | صفة | U+0635 U+0641 U+0629 | Token::Trait | dead-key (folds to صفه) |
| 386 | واجهة | U+0648 U+0627 U+062C U+0647 U+0629 | Token::Trait | dead-key (folds to واجهه) |
| 387 | صفه | U+0635 U+0641 U+0647 | Token::Trait | LIVE |
| 388 | واجهه | U+0648 U+0627 U+062C U+0647 U+0647 | Token::Trait | LIVE |
| 389 | صنف | U+0635 U+0646 U+0641 | Token::TypeAlias | LIVE |
| 390 | تطبيق | U+062A U+0637 U+0628 U+064A U+0642 | Token::ImplTrait | LIVE |
| 391 | عام | U+0639 U+0627 U+0645 | Token::Public | LIVE |
| 392 | استورد | U+0627 U+0633 U+062A U+0648 U+0631 U+062F | Token::Import | LIVE |
| 394 | dyn | ascii | Token::Dyn | LIVE |
| 396 | غلاق | U+063A U+0644 U+0627 U+0642 | Token::Closure | LIVE |
| 397 | closure | ascii | Token::Closure | LIVE |
| 398 | fn | ascii | Token::Closure | LIVE |
| 400 | نقل | U+0646 U+0642 U+0644 | Token::Move | LIVE |
| 401 | move | ascii | Token::Move | LIVE |
| 403 | بعض | U+0628 U+0639 U+0636 | Token::Some | LIVE |
| 404 | some | ascii | Token::Some | LIVE |
| 405 | فارغ | U+0641 U+0627 U+0631 U+063A | Token::Null | LIVE |
| 406 | لا_شئ | U+0644 U+0627 U+005F U+0634 U+0626 | Token::None | LIVE |
| 407 | لا_شيء | U+0644 U+0627 U+005F U+0634 U+064A U+0621 | Token::None | LIVE |
| 408 | لا_شىء | U+0644 U+0627 U+005F U+0634 U+0649 U+0621 | Token::None | dead-key (folds to لا_شيء) |
| 409 | none | ascii | Token::None | LIVE |
| 411 | فراغ | U+0641 U+0631 U+0627 U+063A | Token::Type(فراغ) | LIVE |
| 412 | عدد | U+0639 U+062F U+062F | Token::Type(عدد) | LIVE |
| 413 | نص | U+0646 U+0635 | Token::Type(نص) | LIVE |
| 414 | منطقي | U+0645 U+0646 U+0637 U+0642 U+064A | Token::Type(منطقي) | LIVE |
| 415 | فارغ_نوع | U+0641 U+0627 U+0631 U+063A U+005F U+0646 U+0648 U+0639 | Token::Type(فراغ) | LIVE |
| 416 | عدد_صحيح | U+0639 U+062F U+062F U+005F U+0635 U+062D U+064A U+062D | Token::Type(عدد) | LIVE |
| 417 | رقم | U+0631 U+0642 U+0645 | Token::Type(رقم) | LIVE |
| 418 | حرف | U+062D U+0631 U+0641 | Token::Type(حرف) | LIVE |
| 419 | بايت | U+0628 U+0627 U+064A U+062A | Token::Type(بايت) | LIVE |
| 421 | نتيجة | U+0646 U+062A U+064A U+062C U+0629 | Token::Type(نتيجة) | dead-key (folds to نتيجه → payload `نتيجه`, see defect D2) |
| 422 | نتيجه | U+0646 U+062A U+064A U+062C U+0647 | Token::Type(نتيجه) | LIVE |

All OBSERVED via extraction of lexer.rs:306–422 (`keywords_extract.json`).

---

## 2. Actual folding rules applied before keyword lookup (re-verified; prior citations "514–561 and 951" are stale)

The lexer applies **no dedicated keyword pre-folding pass**. Folding happens char-by-char inside `read_identifier`, then the result is matched **verbatim** against the table:

1. **`normalize_char`** — lexer.rs:540–547 (OBSERVED). The entire fold:
   - `أ (U+0623) | إ (U+0625) | آ (U+0622) → ا (U+0627)`
   - `ة (U+0629) → ه (U+0647)`
   - `ى (U+0649) → ي (U+064A)`
   - **NOT folded: ٱ (U+0671, alef wasla)** — contradicts the audit brief's stated rule "ٱ→ا". It is accepted as an identifier *letter* (is_arabic_letter, lexer.rs:522–532, range U+0671–U+06D3; comment at :525 shows awareness) but never normalized. **OBSERVED defect D4.**
   - **NOT folded: Persian ی (U+06CC) and ک (U+06A9)** — both are letters per is_arabic_letter (:529 covers U+0671–U+06D3) but `normalize_char` has no arm for them.
2. **Arabic-Indic digits** — `is_arabic_digit` U+0660–U+0669 (lexer.rs:550–552), folded to ASCII 0x30+ inside identifiers at lexer.rs:574–580 (comment: `نتيجة٢٣` ≡ `نتيجة23` by design) and in numbers at :600–604. OBSERVED.
3. **Harakat** — `is_haraka` is **U+064B–U+065F only** (lexer.rs:560–562), *not* U+0640–U+065F as the brief assumed. Behavior is asymmetric:
   - **Between** tokens: `skip_whitespace` skips harakat (lexer.rs:513–515) — a leading fatha before `دالة` is harmless.
   - **Inside** an identifier: harakat are **KEPT verbatim** (`result.push(c)` at lexer.rs:572–573), *not skipped as the brief assumed*. Consequence (INFERRED from :572–573 + :965): any fully/partially vocalized keyword spelling (`دالَة`, `إذاً`, `شكراً`-style nūn) folds to a string containing the diacritic and therefore **misses the table and silently becomes an Identifier**.
   - U+0640 tatweel is treated as a letter (:531) and kept inside identifiers.
4. **Lookup** — lexer.rs:962–969: `read_identifier()` then `self.keywords.get(ident.as_str())` exact match (:965), keyword returned at :966, else silent `Token::Identifier(ident)` at :968. No case folding for Latin keys is performed anywhere (OBSERVED absence; INFERRED: `Switch`/`FN` would not match).

**Net fold model used for §3** (INFERRED from the code above, verified against test expectations at lexer.rs:28–33, 306–422): per-char أ/إ/آ→ا, ة→ه, ى→ي, ٠–٩→0–9; everything else (harakat, tatweel, ٱ, ی, ک) identity.

---

## 3a. COLLISIONS — distinct reserved spellings folding to one normalized form

17 fold-collision groups, **0 with different token variants** (computed; ESCAPED literals in `analysis_out.txt`). Every "silent merge" here is orthographic (same concept), not semantic — BUT each group means multiple everyday words are *jointly* reserved:

| folded form | merging spellings (line, token, live/dead) | reading |
|---|---|---|
| داله | داله(L306,Function,LIVE) ; دالة(L307,Function,DEAD) | spec-canonical `دالة` is a dead literal; works only via fold |
| وظيفه | وظيفه(L308) ; وظيفة(L311) | ditto |
| اذا | اذا(L318,If,LIVE) ; إذا(L319,If,DEAD) | `إذا` (spec spelling, L40 of spec) dead literal, folds to `اذا` |
| غير_اذا | غير_إذا(L320,DEAD) ; غير_اذا(L321,LIVE) | |
| والا | وإلا(L322,Else,DEAD) ; والا(L323,LIVE) | spec spelling `وإلا` (spec L41) dead literal |
| اعد | أعد(L326,DEAD) ; اعد(L327,LIVE) | |
| خطا | خطا(L335,False,LIVE) ; خطأ(L336,False,DEAD) | **the everyday word "خطأ" (error/mistake) merges into boolean `false`** |
| او | او(L340,Or,LIVE) ; أو(L341,Or,DEAD) | |
| اكمل | أكمل(L343,DEAD) ; اكمل(L344,LIVE) | |
| الي | الي(L351,To,LIVE) ; إلى(L352,DEAD) ; إلي(L354,DEAD) | **triple-key merge**, plus the Persian key الی (L353) folds to the same form (only 3 spellings share a key group; الی is its own live key) |
| هيكله | هيكلة(L356,DEAD) ; هيكله(L357,LIVE) | `هيكلة` ("structuring") ≡ `هيكله` |
| حاله | حالة(L366,Case,DEAD) ; حاله(L367,LIVE) | **everyday "حالة" (state/condition) reserved as `case`** |
| كـ_غير_امن | كـ_غير_آمن(L379,DEAD) ; كـ_غير_امن(L380,LIVE) | |
| صفه | صفة(L385,Trait,DEAD) ; صفه(L387,LIVE) | spec spelling `صفة` (spec L38) dead literal |
| واجهه | واجهة(L386,Trait,DEAD) ; واجهه(L388,LIVE) | **everyday "واجهة" (interface/front) reserved** |
| لا_شيء | لا_شيء(L407,None,LIVE) ; لا_شىء(L408,DEAD) | |
| نتيجه | نتيجة(L421,Type(DEAD)) ; نتيجه(L422,Type(LIVE)) | **payload skew: input نتيجة returns `Token::Type("نتيجه")`, not `Type("نتيجة")`** (OBSERVED key/payload; downstream effect UNKNOWN) |

Also collision-class (not fold): **exact duplicate insert `نوع` twice (L359/L360, both Enum)** — second HashMap insert overwrites; harmless value-wise, but proves the table has no duplicate audit.

Near-collision homoglyph pair (INFERRED hazard): `فارغ` (L405 → **Null**) vs `فراغ` (L411 → **Type("فراغ")** vs `لا_شئ/لا_شيء` L406/407 → **None**) — three "emptiness" words with one-letter transposition map to three different concepts.

---

## 3b. COMMON-WORD HAZARD — everyday Arabic reserved as keywords

Every row: writing this ordinary word anywhere an identifier is expected **silently produces the keyword token** (lexer.rs:965–966; zero diagnostics — grep for diagnostic machinery in lexer.rs found none). Tag: OBSERVED (lexer.rs:306–422, line cited) + INFERRED consequence.

| word (lit.) | token (L) | ordinary meaning it forbids as an identifier |
|---|---|---|
| لا | False (337) | the universal negation "no/not" — e.g. `متغير لا = ...` impossible; also flag names like "لا" for a toggle |
| خطا / خطأ | False (335/336) | "error, mistake" — the natural name for an error variable/message field (`خطأ`) lexes as boolean false |
| عمل | Function (309) | "work, operation, action" — the single most natural noun for an operation/job struct |
| غير | Else (324) | "other / except / non-" — e.g. `عدد_غير` style names blocked; prefix `غير_...` also feeds Unsafe/ElseIf/AsUnsafe keys |
| حالة / حاله | Case (366/367) | "state, condition, situation" — the obvious name for a state variable |
| واجهة / واجهه | Trait (386/388) | "interface, UI, facade" |
| هيكل / هياكل | Struct (355/358) | "skeleton, structure"; `هياكل` is the ordinary plural "structures" |
| نوع | Enum (359) | "type, kind" — natural tag/enum-key field |
| عام | Public (391) | "year" (!) and "general/public" — `عام 2024` as data name blocked |
| من | From (350) | the relative pronoun "who/which" and preposition "from" |
| و | And (339) | **the one-letter clitic "and" attached to every Arabic word**; `و` alone is a whole word |
| نعم | True (334) | "yes" (also "blessing/grace") |
| صحيح / صح | True (332/333) | "correct/valid/OK"; spec even mislabels `صحيح` as "integer" (spec L45) |
| كاذب | False (338) | "liar/fake" |
| بعض | Some (403) | "some, a part of" |
| فارغ | Null (405) | "empty, idle, vacant" |
| فراغ | Type(فراغ) (411) | "vacuum, void, gap" |
| عدد | Type(عدد) (412) | "number, count" — everyday numeric variable name |
| رقم | Type(رقم) (417) | "number, digit, serial" |
| حرف | Type(حرف) (418) | "letter"; also "craft/profession" |
| نص | Type(نص) (413) | "text" |
| نتيجة / نتيجه | Type (421/422) | "result" — the most common return-variable name |
| عدد_صحيح | Type(عدد) (416) | the phrase "integer/whole number" |
| فارغ_نوع | Type(فراغ) (415) | the phrase "void type" |
| دع | Var (316) | imperative "leave! / let!" (دَع) |
| ادخل | Input (347) | imperative "enter!" |
| انتظر | Await (384) | imperative "wait!" |
| اكسر | Break (342) | imperative "break/smash!" |
| اكمل / أكمل | Continue (344/343) | imperative "complete/finish!" |
| جرب | Try (372) | imperative "try!" |
| التقط | Catch (373) | imperative "catch/grab (a photo)!" |
| ارجع / رجع | Return (325/328) | "go back / return (an item)" |
| اختر | Switch (363) | imperative "choose!" |
| حسب | Switch (364) | "according to / account / count" |
| ثابت | Const (381) | "fixed, stable, constant" (also a common surname element) |
| تنفيذ | Impl (371) | "execution, implementation (of a plan)" |
| تطبيق | ImplTrait (390) | "application (software/app)" — users will want this noun |
| صفة | Trait (385) | "attribute, adjective" |
| صنف | TypeAlias (389) | "category, class, type" |
| خارجي | Extern (346) | "external / foreign" |
| مباشر | Unsafe (314) | "direct / live (broadcast)" |
| تزامني / تزامن | Async (382/383) | **"synchrony / synchronous" — semantic inversion risk beyond reservation** |
| نقل | Move (400) | "transfer, transport, narration/quotation" |
| غلاق | Closure (396) | **"divorce" (Sharīʿ term); the intended CS word "إغلاق" folds to `اغلاق` and is NOT the keyword — see defect D7** |
| استورد | Import (392) | imperative "import!" |
| طابق | Match (361) | "match/be congruent"; also "floor/storey" (tabaq) — `مطابقه` (362) reserves "matching" |
| كرر | Repeat (331) | imperative "repeat!" |
| رم / رَمّ | Throw (374) | "throw (away)"; also the name of the letter Rāmī |
| الي | To (351) | colloquial "to me / my family" (أهلي without hamza, `الي` = "to"); dialectal homograph |
| بينما | While (329) | conjunction "while/whereas" |
| طالما | While (330) | conjunction "as long as" |
| لكل | For (348) | "for each / to everyone" |
| ليس | Not (345) | "is not" (negation verb) |
| او / أو | Or (340/341) | the conjunction "or" |
| ك / كـ | As (376/377) | single-letter prefix "like/as"; the kaf letter itself |
| وظيفه / وظيه / وظايف | Function (308/310/312) | "job(s)" — `وظايف` is the everyday plural "duties/jobs" |
| افتراضي | Default (369) | "default/assumed/preferred" |
| صحيح | True (332) | "true/correct/integer(adj)" — spec conflict (§5) |

---

## 3c. PERSIAN-VARIANT ASYMMETRY — accept/reject table (computed against current lexer)

Mechanism (OBSERVED lexer.rs:540–547, 965): `normalize_char` never maps ی→ي or ک→ك, so a Persian-letter spelling matches only if that *exact* string is a live table key. Live keys already containing Persian letters: **exactly one — `الی` L353 (To), codepoints U+0627 U+0644 U+06CC** (OBSERVED). Result: **1 of 32** live keys containing ي/ك accepts its all-Persian substitute.

| keyword live key (line) | token | Persian form (ی/ک substituted) | verdict |
|---|---|---|---|
| الی… i.e. الي (L351) | To | الی | **ACCEPT** — via live key L353 |
| وظيفه (L308) | Function | وظیفه | REJECT → Identifier |
| وظيه (L310) | Function | وظیه | REJECT |
| وظايف (L312) | Function | وظایف | REJECT |
| متغير (L315) | Var | متغیر | REJECT (prior finding **confirmed**) |
| غير (L324) | Else | غیر | REJECT |
| غير_اذا (L321) | ElseIf | غیر_اذا | REJECT |
| غير_امن (L313) | Unsafe | غیر_امن | REJECT |
| صحيح (L332) | True | صحیح | REJECT |
| كاذب (L338) | False | کاذب | REJECT |
| اكسر (L342) | Break | اکسر | REJECT |
| اكمل (L344) | Continue | اکمل | REJECT |
| ليس (L345) | Not | لیس | REJECT |
| خارجي (L346) | Extern | خارجی | REJECT |
| لكل (L348) | For | لکل | REJECT |
| بينما (L329) | While | بینما | REJECT |
| كرر (L331) | Repeat | کرر | REJECT |
| ك (L376) | As | ک | REJECT |
| كـ (L377) | As | کـ | REJECT |
| كـ_غير_امن (L380) | AsUnsafe | کـ_غیر_امن | REJECT |
| افتراضي (L369) | Default | افتراضی | REJECT |
| تنفيذ (L371) | Impl | تنفیذ | REJECT |
| تطبيق (L390) | ImplTrait | تطبیق | REJECT |
| تزامني (L382) | Async | تزامنی | REJECT |
| هياكل (L358) | Struct | هیاکل | REJECT |
| هيكل (L355) | Struct | هیکل | REJECT |
| هيكله (L357) | Struct | هیکله | REJECT |
| لا_شيء (L407) | None | لا_شیء | REJECT |
| منطقي (L414) | Type | منطقی | REJECT |
| بايت (L419) | Type | بایت | REJECT |
| نتيجه (L422) | Type | نتیجه / نتیجه | REJECT (both the canonical Persian+ـة and substituted forms miss) |
| عدد_صحيح (L416) | Type | عدد_صحیح | REJECT |

**Prior-evidence corrections (OBSERVED current file):**
- `متغير NOT accepted as متغیر` — **confirmed** (REJECT row above).
- `وظيفة accepted as وظیفه` — **NO LONGER TRUE / false on this working tree**: input `وظیفه` folds ة→ه but ی stays, giving `وظیفه`, which is not any table key → silent `Token::Identifier`. The only Persian accommodation anywhere is the single `الی` key (L353).

---

## 3d. SYNONYM FAMILIES — distinct reserved literals per concept (token variant)

Computed grouping of all 111 entries (full machine list in `analysis_out.txt`):

| concept/token | # literals | spellings (line) |
|---|---|---|
| Function | **7** | داله(306), دالة(307), وظيفه(308), عمل(309), وظيه(310), وظيفة(311), وظايف(312) — the observed 7 is confirmed |
| Return | 4 | ارجع(325), أعد(326), اعد(327), رجع(328) |
| False | 4 | خطا(335), خطأ(336), لا(337), كاذب(338) |
| To | 4 | الي(351), إلى(352), الی(353), إلي(354) |
| Struct | 4 | هيكل(355), هيكلة(356), هيكله(357), هياكل(358) |
| Trait | 4 | صفة(385), واجهة(386), صفه(387), واجهه(388) |
| None | 4 | لا_شئ(406), لا_شيء(407), لا_شىء(408), none(409) |
| Else | 3 | وإلا(322), والا(323), غير(324) |
| True | 3 | صحيح(332), صح(333), نعم(334) |
| Switch | 3 | اختر(363), حسب(364), switch(365) |
| Case | 3 | حالة(366), حاله(367), case(368) |
| As | 3 | ك(376), كـ(377), as(378) |
| Closure | 3 | غلاق(396), closure(397), fn(398) |
| If | 2 | اذا(318), إذا(319) |
| ElseIf | 2 | غير_إذا(320), غير_اذا(321) |
| Unsafe | 2 | غير_امن(313), مباشر(314) |
| Var | 2 | متغير(315), دع(316) |
| While | 2 | بينما(329), طالما(330) |
| Or | 2 | او(340), أو(341) |
| Continue | 2 | أكمل(343), اكمل(344) |
| For | 2 | لكل(348), لِ(349) |
| Enum | 2 (1 literal) | نوع(359), نوع(360) — duplicate insert |
| Match | 2 | طابق(361), مطابقه(362) |
| Default | 2 | افتراضي(369), default(370) |
| Throw | 2 | رم(374), رمّ(375) |
| AsUnsafe | 2 | كـ_غير_آمن(379), كـ_غير_امن(380) |
| Async | 2 | تزامني(382), تزامن(383) |
| Move | 2 | نقل(400), move(401) |
| Some | 2 | بعض(403), some(404) |
| Type(فراغ) | 2 | فراغ(411), فارغ_نوع(415) |
| Type(عدد) | 2 | عدد(412), عدد_صحيح(416) |
| Type(نتيجه/نتيجة) | 2 | نتيجة(421), نتيجه(422) — **distinct payloads**, see D2 |
| Print, Repeat, And, Break, Not, Extern, Input, From, Impl, Try, Catch, Const, Await, TypeAlias, ImplTrait, Public, Import, Dyn, Null, Type(نص), Type(منطقي), Type(رقم), Type(حرف), Type(بايت), AsUnsafe-latin(—) | 1 each | اطبع, كرر, و, اكسر, ليس, خارجي, ادخل, من, تنفيذ, جرب, التقط, ثابت, انتظر, صنف, تطبيق, عام, استورد, dyn, فارغ, نص, منطقي, رقم, حرف, بايت |

---

## 4. What happens to a folding identifier (Q4)

- **Fold-onto-keyword:** `read_identifier` output matches a table key at **lexer.rs:965** and the **keyword token is returned at :966 — silently, with no diagnostic and no reserved-word error anywhere in the lexer** (grep for `diagnostic|push_error|warn|reserved` in lexer.rs: *no matches*, OBSERVED). A beginner writing `خطأ` as a variable name gets `Token::False`; `عمل` gets `Token::Function`. (OBSERVED lexer.rs:962–969; INFERRED consequence.)
- **Near-miss keyword (Persian/vocalized/ٱ spellings):** falls to **lexer.rs:968** `return Token::Identifier(ident);` — again silent. `متغیر س = 5` lexes as Identifier, Identifier, Assign… The statement dispatcher `parse_statement` (parser.rs:554) has no `Var` arm match, hits the wildcard **parser.rs:626 `_ => self.parse_expression_statement()`**; the expression prefix path errors at **parser.rs:1376–1379** with `"لا يوجد معرب بادئ للرمز ..."` ("no prefix parser for token") — i.e. a confusing parse error instead of "reserved word" or "unknown keyword" (INFERRED from code; message OBSERVED at :1378).
- **Keyword token reaching an identifier slot:** the parser *resurrects keywords as names* — parser.rs:1359–1364 silently converts `As | For | From | To | Else | ElseIf` tokens into `Identifier` expressions (the brief's "624, 1354–1362" → actual **626 and 1359–1364**, OBSERVED), and `identifier_value_from_token` (parser.rs:2356–2407) maps ~40 keyword tokens back to their canonical word string (e.g. `True→"صحيح"`, `Function→"دالة"`) with its doc comment stating *"Shahin permits keyword-words as identifiers in specific positions"* (parser.rs:2350–2352, OBSERVED). Net effect: reservedness is **position-dependent** and contradicts spec §1.3 "MUST NOT be used as identifiers" (spec/01_lexical.md:31) and INV-02 (spec:95).
- Also OBSERVED: parser.rs:2405 `_ => String::from("")` — keyword tokens *not* in the resurrection list yield an **empty identifier name** in name positions (INFERRED hazard: silent empty-string names).

---

## 5. spec/01_lexical.md §1.3 vs actual lexer table (diff)

Spec list at spec/01_lexical.md:33–51 (17 rows): دالة(35) متغير(36) نوع(37) صفة(38) تطبيق(39) إذا(40) وإلا(41) طالما(42) لكل(43) ارجع(44) صحيح(45, glossed **"integer"**) كـ(46) ذات(47) جديد(48) ص(49) يستورد(50) من(51).

- **Spec → in code (13):** دالة✓L307(dead-key, functional via fold to L306), متغير✓L315, نوع✓L359, صفة✓L385(dead-key→L387), تطبيق✓L390, إذا✓L319(dead-key→L318), وإلا✓L322(dead-key→L323), طالما✓L330, لكل✓L348, ارجع✓L325, صحيح✓L332 — **but code maps it to `True`, spec says "integer"** (semantic conflict, OBSERVED both sides), كـ✓L377, من✓L350.
- **Spec → NOT in code (4):** `ذات` (self), `جديد` (new), `ص` (struct), `يستورد` (import) — documented as reserved but absent from the table (grep: none of these literals in lexer.rs inserts; `استورد` without yāʾ is the actual import keyword L392). These lex as ordinary identifiers → **direct INV-02 violation of the spec's own reservation list** (OBSERVED absence).
- **Code → NOT in spec (97 of 110 literals):** everything else, including all the high-traffic words of §3b and the 10 Latin keys (`switch/case/default/as/dyn/closure/fn/move/some/none`) — the mixed-script aliases are entirely undocumented (OBSERVED).
- Spec §1.1 (lines 8–12) permits identifier chars in ranges the lexer **rejects**: U+08A0–U+08FF, U+FB50–U+FDFF, U+FE70–U+FEFF — `is_arabic_letter` (lexer.rs:522–532) covers only 0621–064A, 0671–06D3, 0750–077F (+ASCII via `is_letter` :535–537). Presentation-form letters silently become `Token::Illegal` (lexer.rs:976). (OBSERVED diff; INFERRED impact.)

---

## 6. Novel defects discovered (beyond: Persian-yeh asymmetry, duplicate نوع, "99 distinct keywords")

1. **D1 — Harakat are *kept* inside identifiers, so vocalized keyword spellings silently lose keyword status** (lexer.rs:572–573 vs brief's assumption "skipped"; between-token skipping is only at :513–515). Combined consequence: `دالَة` → Identifier; but `دالة` (unvocalized) → Function. And two table keys are reachable *only with* a diacritic typed: `لِ` (L349, lam+**kasra** U+0650 → For) and `رمّ` (L375, shadda U+0651 → Throw). A "For" keyword that requires a kasra is effectively untypeable in normal practice; its presence inflates the keyword count while providing nothing. **OBSERVED.**
2. **D2 — Dead-key payload skew:** 18 of 111 table entries are literals no input can ever produce (§1, §3a). Most are benign duplicates, but `نتيجة` L421 (payload `نتيجة`) is dead: input `نتيجة` actually returns the L422 token with payload **`نتيجه`** — the canonical spelling's type name is silently re-spelled one char away (ة→ه). Same pattern possible for any payload-bearing key. **OBSERVED keys/payloads; downstream identity impact UNKNOWN.**
3. **D3 — Alef-wasla ٱ (U+0671) is never folded**, though the audit brief (and presumably docs) claim ٱ→ا; it is an identifier letter (lexer.rs:522–532) with no `normalize_char` arm (:540–547). `ٱالله`-style initial alefs make every folded keyword miss. **OBSERVED absence.**
4. **D4 — Tatweel-encoded keywords:** `كـ` (L377) and `كـ_غير_آمن/امن` (L379/380) embed U+0640 tatweel as mandatory spelling material. Users naturally type `ك_غير_امن` (no tatweel) → that form is *not* in the table → silent Identifier. The fold pipeline does not remove tatweel. **OBSERVED.**
5. **D5 — Persian accommodation is exactly one key deep:** only `الی` (L353). 31/32 Persian substitutes rejected (§3c) — including the *inverse* asymmetry: `الاکبر`-style Persian-kaf users get Var/For/Not/… rejected while `الی` works, with no documented rule anywhere (spec has zero mention of U+06CC/U+06A9). Prior claim "وظيفة accepted as وظیفه" is **contradicted** by the current working tree. **OBSERVED.**
6. **D6 — One-letter reservations of unavoidable glyphs:** `و` (And, L339) — the clitic "and" prefixed to most Arabic nouns — and `ك` (As, L376) as standalone single-character tokens; any identifier or data token equal to these letters changes type. Also `لا` (False) is the 2-letter negator. **OBSERVED (table); hazard INFERRED.**
7. **D7 — Wrong-word choices:** `غلاق` = "divorce" reserved as Closure (L396) while the intended CS noun `إغلاق` folds to `اغلاق`, which is NOT reserved nor recognized; `تزامني/تزامن` = "synchrony/**synchronous**" reserved as **Async** (L382/383) — semantic inversion; `صحيح` = "correct/true" reserved as **True** while the spec glosses it "integer" (spec:45 vs lexer:332). **OBSERVED literals; semantic judgement INFERRED.**
8. **D8 — Plural-form reservations:** `وظايف` (jobs/duties, plural) → Function (L312), `هياكل` (structures, plural) → Struct (L358) — plural nouns of the keyword concepts are themselves keywords, forbidding natural collection-variable names. **OBSERVED.**
9. **D9 — Position-dependent reservedness (INV-02 erosion):** the lexer reserves nothing at name-definition sites; the parser then *re-accepts* keyword tokens as identifiers (parser.rs:1359–1364 silent `Identifier` for As/For/From/To/Else/ElseIf; doc-comment policy at :2350–2355; `identifier_value_from_token` :2356–2407). So `لا`, `صحيح`, `متغير` etc. are *sometimes* usable as names and sometimes not, with zero diagnostics on either path. **OBSERVED code; contradiction with spec:31 INV-02.**
10. **D10 — Duplicate-insert and no-table-hygiene:** `نوع` inserted twice (L359/360); 3 keys fold onto `الي` alone (L351/352/354). No build-time or runtime assertion detects dead keys or fold collisions (no such routine found in lexer.rs — grep OBSERVED). The stale counts (111/110/92 now vs "99") confirm the table grows without an orthographic audit test. **OBSERVED.**
11. **D11 — Spec/code identifier-range divergence:** spec §1.1 promises Arabic Supplement-A and presentation-form ranges; `is_arabic_letter` implements a smaller set (OBSERVED §5) — documented-legal identifiers silently lex as Illegal/mis-split.

### Evidence index
- lexer.rs:306–422 (table) · :513–515 · :522–532 · :535–537 · :540–547 · :550–557 · :560–562 · :564–590 · :592–619 · :600–604 · :962–969 · :976
- parser.rs:554 · :626 · :1359–1364 · :1376–1379 · :2348–2355 · :2356–2407 · :2405
- spec/01_lexical.md:8–12 · :31 · :33–51 · :92–95 (INV-02)
- Machine outputs: `A:\wtd\.shahin_tmp\keywords_extract.json`, `analysis_out.txt`, `inventory_table.md`, `persian_table.md`
