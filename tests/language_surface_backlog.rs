// ═══════════════════════════════════════════════════════════════
// Language Surface Backlog — 7 Discoveries from Comprehensive Test
//
// These are language-level observations, NOT compiler bugs.
// They emerged from the comprehensive language smoke test (9/9)
// and the unary minus probe (10/10).
//
// Status: DOCUMENTED — NOT ACTIONABLE NOW
// Decision: These will be addressed as part of language spec work,
// not as part of the compiler correctness track (C-series).
// ═══════════════════════════════════════════════════════════════

// #1 — Logical Operators: Arabic-only
//
// Shahin uses `و` (AND) and `أو` (OR) instead of `&&` / `||`.
// This is a DESIGN CHOICE, not a bug.
//
// Status: Document in language specification.
// Priority: Low (no impact on compiler correctness)
// Action: None for now.

// #2 — Not Operator: `ليس` only
//
// Shahin uses `ليس x` instead of `!x`.
// This is a DESIGN CHOICE, not a bug.
//
// Status: Document in language specification.
// Priority: Low (no impact on compiler correctness)
// Action: Consider aliases (إضافة أسماء بديلة) in future spec revision.

// #3 — Character Literals: Not Supported
//
// Single-quote character literals (`'a'`, `'0'`) produce `Illegal('\'')` error.
// Must use character code numbers instead (97 for 'a', 48 for '0').
//
// Status: Missing language feature.
// Priority: Medium (impacts expressiveness).
// Action: Create independent language feature RFC.
// Future: حرف 'أ' support.

// #4 — Reserved Keyword Collision
//
// `حالة` is reserved as `Token::Case` (for switch/case).
// Using it as an enum name produces `Case` unexpected error.
//
// Status: Normal behavior for any language with keywords.
// Priority: Low.
// Action: (1) Document reserved keywords. (2) Improve diagnostic:
//   "حالة محجوز — استخدم اسمًا آخر لهذا النوع"
//   (reserved keyword — use a different name for this type)

// #5 — Unary Minus: NOT a Defect
//
// Probe results: 10/10 contexts pass.
//   x = -5          ✅
//   return -5       ✅
//   func(-5)        ✅
//   -5 + 3          ✅
//   [-5, 1, 2]      ✅
//   if -5 < 0       ✅
//   while -5 < 0    ✅
//   struct field=-5  ✅
//
// Status: NOT A BUG. Parser handles unary minus correctly.
// The original comprehensive test failure was caused by:
//   (a) garbage function name `هل_-cnctttext` (hyphen in name)
//   (b) `حالة` used as enum name (reserved keyword)
// Both already fixed.
// Priority: None (no action needed).

// #6 — Independent Test Harness Programs
//
// Each `shahin::check()` call is an independent program.
// Functions from one call are NOT visible in another.
//
// Status: Normal behavior for snippet-based testing.
// Priority: None (this is a test harness limitation, not language limitation).
// Action: None.

// #7 — Array Builtin Canonical Names
//
// Registry names (builtin_registry.rs):
//   `مصفوفه_طول` (ه not ة)
//   `مصفوفه_احصل`
//   `مصفوفه_عين`
//   `مصفوفه_جديده`
//   `انشئ_قائمه`
//
// In practice, `مصفوفة_طول` (ة variants) also work.
//
// Status: Naming inconsistency between registry and actual usage.
// Priority: Medium.
// Action: Standardize on one spelling (ة or ه) and document canonical API.
