# Feature Lifecycle — دورة حياة الميزة

**Status:** Active (2026-08-07)
**Applies to:** every feature, language change, or architecture change merged into `wtd/`.

---

## Purpose

Shahin has reached a **stable-compiler** stage: parity is zero (Legacy == Arena == 0 on
self-host), the self-host program compiles, certification is Level 6, and more than 1154
unit tests pass. These are **assets**. A feature that regresses any of them is a defect,
not a feature.

This document makes the development cycle **institutional**: every PR passes through a
fixed sequence of gates, and **any failing gate blocks the merge** (`Merge = NO`).

---

## The Mandatory Cycle

```
 SPEC
   ↓
 Implementation
   ↓
 Unit Tests
   ↓
 Golden
   ↓
 Fuzz
   ↓
 Stress
   ↓
 Parity
   ↓
 Certification
   ↓
 Merge
```

### 1. SPEC

- Write (or update) the language spec under `wtd/docs/spec/` and an ADR under
  `wtd/docs/compiler/decisions/` (or `wtd/docs/architecture/`) **before** code.
- Every behavioral decision must be recorded: grammar, type rules, ownership effects,
  error codes, interactions with traits/generics/MIR/LLVM/self-host.
- A feature without a spec is rejected at review.

### 2. Implementation

- Implement behind the existing architecture (Arena pipeline first; Legacy parity must
  not regress).
- Keep the compiler self-host-clean: the new feature must not introduce diagnostics in
  `compiler/combined_self_host.sha`.

### 3. Unit Tests

- Each new behavior has unit tests in the relevant module (`src/*_tests.rs`).
- `cargo test --lib` must stay green; parity regression tests stay green.

### 4. Golden

- New goldens under `wtd/tests/golden/` (MIR / LLVM IR / e2e) for each supported shape.
- Update existing goldens only when the spec changed (with a spec citation).
- `certify --fast` enforces golden correctness.

### 5. Fuzz

- Fuzz coverage for the feature: `cargo run --bin xtask -- certify --full` runs the
  1,000,000-program fuzz gate (Level 7 requirement). Local smoke: `SHAHIN_FUZZ_ITERS=1000`.

### 6. Stress

- Stress targets (`long_running_stress`, `quality_stress_projects`, `stress_recursion`)
  must pass. Enforced by `certify --release`.

### 7. Parity

- **The parity gate must read `Legacy 0 / Arena 0 / Gap 0`:**
  ```
  cargo run --bin xtask -- parity-report
  ```
- Enforced on **every PR** by CI. Any nonzero value blocks the merge.

### 8. Certification

- Fast (per PR, no LLVM needed): `cargo run --bin xtask -- certify --fast`
- Release (before tagging): `cargo run --bin xtask -- certify --release` (Level 6+).
- Full (nightly): `cargo run --bin xtask -- certify --full` (fuzz + differential).

### 9. Merge

- A PR may be merged only when all CI gates pass **and** a maintainer has reviewed the
  spec + diff. The PR description must link the SPEC and record the gate results.

---

## CI Gate Map

| Gate | Where | Command | Blocks |
|------|-------|---------|--------|
| Compile all targets | CI `quality` | `cargo check --all-targets` | PR |
| Corruption check | CI `quality` | grep replacement chars in `.sha`/`.wtd` sources | PR |
| Core unit tests | CI `quality` | `cargo test --lib` | PR |
| Parity | CI `parity` | `cargo run --bin xtask -- parity-report` | PR |
| Certification (fast) | CI `certify-fast` | `cargo run --bin xtask -- certify --fast` | PR |
| Environment doctor | Release CI | `cargo run --bin xtask -- doctor` | release |
| Certification (release) | Release CI | `cargo run --bin xtask -- certify --release` | release tag |
| Fuzz + differential | Nightly CI | `cargo run --bin xtask -- certify --full` | nightly |
| Ownership contract | `certify --fast` / `--release` | ownership + invariants checks | PR/release |

Note: `doctor` and `certify --release/--full` require an LLVM 18 toolchain
(`LLVM_SYS_180_PREFIX` set). The fast PR gates do not.

---

## One Feature at a Time

- Feature cycles are sequential. Pick **one** feature, run it through the full cycle to a
  release certificate, then start the next.
- Proposed order (ROADMAP): **Generics (I9.3) → Const Evaluation → Optimizer → Modules →
  Package Manager → LSP → Async**.
- Rationale for Generics first: it exercises the whole architecture — trait system,
  ownership, type inference, monomorphization, MIR, LLVM, and the self-host program.

---

## Feature Cycle Checklist (paste into a PR)

- [ ] SPEC written (spec/ + ADR) and linked
- [ ] Implementation merged behind stable architecture
- [ ] Unit tests added; `cargo test --lib` green
- [ ] Goldens added/updated with spec citation
- [ ] Fuzz smoke passes locally (`SHAHIN_FUZZ_ITERS=1000`)
- [ ] Stress targets green
- [ ] `parity-report`: Legacy 0 / Arena 0 / Gap 0
- [ ] `certify --fast` green
- [ ] `certify --release` green (before release tag)

---

## Related Documents

- `docs/compiler/decisions/ROADMAP.md` — sequenced feature cycles.
- `docs/compiler/ARENA_PARITY.md` / `ARENA_PARITY_COMPLETE.md` — parity ledger.
- `.github/workflows/ci.yml` — the automated gate.
- `STABILITY_CONTRACT.md` (repo root) — language-level stability guarantees.
