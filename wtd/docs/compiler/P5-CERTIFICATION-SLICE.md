# P5 Certification Slice (Fast)

Command: `cargo xtask certify --fast`

Result: FAIL.

Passing checks:
- Build
- Unit tests
- Ownership/security master gate
- Golden programs
- Pipeline validator
- Runtime ABI
- Determinism
- Security
- Memory model

Failing check:
- Formal invariants / invariant audit: string-keyed registry in semantic decision in `src/arena_to_mir.rs` (lines 310, 16709, 16715, 17130).

Trust score: 90.48/100.

`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
This slice does not lift CAUTION.
