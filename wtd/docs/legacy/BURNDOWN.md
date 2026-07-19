# Legacy Burn-down Chart — Shahin Compiler

> Phase F1.8: Track legacy reduction over time
> Target: Zero legacy items (or acceptably small set) before E4 begins
> Total items: 97 (LEG-001 through LEG-097)
> Baseline: 2026-07-18

---

## Current Status

```
███████░░░░░░░░░░░░░░░░░░░░░  [ 13/97 removed ]  13.4%
```

| Metric | Baseline | Today | Target |
|--------|----------|-------|--------|
| Total items | 97 | 84 | 0 |
| Dead code (Tier 1) | 48 | 37 | 0 |
| ICE sites (Tier 2) | 21 | 21 | 0 |
| Wrapper code (Tier 3) | 3 | 3 | 0 |
| Experimental (Tier 4) | 3 | 3 | 3 (keep) |
| Infrastructure (Tier 5) | 2 | 2 | 2 (keep) |
| `.bak` file (Tier 0) | 1 | 0 | 0 |
| Zombie/Reserved | 0 | 9 | 9 (keep) |

---

## Burn-down Log

| Date | Items Remaining | Removed | Note |
|------|----------------|---------|------|
| 2026-07-18 | 97 | 0 | Baseline established |
| 2026-07-18 | 95 | 2 | T0: semantic.rs.bak + lib.rs.bak deleted |
| 2026-07-18 | 90 | 7 | T1 Batch 1: LEG-007,008,014,015,016 removed (+2 T0) |
| 2026-07-18 | 87 | 10 | T1 Batch 2: LEG-043,044,093 removed |
| 2026-07-18 | 86 | 11 | T1 Batch 3: LEG-031 removed (Group B — Worker.id dead field) |
| 2026-07-18 | 84 | 13 | T1 Batch 4: LEG-009,010 removed (Group C — semantic, second review passed) |

## Batch 4 Validation Report

```
Removed:    2  (LEG-009 is_var_in_current_scope,
                 LEG-010 is_var_in_outer_scope)
Group:      C  (semantic — second review completed ✅)
Tests:     689  total
Passed:    605  same baseline
Failed:     64  pre-existing
Warnings:    0  (cargo check --lib)
```

## KPI Dashboard (updated)

```
Dead Code:  Verified 11  |  Removed 11  |  Zombie 0  |  Reserved 9
```

## Batch 1 Validation Report

```
Removed:    5  (LEG-007 update_type, LEG-008 get_recursive,
                 LEG-014 current_stmt_idx, LEG-015 define_var_with_type,
                 LEG-016 extract_enum_name_from_type_id)
Tests:    689  total
Passed:   605  same baseline (no regression)
Failed:    64  pre-existing (encoding + ? + slices + selfhost)
Warnings:   0  (cargo check --lib)
Verification: ripgrep zero external callers (all 5 confirmed Dead)
```

---

## Weekly Target

| Week Ending | Target Remaining | Cumulative Removal | Milestone |
|-------------|-----------------|-------------------|-----------|
| 2026-07-25 | 96 | 1 | Delete `semantic.rs.bak` |
| 2026-08-01 | 72 | 25 | Phase 1: Dead code batch 1 (LEG-004-010) |
| 2026-08-08 | 48 | 49 | Phase 1: Dead code batch 2 (LEG-014-054) |
| 2026-08-15 | 29 | 68 | Phase 2: ICE replacement batch 1 (ICE-001-010) |
| 2026-08-22 | 8 | 89 | Phase 2: ICE replacement batch 2 (ICE-011-046) |
| 2026-08-29 | 8 | 89 | F1.1 Encoding fix (61 items → test pass) |
| 2026-09-05 | 8 | 89 | Verification + wrap-up |

**Remaining after Phase 1 & 2:** 8 items (Tier 3: 3, Tier 4: 3, Tier 5: 2)

---

## Chart Template (for visual tracking)

```
Items Remaining
  100 █
   90 ██
   80 ███
   70 ████
   60 █████
   50 ██████
   40 ███████
   30 ████████
   20 █████████
   10 ██████████
    0 ████████████
      └───────────────────
       Jul  Aug  Sep
```

---

## Success Criteria for F1

- [ ] All dead code (Tier 0 + Tier 1) removed: **49 items**
- [ ] All ICE sites (Tier 2) replaced with structured errors: **21 sites**
- [ ] All encoding-failing tests passing: **61 files fixed**
- [ ] Burn-down reaches 8 items or fewer
- [ ] `cargo check --lib` = 0 warnings after each removal phase
- [ ] Full test suite passes after each removal phase (≥ 605 passed pre-encoding-fix)
- [ ] REGRESSION_BASELINE.md counters unchanged or improved
