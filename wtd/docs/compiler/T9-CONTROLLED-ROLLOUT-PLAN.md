# T9 Controlled Route Rollout Plan — Arena (Production) and Legacy (Default)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.

Threat T9 in `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md`: the same program must not
get different ownership-gate verdicts depending on the compilation route, and
a caller must not be able to pick a route that accepts a rejected program.

## 1. Current route state (2026-12-31)

- **Legacy route (default):** selected when no route flag is given, or
  explicitly with `--legacy`.
- **Arena route (production):** selected with `--arena`. It is the production
  target route.
- **Compare mode:** `--compare` runs the legacy and arena pipelines side by
  side and reports the verdict axis (`same=true` / `VERDICT AXIS AGREES`).
- Route selection is a CLI flag only. It is not read from environment variables,
  configuration files, or user-supplied runtime input.
- Known documented difference: the legacy route reports UAM/MOVE `Unavailable`
  when a move carrier is not materialized. The fail-closed invariant is
  `Unavailable`, never `Accept`, and is pinned by the T4 tests.

## 2. Route-parity coverage (precondition for the flip)

`tests/p0_1_t9_route_parity.rs` runs the real driver on the default route,
explicit `--legacy`, and `--arena`, and requires the same gate verdict and exit
code for every fixture in the matrix:

- Accept: `tests/simple_test.sha`, `tests/b23_probe_borrow.sha`,
  `tests/b23_probe_field_borrow.sha`, `tests/b23_probe_move.sha`,
  `tests/b23_probe_ambig.sha`, `tests/b23_probe_str.sha`,
  `compiler/lexer_state.sha` (verdict `Accept`, exit 0, both routes).
- Reject: `tests/gate_reject_double_release.sha` (verdict `Reject`, exit 1,
  both routes).
- Unavailable: `src/stdlib/مجموعات.sha` with `--force` (verdict `Unavailable`,
  exit 2, both routes).
- Use-after-move guard: both routes must reject (exit 1) and must not Accept;
  the legacy route rejects at the gate and the arena route rejects at the front
  end.
- Compare mode: `--compare` on `tests/simple_test.sha`,
  `tests/gate_reject_double_release.sha`, `tests/b23_probe_move.sha`, and
  `compiler/lexer_state.sha` must report `VERDICT AXIS AGREES` with
  `same=true`.

The parity suite also checks that the default route matches explicit
`--legacy`; this assertion is updated only when the default is intentionally
flipped in stage 3.

## 3. Rollout stages

### Stage 0 — Current baseline (legacy default, arena opt-in)

- Legacy remains the default.
- Arena remains available with `--arena`; `--compare` is available for
  evidence collection.
- The parity suite and the existing ownership/security suites are release
  gates.
- Block condition: any unexplained difference in gate verdict or exit code
  between legacy and arena on the same program.

### Stage 1 — Shadow parity gate

- Every release certification runs the parity suite and the `--compare`
  corpus in addition to the normal ownership suite.
- The legacy route remains the default. Arena is exercised in shadow/opt-in
  runs and CI.
- Differences are recorded with the program, both route outputs, and the
  classification: documented materialized-carrier difference (`Unavailable`
  only, never `Accept`), or an unexplained divergence.
- Promotion is blocked by any unexplained divergence or any route that Accepts a
  program the other route rejects.

### Stage 2 — Arena canary evidence

- Keep legacy as default; run arena on an expanding fixture/corpus set and
  collect parity results in the review responses.
- Require zero route-parity failures across two consecutive release
  certification runs, zero `AcceptedWrong`/ICE findings on both routes in the
  adversarial fuzz harness, and a passing signed Level 6 certification on the
  same sources.
- A documented difference may be accepted only by updating the threat model
  with the concrete justification and a fail-closed test; an `Accept` on one
  side and `Reject`/`Unavailable` on the other is never an accepted difference.

### Stage 3 — Default flip to arena

- Change the default route to arena; legacy remains available explicitly via
  `--legacy` for one release cycle.
- Update the default-route assertions in `tests/p0_1_t9_route_parity.rs` and
  the route documentation in the same commit as the flip.
- Re-run the full ownership/security suite, parity suite, adversarial fuzz
  harness, and a signed release certification on the flipped sources.
- Update `P0-1-INDEPENDENT-REVIEW-RESPONSES.md` and the threat model with the
  flipped commit, certification evidence, and any remaining differences.

### Stage 4 — Legacy sunset

- After one complete release cycle with arena as default and no route-parity
  regression, remove the legacy route or mark it deprecated and remove the
  `--legacy` flag in a follow-up change.
- Keep the parity tests for the arena route and remove only the legacy-side
  comparisons in the same change.

## 4. Rollback

- If any stage reports an unexplained verdict/exit-code divergence, an ICE, an
  `AcceptedWrong`, or a signed certification failure:
  1. Do not ship the release and do not advance the stage.
  2. Restore the previous default route (legacy if the flip already landed) by
     reverting the flip commit; keep arena available with `--arena`.
  3. Re-open T9 in the threat model and review responses with the failing
     program and both outputs.
  4. Re-run the parity and ownership suites after the rollback before a new
     certification.

## 5. Ownership and review trigger

- The interim custodian (project owner) owns route rollout decisions until a
  separate Release Engineering Lead is appointed.
- Any change to the default route, route resolution, or the accepted-difference
  list requires an update to `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md` T9,
  `P0-1-INDEPENDENT-REVIEW-RESPONSES.md`, and the parity tests in the same
  change.
