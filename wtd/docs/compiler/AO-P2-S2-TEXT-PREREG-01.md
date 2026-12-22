# AO-P2-S2-TEXT-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before adding controls and mutations for this closure).  
**Slice:** P2 / S2 — نصوص: ترميز، تنسيق، مقارنة.  
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance note (measured, not hidden)

The S2 runtime/lowering implementation was already present in the working tree
(landed by concurrent work in commits `c044eb3b` / `394db405`) when this closure
slice started. Therefore this document does **not** claim
preregistration-before-code for the implementation itself; it freezes the
measurement contract, controls, and mutation plan before adding the dedicated
S2 controls and mutation manifest. No production code change is planned in
this slice unless a control exposes a defect; any such defect will be recorded
before touching code and a new measurement will rerun the whole slice.

## 1. Contract (frozen)

- Text values are UTF-8; text lengths, searches, substring bounds, and glob
  `?` advance by Unicode codepoints, not bytes.
- `نص_قص_بادئ` / `نص_قص_نهاية` / `نص_قص` trim only the C ASCII whitespace set
  and preserve non-ASCII bytes intact.
- `نص_ابحث_من(ن, نمط, من)` returns a codepoint index at or after `من`, or `-1`
  when outside the bounds.
- `استبدال_كل` replaces every occurrence; `نص_كرر` repeats by count (count <= 0
  returns empty); `نص_تقسيم` owns an array of text pieces (length observable);
  `نص_فاصل_إلى_أرقام` parses pieces as numbers and maps invalid pieces to 0.
- `عشري_إلى_نص` formats with 15 significant digits (0.1 + 0.2 -> `0.3`).
- `نص_أكبر` / `نص_أصغر` / `نص_عكس_حالة` map ASCII letter case only and leave
  Arabic bytes unchanged.
- `نص_يوافق` is a UTF-8 codepoint-aware iterative glob matcher supporting `*`
  and `?`; it must not backtrack catastrophically on adversarial patterns.
- Both routes (Legacy default and Arena `--arena`) must produce identical
  stdout for every control.
- Ownership-level leak gate: text-result locals must receive Drop sites in the
  lowered MIR, and stress cycles must run to completion with stable output.
  Known measured limitation: generated binaries never call
  `shahin_init_memory`, so the runtime's tracked leak reporter is dormant; this
  slice therefore measures MIR drop evidence and does not claim heap-balance
  leak-freedom (recorded as a measured gap, not waived).

## 2. Controls (13, both routes, debug + release)

Every runtime control compiles and executes a real program on both routes with
the production `shahin` binary and `src/qamar/runtime.c`, and asserts identical
stdout plus successful process exit.

1. `p2_s2_trim_ascii_whitespace_preserves_utf8` — codepoint lengths for
   left/right/full trim and empty-after-trim.
2. `p2_s2_find_from_codepoint_index_and_bounds` — `نص_ابحث` and
   `نص_ابحث_من` on Arabic text, including offset, out-of-range, absent needle,
   and empty-pattern edges.
3. `p2_s2_substring_and_length_codepoints` — codepoint length and two
   `نص_فرعي` slices of Arabic text.
4. `p2_s2_replace_all_and_starts_ends` — replace every occurrence, resulting
   length, starts/ends match and non-match, empty prefix/suffix.
5. `p2_s2_repeat_counts_and_utf8` — positive repeat text/length, zero and
   negative counts produce empty text.
6. `p2_s2_case_mapping_ascii_only_preserves_arabic` — upper/lower/swap case
   on mixed ASCII/Arabic text.
7. `p2_s2_float_to_text_precision` — 0.1 + 0.2 -> `0.3`, finite decimals and
   integral value formatting.
8. `p2_s2_split_lengths_and_numeric_split` — split lengths (including empty
   pieces, empty separator, empty source) and numeric split values/fallback 0.
9. `p2_s2_glob_star_and_question_utf8` — `*`/`?` on Arabic codepoints, `?`
   exactness, mid-star, empty subject with `*`, trailing `*`.
10. `p2_s2_glob_worst_case_no_backtracking` — adversarial pattern
    `a*a*a*a*a*c` vs long `a...ab` must complete and return false, plus a
    matching case and an Arabic `?` case.
11. `p2_s2_text_ops_cycle_stress_both_routes` — 200-iteration loop exercising
    trim/replace/repeat/case/float/glob/split/numbers on both routes with
    stable output and no crash.
12. `p2_s2_text_locals_have_mir_drop_sites` — `shahin::check_with_drop_sites`
    observes emitted Drop instructions for text-result locals.
13. `p2_s2_routes_parity_on_combined_text_pipeline` — combined Arabic text
    pipeline; asserts legacy and arena stdout are byte-identical and match
    expected lines.

## 3. Mutation plan (frozen)

Catalog: `tools/mutations/p2-s2-text-2026-12-22.json` — 7 mutations in
`src/qamar/runtime.c`, each with an exact anchor (`occurrences` 1) and named
killer control(s); each must fail at least one registered control and be
restored byte-identically (SHA-256 before == after):

1. `p2s2-glob-question-disabled` — disable the `?` branch in
   `shahin_str_match` (kills controls 9, 10).
2. `p2s2-glob-star-disabled` — disable the `*` branch in
   `shahin_str_match` (kills controls 9, 10, 11, 13).
3. `p2s2-find-from-byte-index` — return byte offset instead of codepoint
   offset in `shahin_str_find_from` (kills controls 2, 13).
4. `p2s2-double-to-text-precision` — `%.15g` -> `%.17g` in
   `shahin_double_to_text` (kills controls 7, 11, 13).
5. `p2s2-upper-ascii-disabled` — drop ASCII upper mapping in
   `shahin_str_upper` (kills controls 6, 13).
6. `p2s2-trim-whole-disabled` — return empty text from `shahin_str_trim`
   (kills controls 1, 11, 13).
7. `p2s2-repeat-negative-count` — negative count becomes 1 instead of empty
   in `shahin_str_repeat` (kills control 5).

Mutation runners execute `cargo test --offline --test p2_s2_text_controls -j 2`
in the same build profile used for the targeted controls.

## 4. Full chain

Run the whole debug and release test chains after targeted controls and
mutations pass; record target count, passed, failed, ignored from `test result:`
lines. Any failure is recorded and explained; thresholds are not changed.

## 5. Freeze

After measured results and documentation, snapshot the tree (excluding
`.git`, `target`, and toolchains) with a `.rs` hash manifest and require
`diff_count=0` against the live tree. No `commit`/`push` without explicit
authorization; no `VERIFY_OK` for the live tree.
