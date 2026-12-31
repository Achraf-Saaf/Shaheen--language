# AO-P1-T2-OPTION-COPY-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).  
**Slice:** P1 / T2 — `Option<T>` Copy correctness (L-01) and E10–E19 type groups.  
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

`Option<T>` (and `Result<T, E>`) are Copy iff every carried payload is Copy,
and own (need drop) iff some payload owns. This mirrors Rust’s derived impls
and spec §3.8/§3.9 (struct/enum constituent derivation). No opt-in marker is
required for the built-in sum types (unlike structs under Option C).

- Arena: `type_properties_for_kind` Optional/Result arms derive `is_copy`
  from `type_prop_map.is_copy(payload)` and `is_drop` from
  `kind_needs_drop` (recursive).
- Legacy: `is_copy_field_inner` Optional arm derives from inner.
- Unknown payload ⇒ non-Copy and owning (fail-closed).

## 2. Controls (unit-level, existing coverage)

1. `ownsec_15_match_copy_reuse_accepted` — Optional<Number> Copy reuse accepted (Legacy + Arena).
2. `gen_drop_01::optional_copy_payload_does_not_receive_a_spurious_drop` — Optional<Number> yields zero Drop sites (Arena).

CLI integration controls were removed to reduce maintenance; Drop-site counts for additional cases remain in `tests/gen_drop_01.rs`.

## 3. Mutation plan

Mutate the Optional Copy arm to unconditional `false` (M1), to unconditional
`true` (M2), and to skip refresh (M3); each must break ≥3 controls; restore
source byte-identically.

## 4. Full chain

suite (targeted) + G2/G3 byte-identical + observable + gate 211 + lib baseline
(2066 passed / 2 failed environmental qamar — now fixed) + VERIFY_OK.

## 5. Freeze

Freeze tag `freeze/p1-t2-option-copy` after chain green; commit only with
explicit authorization.
