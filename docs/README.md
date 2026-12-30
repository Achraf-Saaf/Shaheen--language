# Shahin Documentation

This directory contains the project's engineering documentation. Use this page as the entry point rather than browsing the directory alphabetically.

## Start here

- [Compiler and language specifications](../spec/README.md) — normative language and compiler contracts.
- [Compiler architecture](architecture/compiler_pipeline.md) — overview of the compiler pipeline.
- [Compiler engineering records](compiler/) — implementation investigations, decisions, evidence, and closure reports.
- [Technical reference archive](reference/) — specifications and engineering documents formerly stored in the repository root.
- [Legacy records](legacy/) — historical records retained for traceability.

## Technical reference index

The files in [reference/](reference/) are kept together in this first organization pass so their existing relative links to one another continue to work. They are grouped here by purpose; no document has been discarded.

### Architecture and compiler design

- [Architecture freeze](reference/ARCHITECTURE_FREEZE.md)
- [Compiler specification](reference/COMPILER_SPECIFICATION.md)
- [Canonical IR specification](reference/CANONICAL_IR_SPECIFICATION.md)
- [AST specification](reference/AST_SPEC.md)
- [Self-hosting frontend specification](reference/SELF_HOSTING_FRONTEND_SPEC.md)

### Language front end

- [Language grammar](reference/LANGUAGE_GRAMMAR.md)
- [Token specification](reference/TOKEN_SPEC.md)
- [Lexer FSM](reference/LEXER_FSM.md)
- [Pratt parser](reference/PRATT_PARSER.md)
- [Diagnostics specification](reference/DIAGNOSTICS_SPEC.md)

### Memory, security, and runtime

- [Memory model](reference/MEMORY_MODEL.md)
- [Safe FFI contract](reference/SAFE_FFI_CONTRACT.md)
- [Security model](reference/SECURITY_MODEL.md)
- [Compiler threat model](reference/COMPILER_THREAT_MODEL.md)
- [Compiler attack surface](reference/COMPILER_ATTACK_SURFACE.md)
- [Trusted computing base](reference/TRUSTED_COMPUTING_BASE.md)
- [Undefined behavior](reference/UNDEFINED_BEHAVIOR.md)
- [Verified runtime](reference/VERIFIED_RUNTIME.md)
- [Security regression suite](reference/SECURITY_REGRESSION_SUITE.md)
- [Zero hidden state](reference/ZERO_HIDDEN_STATE.md)

### Verification and reproducibility

- [Compiler certification](reference/COMPILER_CERTIFICATION.md)
- [Compiler proof map](reference/COMPILER_PROOF_MAP.md)
- [Deterministic build proof](reference/DETERMINISTIC_BUILD_PROOF.md)
- [Reproducible compiler](reference/REPRODUCIBLE_COMPILER.md)
- [Formal stability policy](reference/FORMAL_STABILITY_POLICY.md)
- [C4 certificate](reference/C4_CERTIFICATE.md)

### Engineering plans and milestones

- [Stabilization roadmap](reference/STABILIZATION_ROADMAP.md)
- [Phase 1 correctness plan](reference/PHASE1_CORRECTNESS_PLAN.md)
- [Milestone B28](reference/MILESTONE_B28.md)
- [P0 gate decision B28](reference/P0_GATE_DECISION_B28.md)
- [Boundaries E1/E2/B29](reference/BOUNDARIES_E1_E2_B29.md)
- [C3 RFC](reference/C3_RFC.md)
- [TODO and historical work log](reference/TODO.md)

### Legacy

- [Legacy pipeline reference](reference/legacy_pipeline_reference.md)

## Repository root policy

Keep the root limited to the project entry point, contribution and security policies, license, and files required by build tools. New engineering documents belong under `docs/`; normative language/compiler contracts belong under `spec/`. Do not move source, tests, build scripts, manifests, or generated artifacts as part of documentation cleanup.
