# Compiler Determinism

## Overview

Compiler determinism means that compiling the **same source code** with the **same compiler version** produces **identical output** at every pipeline stage, every single time. This is critical for:

- **Reproducible Builds**: Verifiable binaries across different machines and CI runs
- **Incremental Compilation**: Cache invalidation based on content hashes, not timestamps
- **Certification**: Proving stage equivalence between old and arena pipelines
- **Debugging**: Distinguishing compiler-induced changes from source changes

## Hash Pipeline

The determinism system records an MD5 hash at each stage of compilation:

```
Source
  │  input_hash
  ▼
Lexer → Parser → AST
  │               │  ast_hash (via program_to_json)
  │               ▼
  │          Normalizer
  │               │  normalized_ast_hash (via program_to_json)
  │               ▼
  │        Semantic Analyzer
  │               │  semantic_hash (sorted HashMap keys)
  │               ▼
  │         AST → MIR
  │               │  mir_hash (Debug format)
  │               ▼
  │       Pass Manager (canonicalize, fold, DCE, copy-prop, GVN, LICM)
  │               │  mir_opt_hash (Debug format)
  │               ▼
  │         MIR → LLVM IR
  │               │  llvm_ir_hash
  │               ▼
  │      llc + gcc → Binary
  │               │  binary_hash (optional)
  │               ▼
```

## DeterminismReport

Each run produces a `DeterminismReport` with 7 hash fields:

```rust
pub struct DeterminismReport {
    pub input_hash: String,
    pub ast_hash: String,
    pub normalized_ast_hash: String,
    pub semantic_hash: String,
    pub mir_hash: String,
    pub mir_opt_hash: String,
    pub llvm_ir_hash: String,
}
```

## How to Run

### Basic test (20 iterations):

```bash
cargo test test_determinism_identical_runs
```

### Custom iteration count:

```bash
DETERMINISM_ITERATIONS=100 cargo test test_determinism_identical_runs
```

### All determinism tests:

```bash
cargo test determinism
```

## Known Determinism Guarantees

| Stage | Status | Notes |
|-------|--------|-------|
| Input → AST | ✅ Deterministic | program_to_json serializes AST deterministically |
| AST → Normalized AST | ✅ Deterministic | Same AST structure → same normalized form |
| Normalized AST → Semantic | ✅ Deterministic | HashMap keys sorted before hashing |
| Semantic → MIR | ✅ Deterministic | MIR uses Vec-based types (no HashMap iteration in output) |
| MIR → Optimized MIR | ✅ Deterministic | Pass manager produces identical output on identical input |
| Optimized MIR → LLVM IR | ✅ Deterministic | LLVM IR string is a deterministic function of MIR + type context |
| LLVM IR → Binary | ⚠ Platform-dependent | Binary differs across OS, architecture, linker version |

## Reproducible Builds (E2.5b)

For byte-identical binaries across platforms, additional constraints are needed:

1. **Deterministic llc flags**: Use `-O2` instead of default (which may vary)
2. **Deterministic linking**: Use `lld` with `--no-rosegment` on Linux
3. **Timestamp stripping**: Strip `.comment` and timestamp sections
4. **File ordering**: Ensure object files are linked in deterministic order
5. **No ASLR**: Build with `-no-pie` for reproducible addresses

Platform-specific notes:
- **Windows**: Binary hashes differ due to PE timestamp fields; strip with `editbin`
- **Linux**: Use `DEBUG_PREFIX_MAP` and `SOURCE_DATE_EPOCH=0`
- **WSL**: Should match Linux when using the same toolchain

## Integration Points

The determinism module hooks into the compilation pipeline at:

- `src/determinism.rs` — Hash infrastructure, DeterminismReport, assert helpers
- `lib.rs` — `pub mod determinism`
- `tests/` — Inline in `determinism::tests`

To add a new stage hash:
1. Add a field to `DeterminismReport`
2. Compute the hash in `run_determinism_pipeline()`
3. Add an assertion in `assert_reports_equal()`
