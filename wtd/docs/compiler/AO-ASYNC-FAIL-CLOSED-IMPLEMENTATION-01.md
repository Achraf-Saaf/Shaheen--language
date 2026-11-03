# AO-ASYNC-FAIL-CLOSED-IMPLEMENTATION-01

Status: **IMPLEMENTED + VERIFIED AT SEMANTIC AND CLI GATES**. Async execution semantics remain unsupported.
Date: 2026-11-03
Branch: `milestone/i9.3`
Base HEAD: `1ed3e1bb` (no commit or push in this continuation)

## 1. Authority and decision

Async/await syntax exists, but future/task typing, suspension lowering, suspension-safe ownership, and drop behavior are not complete. Until those contracts exist, the compiler must reject async constructs. It must never silently replace `await x` with `x`, nor accept async declarations as ordinary synchronous functions.

## 2. Implementation

- Added canonical semantic diagnostic `SEM_UNSUPPORTED_ASYNC = ErrorCode::semantic(25)` (E20025).
- Legacy semantic path rejects async function declarations, `await`, async implementation methods, async struct methods, and async trait methods.
- Arena path rejects async function declarations, async struct methods, async implementation methods, and async trait methods.
- `Node::TraitMethod` now preserves `is_async` from AST conversion through ArenaVisitor dispatch; all visitor implementations were updated.
- AST-to-Arena conversion no longer erases `AwaitExpression` into its operand. It emits a private NUL-prefixed internal marker, which SemanticArena recognizes and rejects before MIR analysis.
- Added regression tests for `await`, async functions, async struct methods, and async trait methods in both semantic paths.

## 3. Evidence

Environment: Windows x86_64 GNU target, repository LLVM 18.1 + w64devkit, writable temporary root `A:\\wtd\\test-tmp`.

| Check | Result |
| --- | --- |
| Focused async tests | 8 passed, 0 failed |
| Focused await tests | 3 passed, 0 failed |
| Full library suite | **1989 passed, 0 failed, 7 ignored** |
| CLI unit suite | **27 passed, 0 failed** |
| `cargo build --bin shahin --target x86_64-pc-windows-gnu` | passed |
| Real CLI fixture, Legacy path | exit 1, E20025 |
| Same fixture, `--arena` path | exit 1, E20025 |

The real CLI fixtures covered `انتظر جلب_بيانات()`, an async function plus async trait method, an async struct method, and an async implementation method. Each was invoked with `--stop-after mir` on Legacy and `--arena`; every path exited 1 with E20025 before MIR. The compiler executable was built for these probes; no target-program executable was produced.

## 4. Exclusions and remaining proof

- This is a fail-closed boundary, **not** an implementation of async/await.
- No future/task runtime, suspension state machine, cancellation model, frame ownership, or async drop semantics are claimed.
- No runtime safety claim is made.
- Continue auditing all async surface forms and ensure the same rejection contract in IDE/LSP diagnostics and every compiler entry point.
- The `--force` path remains diagnostic-only by existing policy; it must never produce an executable.

## 5. Closure disposition

The targeted async/await silent-erasure defect is closed for the tested function, await-expression, struct-method, implementation-method, and trait-method paths. The broader async feature remains **UNSUPPORTED** until a separately approved design and runtime implementation pass ownership, MIR, drop, and execution gates.

Overall project status remains: **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**.
