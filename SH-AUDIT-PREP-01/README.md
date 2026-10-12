# SH-AUDIT-PREP-01 — Ownership & Language Security Audit Handoff

Prepared: 2026-10-09 (preparation-only; no fixes implemented)
Repository: `A:\wtd` (git root), compiler crate in `A:\wtd\wtd`
Branch: `milestone/i9.3` · HEAD: `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` (2026-09-07)

This package is a **read-only handoff** for an independent, high-capability AI auditor.
It describes where ownership/security authority actually lives, what is enforced on the
shipping path, what is only tested, and what is unproven. It does **not** claim the
language is safe or the ownership system sound.

## What is in this package

| File | Purpose |
|---|---|
| `README.md` | This file — orientation and how to use the package. |
| `ARCHITECTURE.md` | Enforcement flow, production vs. legacy vs. gate paths, trust boundaries, explicit unknowns. |
| `EVIDENCE_MANIFEST.md` | Exact paths, symbols, line ranges, invariants, tests, run commands, limitations. |
| `BASELINE.md` | Baseline command results and the exact pre-existing failures observed before any audit. |
| `AUDITOR_PROMPT.md` | Ready-to-use instructions to start the adversarial audit. |
| `BUNDLE_MANIFEST.txt` | Contents of `bundle/` with sizes and SHA-256. |
| `bundle/` | Source/contracts/tests/fixtures preserving repository-relative paths. |
| `../SH-AUDIT-PREP-01.zip` | Archive of this package (created if zip was available). |

## How to use it

1. Read `ARCHITECTURE.md` first. It is written to prevent the most expensive mistake:
   treating the uncommitted `ownership_gate.rs` as the production authority. It is not
   wired into the compiler.
2. Use `EVIDENCE_MANIFEST.md` to jump straight to enforcement sites and tests. Every
   path in the manifest also exists under `bundle/` (same repository-relative path).
3. Reproduce the environment using the commands in `BASELINE.md`, then confirm the
   baseline failures before creating new adversarial tests.
4. Write new tests; do not edit production source. See `AUDITOR_PROMPT.md` for scope.

## Headline as-built facts (verified against the current tree)

- **The production driver never invokes the Ownership Gate.** `ownership_gate.rs` is
  untracked and declares itself "SOLE production verdict authority". `main.rs` contains
  no reference to `ownership_gate`, `OwnershipForward`, `GateVerdict`, `GateReport`, or
  `pipeline_decision` (grep count 0), no production module constructs `OwnershipForward`,
  and the default pass pipeline does not register the gate. Two production modules do
  reference gate *types* — `semantic_arena.rs` tags move facts with
  `ownership_gate::MoveTransferClass`, and `pass_manager/context.rs` declares the
  `ownership_gate_report` channel — but that channel is written only by the gate and
  never read by the driver.
- **The gate is also broken in isolation:** its own unit battery reports
  **30 passed / 58 failed**, and the subprocess E2E suite `ownership_gate_e2e_halt`
  reports **1 passed / 3 failed** (LLVM present; an LLVM-less shell observed
  0/4). The three failures are the binary never printing `ACCEPT`/`HARD REJECT`
  because the gate never runs — even though later design documents claim the suite
  is green. See `BASELINE.md` §3.3.
- **Two production paths exist**, selected by `--arena` (default = non-arena/legacy):
  - default path enforces ownership via `ownership.rs` (semantic) and
    `borrow_check`/`nll`/`region_inference`/`drop_elaboration` (MIR lowering in
    `ast_to_mir.rs`), with failures fatal in `main.rs` (unless `--force`);
  - `--arena` path runs `ownership_pass::OwnershipPass` but only **prints** its result
    (non-fatal); it does not run borrow_check/nll/drop; `mir_validator` is fatal there.
- **Docs and code disagree about line numbers and status.** Prior design docs cite
  `src/main.rs:845` for the gate and `semantic_arena.rs:3014` for the fact table; the
  current file has the gate absent and the fact table at `semantic_arena.rs:3451`.
  Revalidate every historical claim (this package marks stale citations).
- **Prior audit reports** (`docs/compiler/decisions/OWNERSHIP_GATE_*`) claim closure and
  green suites; the current tree does not reproduce the green gate battery. Whether the
  failures are regressions or the docs were aspirational is for the auditor to determine.

## Package hygiene

- No production source, test, fixture, contract, or existing file was modified. No git
  stage/commit/stash/reset/clean/delete/move was performed.
- The package is new; a pre-creation existence check confirmed `SH-AUDIT-PREP-01/` and
  `SH-AUDIT-PREP-01.zip` did not previously exist.
- The vendored Rust toolchain snapshot `wtd/src/rust-1.94.1/` is **excluded** (it is
  gitignored, is not Shahin source, and contains incidental CI credential *fixtures*).
  It has no bearing on compiler ownership/security.
- Build outputs (`target/`), logs, and scratch files at the repo root were not bundled.
