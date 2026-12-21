# Both-Failed Case Classification

Each case below was checked with `shahin --compare`. All are real shared failures: both routes reject the program. None is a test or setup issue, although two files are test or scratch assets.

| Case | Stage | Semantic result | Classification |
|---|---|---|---|
| `tests/ao_mir_holder_still_live.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure |
| `tests/ao_mir_mut_holder_read.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure |
| `tests/ao_mir_p5_move_while_borrowed.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure |
| `tests/ao_projected_move_field.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure |
| `tests/ao_projected_move_whole_use.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure |
| `tests/ao_ref_annot_same_stmt.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure |
| `tests/parser/test_ast.sha` | semantic/semantic | invalid/invalid, 25/13 | Real shared parser/semantic stress failure; test asset |
| `tests/phase4/fixtures/03_illegal_token.sha` | parser/parser | invalid/invalid, 1/1 | Real shared parser failure |
| `tests/phase4/fixtures/05_use_after_move.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure |
| `tmp/rawstr.sha` | semantic/semantic | invalid/invalid, 1/1 | Real shared ownership failure; scratch asset |

## Notes

- All 10 cases are pinned by `all_ten_both_failed_cases_stay_both_failed`.
- `tests/parser/test_ast.sha` has different diagnostic counts on the two routes, but both routes still reject it.
- The two test or scratch assets are pinned because the shared failure is expected.
- No compiler behavior was changed.
