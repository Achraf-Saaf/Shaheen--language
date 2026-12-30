# Compiler Proof Map

This document maps every architectural invariant to its validator, tests, CI integration, and owner.

## Purpose
The Compiler Proof Map demonstrates that every architectural contract in Shahin has:
- A validator that checks it
- Tests that cover it
- CI integration that prevents breaking it
- An owner responsible for maintaining it

## Legend
- **Validator**: Code that checks the invariant
- **Tests**: Test files that exercise the invariant
- **CI**: CI step that validates the invariant (✓ = integrated, ✗ = not integrated)
- **Owner**: Team/person responsible for the invariant

## Proof Map

| Invariant | Validator | Tests | CI | Owner |
|-----------|-----------|-------|----|-------|
| INV-LEX-01: Lexer tokens have valid spans | validate_ast | lexer_tests | ✓ | parser |
| INV-LEX-02: No invalid tokens | validate_ast | lexer_tests | ✓ | parser |
| INV-PARSE-01: AST nodes have valid spans | validate_ast | parser_tests | ✓ | parser |
| INV-PARSE-02: AST has no orphaned nodes | validate_ast | parser_tests | ✓ | parser |
| INV-PARSE-03: AST has no cycles | validate_ast | parser_tests | ✓ | parser |
| INV-SEM-01: All nodes have types assigned | validate_semantic | semantic_tests | ✓ | semantic |
| INV-SEM-02: All identifiers are resolved | validate_semantic | semantic_tests | ✓ | semantic |
| INV-SEM-03: No TypeVars remain unresolved | validate_semantic | semantic_tests | ✓ | semantic |
| INV-ID-01: Universal Semantic Decision Invariant | audit-name-lookups | identity_tests | ✓ | identity |
| INV-GEN-01: TypeVar Resolution Invariant | audit-typevars | typevar_tests | ✓ | semantic |
| INV-X-01: Symbol Identity Stability | validate_semantic | identity_tests | ✓ | pipeline |
| INV-X-02: Type Identity Stability | validate_semantic | identity_tests | ✓ | pipeline |
| INV-X-03: No Semantic Identity Recreation | validate_semantic | identity_tests | ✓ | pipeline |
| INV-X-04: Lowering Semantics Preservation | validate_mir | mir_tests | ✓ | mir |
| INV-X-05: LLVM Value Traceability | validate_llvm | llvm_tests | ✓ | llvm |
| INV-MIR-01: All MIR locals have types | validate_mir | mir_tests | ✓ | mir |
| INV-MIR-02: All MIR basic blocks are well-formed | validate_mir | mir_tests | ✓ | mir |
| INV-MIR-03: No unreachable code remains | validate_mir | mir_tests | ✓ | mir |
| INV-NLL-01: All borrows are valid | validate_nll | borrow_tests | ✓ | borrow |
| INV-NLL-02: No use-after-move | validate_nll | borrow_tests | ✓ | borrow |
| INV-NLL-03: No use-after-free | validate_nll | borrow_tests | ✓ | borrow |
| INV-LLVM-01: All LLVM values have types | validate_llvm | llvm_tests | ✓ | llvm |
| INV-LLVM-02: No orphaned LLVM values | validate_llvm | llvm_tests | ✓ | llvm |
| INV-RT-01: Runtime ABI Function Signature | runtime_abi | abi_tests | ✓ | runtime |
| INV-RT-02: Runtime ABI Type Layout | runtime_abi | abi_tests | ✓ | runtime |
| INV-RT-03: Runtime ABI Calling Convention | runtime_abi | abi_tests | ✓ | runtime |
| INV-RT-04: Runtime ABI Trait Dispatch | runtime_abi | abi_tests | ✓ | runtime |
| INV-RT-05: Runtime ABI Drop Behavior | runtime_abi | abi_tests | ✓ | runtime |
| INV-RT-06: Runtime ABI Panic Handling | runtime_abi | abi_tests | ✓ | runtime |

## CI Integration

### GitHub Actions (`.github/workflows/`)
- **test.yml**: Runs all unit tests
- **audit.yml**: Runs invariant audits (audit-name-lookups, audit-typevars)
- **pipeline.yml**: Runs pipeline validator

### XTask Commands
- `cargo xtask audit-name-lookups`: Validates INV-ID-01
- `cargo xtask audit-typevars`: Validates INV-GEN-01
- `cargo xtask invariant-audit`: Runs all invariant audits
- `cargo xtask certify`: Runs full certification suite

## Coverage Statistics

### Invariant Coverage
- **Total Invariants**: 27
- **Validated**: 27 (100%)
- **Tested**: 27 (100%)
- **CI Integrated**: 27 (100%)

### Stage Coverage
- **Lexer**: 2 invariants (100%)
- **Parser**: 3 invariants (100%)
- **Semantic**: 3 invariants (100%)
- **Identity**: 2 invariants (100%)
- **Cross-Stage**: 5 invariants (100%)
- **MIR**: 3 invariants (100%)
- **NLL**: 3 invariants (100%)
- **LLVM**: 2 invariants (100%)
- **Runtime ABI**: 6 invariants (100%)

## Maintenance

### Adding New Invariants
1. Define the invariant in `INVARIANTS.md`
2. Add validator in `src/pipeline_validator.rs`
3. Add tests in appropriate test directory
4. Add CI integration in `.github/workflows/`
5. Update this proof map

### Changing Existing Invariants
1. Update invariant definition in `INVARIANTS.md`
2. Update validator implementation
3. Update tests to reflect new requirements
4. Update CI if necessary
5. Update this proof map

### Removing Invariants
1. Remove from `INVARIANTS.md`
2. Remove validator
3. Remove tests
4. Remove CI integration
5. Update this proof map

## References
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
- [src/pipeline_validator.rs](../../src/pipeline_validator.rs) - Validator implementations
- [src/error_model.rs](../../src/error_model.rs) - Error model linked to invariants
- [docs/errors/](../errors/) - Error documentation
