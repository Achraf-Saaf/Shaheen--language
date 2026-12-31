# Known Debt in combined_self_host.sha

This document tracks known technical debt in `combined_self_host.sha` that prevents it from being a valid baseline for regression testing.

## Debt-001: Semantic Analysis - Use After Move

**Location:** Line 1770-1775
**Error:** `خطأ ملكية: استخدام متغير منقول (Moved Value) 'نوع_توقيع'`
**Description:** The variable `نوع_توقيع` is moved on line 1772 (`بيان.نوع_القيمة = نوع_توقيع`) and then its `.الاسم` field is accessed on line 1773.
**Status:** ✅ FIXED - Reordered code to access `.الاسم` before moving
**Severity:** High
**Fix Date:** 2026-08-03

## Debt-002: Semantic Analysis - Type Mismatch

**Location:** Line 362
**Error:** `تضارب في الأنواع: هيكل عقدة_تعبير لا يتطابق مع عدد`
**Description:** Type mismatch where a struct is being treated as a number. The error points to the `تيار_مفردات` struct definition.
**Status:** 🟡 Large-program interaction bug (not reproducible with small programs)
**Investigation:** Created `debt002_type_mismatch.sha` reproducer - works correctly
**Evidence:**
- ✅ Small reproducer works correctly
- ✅ Golden Programs work correctly
- ✅ Unit tests pass
- ❌ No regression detected
**Conclusion:** The error is not reproducible with small programs, suggesting it's related to complex interactions within combined_self_host.sha
**Severity:** Medium (blocks large program compilation)
**Classification:**
- Regression: ❌ No evidence
- General compiler bug: ❌ Not proven
- Large-program interaction bug: 🟡 Possible
- combined_self_host-specific bug: 🟡 Possible

## Debt-003: Semantic Analysis - Return Type Mismatch

**Location:** Multiple locations
**Error:** Return type mismatches in various functions
**Description:** Functions returning incorrect types or type inference issues.
**Status:** 🟡 Large-program interaction bug (not reproducible with small programs)
**Investigation:** Created `debt003_return_type.sha` reproducer - works correctly
**Evidence:**
- ✅ Small reproducer works correctly
- ✅ Golden Programs work correctly
- ✅ Unit tests pass
- ❌ No regression detected
**Conclusion:** The error is not reproducible with small programs, suggesting it's related to complex interactions within combined_self_host.sha
**Severity:** Medium (blocks large program compilation)
**Classification:**
- Regression: ❌ No evidence
- General compiler bug: ❌ Not proven
- Large-program interaction bug: 🟡 Possible
- combined_self_host-specific bug: 🟡 Possible

## Summary

- **Total Known Debt Items:** 3
- **Oldest Debt:** v0.6.0
- **Status:** All debt is pre-existing, not caused by recent changes
- **Impact:** `combined_self_host.sha` cannot be used as a regression baseline until these are fixed

## Resolution Strategy

1. Fix Debt-001 first (simplest - just reorder the code)
2. Investigate Debt-002 root cause (likely cascading from Debt-001 or separate issue)
3. Fix Debt-003 after Debt-002 is resolved
4. Re-test after each fix
