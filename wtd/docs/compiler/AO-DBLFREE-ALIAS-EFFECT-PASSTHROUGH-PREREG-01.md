# AO-DBLFREE-ALIAS-EFFECT-PASSTHROUGH-01 — Pre-registration (frozen before code)

Status: **implemented** in Continuation 78 (the pre-registration body in sections 1–5
below is kept as frozen before code; post-implementation results in section 7).
B25B remains tracked and **not closed**.
Date: 2026-12-17. Scope: `src/ownership_gate.rs` only.

## 1. Observed gap (measured before any change)

Recent slices recorded `pointer_params` in Arena MIR and skip the whole-parameter
access judgement when a call argument copies a field of the function's own
reference parameter (Continuation 76). A hand-built probe exposed a silent
composition gap:

- `main`: allocate handle, store it in `س.ع`, release it, call `اقرأ(&س)`.
- `اقرأ(&س)`: `ل = *ص`; `م = ل.ع`; call `استعمل(م)`; return.
- `استعمل(م)`: reads through its parameter.

Measured today with the probe (before any fix): `dblfree_violation=0`,
`dblfree_unanchored=0`, no `DBLFREE-RELEASE-U1` (the only diagnostics were
fixture-provenance codes `OGA-07` / `OGA-BORROW-FALSE-RECORD`). The access through
the aliased field argument is skipped and nothing carries it into `اقرأ`'s
summary, so `main` never judges the released field.

A naive attempt to insert `(param, path)` into `field_accesses` at the skip point
was measured and rejected: on `compiler/self_host.sha` Arena it raised
`dblfree_unanchored` from 0 to 50 (`no-allocator-anchor:11`,
`unknown-pointee:39`) and `dblfree_sites_checked` from 637 to 712. It was
reverted; no summary-widening is allowed in this slice.

## 2. Frozen baseline (before code)

Gate, `--dump-gate-report`, current binary:

| Program | Route | `verdict` | `dblfree_unanchored` | `dblfree_violation` | `dblfree_sites_checked` |
| --- | --- | --- | --- | --- | --- |
| `compiler/self_host.sha` | default | Accept | 0 | 0 | 519 |
| `compiler/self_host.sha` | `--arena` | Accept | 0 | 0 | 637 |
| `compiler/combined_self_host.sha` | default | Accept | 0 | 0 | 600 |
| `compiler/combined_self_host.sha` | `--arena` | Accept | 0 | 0 | 728 |

Unit baseline: `cargo test --lib ownership_gate` = 220 passed;
`cargo test --lib arena_to_mir` = 112 passed.

## 3. Safe next step (one bounded slice)

Close the silent composition gap without widening summaries and without raising
unanchored coverage:

1. Add the failing control first: the probe in section 1 must expect
   `dblfree_violation_count == 1`, diagnostic `DBLFREE-RELEASE-U1`,
   `dblfree_unanchored_count == 0`, DBLFREE obligation `Failed`.
2. Change only how `اقرأ` records the caller-visible field effect for a skipped
   aliased argument (or how the caller judges an already-summarised field access
   through the alias), so the released field is judged at `main`.
3. Do **not** add fields to summaries that callers cannot resolve; any change
   that raises `no-allocator-anchor` or `unknown-pointee` is a STOP.

## 4. Controls required before closure of the slice

- Positive control: the same chain with a live (not released) handle stays
  `verdict=Accept`, `dblfree_violation=0`, `dblfree_unanchored=0`.
- Negative control: the chain above is `Reject`/`Failed` with
  `DBLFREE-RELEASE-U1` (not `unknown-pointee`, not `no-allocator-anchor`).
- Existing controls stay green: `ownership_gate` (≥ 220), `arena_to_mir` (≥ 112),
  `arena_nll_partial_drop_coverage` (9 passed / 1 ignored).
- Gate on `compiler/self_host.sha` and `compiler/combined_self_host.sha`, both
  routes: `verdict=Accept`, `dblfree_unanchored=0`, `dblfree_violation=0`, and
  `dblfree_sites_checked` not below the frozen baseline in section 2.
- No change to `DBLFREE_STRING_ALLOC_SYMBOLS`, no name-based registry entry, no
  threshold or gate weakening.

## 5. Explicit non-goals and boundary

- B25B stays **tracked, not closed**; no B25B control, freeze, or review claim is
  changed by this slice, and the missing B25B review-findings document remains
  open.
- No Arena lowering change, no runtime C change, no gate obligation/threshold
  change.
- No commit or push in this slice unless requested.

## 6. How the U1 control relates to the recorded silent gap

The earlier control `dblfree_released_handle_accessed_via_aliased_field_argument_is_release_u1`
passes through the same alias chain, but its `اقرأ` body also ends with a direct
`deref_read_block(3, 2, 3, 4)` through the copied field. That direct access makes
`collect_pointee_aliases` record a field access for `(param 0, "ع")`, so `main`
judges the released field as `DBLFREE-RELEASE-U1`. It therefore proves that a
direct read through the alias is still caught, but it does **not** exercise the
silent gap: the access hidden only inside the callee `استعمل(م)` is never carried
to `main`'s summary.

The pre-registered probe removes that final direct read. Before the fix,
`اقرأ` skipped the whole-parameter access for the copied-field argument and
recorded nothing in its summary, so the same released field was accepted with
`dblfree_violation=0` and `dblfree_unanchored=0` (the silent gap in section 1).
The new negative control
`dblfree_released_handle_accessed_through_passed_aliased_field_is_release_u1`
is that exact probe. It fails before the fix and now rejects with
`DBLFREE-RELEASE-U1` and `dblfree_unanchored=0`. The positive control
`dblfree_live_handle_accessed_through_passed_aliased_field_is_accept` runs the
same chain on a live handle and stays `Accept` with 0 violations and 0
unanchored. Both controls and the existing direct-read control stay green, and
the gate baselines in section 2 remain unchanged (0 unanchored, 0 violations on
both routes of both self-host programs). B25B remains tracked and **not closed**.

## 7. Post-implementation results (Continuation 78)

### 7.1 Implementation (src/ownership_gate.rs only)

- When a whole-parameter access is skipped for an argument that copies a
  non-empty field of a reference parameter, that field path is recorded in the
  function summary (`field_accesses`) instead of being dropped.
- `alias_passed_field_keys` re-exports a callee effect through a local that still
  aliases a reference-parameter field (`ل = *ص; م = ل.ع; call(م)`).
- `pass_through_field_key` accepts a reference parameter passed straight through
  (empty field path) without a caller-side struct lookup; Arena MIR types that
  local as a reference, not the struct.

No change to `DBLFREE_STRING_ALLOC_SYMBOLS`, no new registry name, no threshold
or gate weakening, no Arena lowering or runtime C change.

### 7.2 Gate results (--dump-gate-report), frozen baseline unchanged

| Program | Route | `verdict` | `dblfree_unanchored` | `dblfree_violation` | `dblfree_sites_checked` |
| --- | --- | --- | --- | --- | --- |
| `compiler/self_host.sha` | default | Accept | 0 | 0 | 519 |
| `compiler/self_host.sha` | `--arena` | Accept | 0 | 0 | 637 |
| `compiler/combined_self_host.sha` | default | Accept | 0 | 0 | 600 |
| `compiler/combined_self_host.sha` | `--arena` | Accept | 0 | 0 | 728 |

No `unknown-pointee` or `no-allocator-anchor` sites were added.

### 7.3 Controls

- Negative: `dblfree_released_handle_accessed_through_passed_aliased_field_is_release_u1`
  — Reject with `DBLFREE-RELEASE-U1`, `dblfree_unanchored=0` (fails before fix).
- Positive: `dblfree_live_handle_accessed_through_passed_aliased_field_is_accept`
  — Accept, 0 violations, 0 unanchored.
- Existing direct-read control:
  `dblfree_released_handle_accessed_via_aliased_field_argument_is_release_u1` — still green.
- Existing controls unchanged: `ownership_gate` (≥ 220), `arena_to_mir` (≥ 112),
  `arena_nll_partial_drop_coverage` (9 passed / 1 ignored).

### 7.4 Test counts

- `cargo test --lib ownership_gate` = 222 passed.
- `cargo test --lib arena_to_mir` = 112 passed.
- `cargo test --lib arena_nll_partial_drop_coverage` = 9 passed / 1 ignored.

B25B remains tracked and **not closed**.
