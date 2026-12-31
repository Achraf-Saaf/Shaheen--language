# AO-P1-T5-DIAG-FIELD-NOT-FOUND-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).
**Slice:** P1 / T5 — Diagnostic: field access on non-existent struct field.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

- When a field access expression (`obj.field`) targets a struct (or Ref to struct)
  receiver and the field name does not exist in that struct's field list,
  the arena analyzer must emit an Arabic diagnostic:
  "الحقل {field} غير موجود في الهيكل {struct}".
- The diagnostic must carry the offending FieldAccess NodeId.
- No accept/reject behavior change: the FieldAccess node type is still set to
  Unknown, matching prior behavior. The diagnostic is additive only.
- Unknown and non-struct receivers remain silent (no diagnostic).

## 2. Controls (≥2, both routes/builds)

1. `t5_field_not_found_diagnostic_arabic` — rejects with the Arabic diagnostic.
2. `t5_field_not_found_diagnostic_has_node` — diagnostic carries NodeId.

## 3. Full chain

suite/G2/G3/observable/gate/lib + targeted P1/T5 tests + CHAIN_OK + VERIFY_OK.
B25B remains open.

## 4. Freeze

Freeze after chain green; commit/push only with explicit authorization.
EOF