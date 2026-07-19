# Compiler Constitution

This document defines the immutable principles that govern the Shahin compiler project. These principles are not subject to change and must be followed for the lifetime of the project, regardless of personnel changes or feature additions.

## PREAMBLE

The Shahin compiler is not merely a language implementation, but a professional compiler platform built on engineering excellence, reliability, and systematic quality. This constitution establishes the foundational principles that ensure the compiler remains trustworthy, maintainable, and capable of long-term evolution.

## ARTICLE 1: Compiler Reliability

### Section 1.1: Zero User-Induced Crashes
The compiler shall never crash due to user code, regardless of how malformed or invalid the input may be. Any program that causes the compiler to panic, ICE, or crash is a violation of this constitution.

**Enforcement:** 
- Zero tolerance for user-reachable ICE (P0)
- All user input must produce proper diagnostics, never crashes
- Violations trigger immediate Quality Gate failure

### Section 1.2: Reliability Budget
The compiler operates under a strict reliability budget with zero allowances:

**Reliability Budget:**
- Allowed Compiler Crashes: 0
- Allowed Wrong LLVM Output: 0
- Allowed Wrong Diagnostics: 0
- Allowed Regressions: 0

**Consequences:** Exceeding this budget halts all feature development until reliability is restored.

## ARTICLE 2: Feature Development Standards

### Section 2.1: Specification Requirement
Every feature must have a formal specification before implementation begins. The specification must define:
- Syntax and semantics
- Error conditions
- Edge cases
- Interaction with existing features

### Section 2.2: Test Coverage
Every feature must have comprehensive test coverage including:
- Positive test cases (valid usage)
- Negative test cases (invalid usage)
- Edge cases and boundary conditions
- Integration tests with other features

### Section 2.3: Certification
No feature is considered complete until it achieves certification status:
- Specification reviewed and approved
- Tests passing with 100% coverage
- Zero regressions
- Documentation complete

## ARTICLE 3: Single Source of Truth

### Section 3.1: No Duplicate Implementations
There shall be exactly one canonical implementation for each compiler concept:
- One type resolver
- One keyword handler
- One builtin handler
- One diagnostic system
- One AST representation (Arena)
- One MIR representation

### Section 3.2: Elimination of Legacy
Legacy components may only be removed when:
- The replacement has 95% certification coverage
- Cross-pipeline validation passes 100% on supported features
- All dependent code has been migrated
- Regression tests confirm equivalent behavior

## ARTICLE 4: Quality Gates

### Section 4.1: Confidence Index Protection
No commit shall be merged if it reduces the Compiler Confidence Index. The Confidence Index is the official project metric and takes precedence over all other metrics.

### Section 4.2: Commit-Level Quality Gates
Every commit must pass the following quality gates:
- ICE count must not increase
- Confidence Index must not decrease
- Regressions must be zero
- New warnings must be zero
- Determinism must pass

### Section 4.3: Gate Authority
Quality gates are enforced automatically and cannot be overridden by developers. Only the Technical Director may authorize exceptions, and such exceptions must be documented and time-limited.

## ARTICLE 5: Error Architecture

### Section 5.1: Unified Error System
All compiler stages must use the unified error architecture:
```
CompilerError
├── LexError
├── ParseError
├── SemanticError
├── MirError
├── BackendError
├── InternalCompilerError
└── Warning
```

### Section 5.2: No Primitive Error Returns
Compiler stages shall not return:
- `panic!` (except for true invariants with ICE)
- `String` error messages
- `bool` error indicators
- `Option` for error conditions
- `expect()` in user-reachable code

### Section 5.3: Error Propagation
Errors must propagate through the compilation pipeline with full context:
- Source location (span)
- Stage where error occurred
- Suggested fixes
- Related errors

## ARTICLE 6: ICE Resolution Standards

### Section 6.1: Root Cause Analysis
Every ICE must have documented root cause analysis:
- Which invariant was violated (see INVARIANTS.md)
- Why the violation occurred
- How the fix prevents recurrence

### Section 6.2: Regression Testing
Every ICE resolution must include a regression test that:
- Reproduces the original ICE condition
- Verifies the fix
- Prevents future regressions

### Section 6.3: Engineering Documentation
ICE fixes must document:
- The engineering decision behind the fix
- Alternative approaches considered
- Why this approach was chosen

## ARTICLE 7: Risk Management

### Section 7.1: Risk Burn-Down
Project success is measured by rate of risk reduction, not feature addition. Primary metrics:
- ICE count reduction rate
- Confidence Index improvement rate
- Legacy component removal rate

### Section 7.2: Technical Debt
Technical debt is tracked and managed:
- All debt items are documented
- Debt reduction is prioritized over new features
- Debt accumulation triggers quality gate failure

## ARTICLE 8: Testing and Validation

### Section 8.1: Compiler Fuzzing
After Gate 1 completion, the compiler must undergo fuzzing:
- Generate 100,000+ valid programs
- Generate 100,000+ invalid programs
- Measure: crashes, ICE, wrong diagnostics, wrong LLVM, timeouts
- Goal: 1,000,000 programs with 0 crashes

### Section 8.2: Determinism
Compilation must be deterministic:
- Same input → same output every time
- No random behavior in compilation
- Reproducible builds across platforms

## ARTICLE 9: Documentation Standards

### Section 9.1: Living Documentation
Documentation is maintained alongside code:
- INVARIANTS.md: Compiler invariants
- COMPILER_CONSTITUTION.md: This document
- ICE_REGISTRY: Live ICE tracking
- KPI reports: Weekly quality metrics

### Section 9.2: Documentation Updates
Documentation updates are part of every change:
- New features require updated documentation
- ICE fixes require invariant updates if needed
- Architecture changes require updated diagrams

## ARTICLE 10: Governance

### Section 10.1: Technical Director Authority
The Technical Director has final authority over:
- Quality gate exceptions
- Constitution amendments
- Major architectural decisions
- Feature prioritization

### Section 10.2: Amendment Process
This constitution may only be amended by:
- Formal proposal from Technical Director
- Review period of at least one week
- Consensus from core team
- Documentation of rationale

## ARTICLE 12: Public API Error Standards

### Section 12.1: Unified Error Types
Every public API in the compiler must return a unified error type (CompilerError or equivalent). Public APIs shall not:
- Leak `panic!` to users
- Leak `unwrap()` to users
- Return unstructured `String` error messages
- Return `bool` error indicators
- Return `Option` for error conditions
- Use `expect()` in user-reachable code

### Section 12.2: Error Context
All errors returned from public APIs must include:
- Error code (SHA-XXXNNN format)
- Human-readable message in Arabic
- Source location (span) when applicable
- Suggested fixes when possible
- Related errors for context

### Section 12.3: Error Recovery
Public APIs must indicate whether errors are recoverable:
- Recoverable errors: Allow continuation with partial results
- Non-recoverable errors: Require user intervention
- Fatal errors: Terminate compilation with ICE report

## ARTICLE 11: Long-Term Vision

### Section 11.1: Professional Compiler Platform
Shahin is built as a professional compiler platform, not a hobby project. The goal is to compete on engineering quality with established compilers (LLVM, Rust, Swift).

### Section 11.2: Language Ecosystem
Beyond the compiler, the project aims to build a complete language ecosystem:
- `sha fmt`: Formatter
- `sha test`: Test runner
- `sha bench`: Benchmarking
- `sha package`: Package manager
- `sha doctor`: Project diagnostics
- `sha docs`: Documentation generator
- `sha ai`: AI-assisted development

### Section 11.3: Arabic-First Design
Arabic is the primary language, not a translation:
- Arabic keywords and syntax are native
- Error messages in Arabic
- Documentation in Arabic
- Cultural considerations in language design

## RATIFICATION

This constitution is ratified on July 19, 2026, and shall govern the Shahin compiler project indefinitely. All team members are required to understand and adhere to these principles.

**Technical Director:** Ashraf Sana
**Date:** 2026-07-19
