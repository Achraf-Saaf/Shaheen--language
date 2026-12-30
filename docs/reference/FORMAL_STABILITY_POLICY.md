# Formal Stability Policy

This document defines the formal stability policy for Shahin, specifying versioning and compatibility for Language Spec, Compiler, Runtime, IR, and ABI.

## Versioning Scheme

### Semantic Versioning
Shahin uses semantic versioning: `MAJOR.MINOR.PATCH`

- **MAJOR**: Incompatible changes
- **MINOR**: Backward-compatible additions
- **PATCH**: Backward-compatible bug fixes

### Component Versions
Each component has its own version:
- **Language Spec**: `LS-MAJOR.MINOR.PATCH`
- **Compiler**: `C-MAJOR.MINOR.PATCH`
- **Runtime**: `R-MAJOR.MINOR.PATCH`
- **IR**: `IR-MAJOR.MINOR.PATCH`
- **ABI**: `ABI-MAJOR.MINOR.PATCH`

## Stability Guarantees

### 1. Language Spec Stability

#### INV-STAB-01: Language Spec Stability
- **Guarantee**: Language spec is stable within major version
- **Scope**: Syntax, semantics, type system
- **Breaking Changes**: Require major version bump
- **Status**: Stable (LS-1.0.0)

#### Compatibility Rules
- **LS-1.x → LS-1.y**: Backward compatible (y > x)
- **LS-1.x → LS-2.0**: May be incompatible
- **LS-2.0 → LS-1.x**: Incompatible

### 2. Compiler Stability

#### INV-STAB-02: Compiler Stability
- **Guarantee**: Compiler is stable within major version
- **Scope**: Compilation behavior, error messages
- **Breaking Changes**: Require major version bump
- **Status**: Stable (C-1.0.0)

#### Compatibility Rules
- **C-1.x → C-1.y**: Backward compatible (y > x)
- **C-1.x → C-2.0**: May be incompatible
- **C-2.0 → C-1.x**: Incompatible

### 3. Runtime Stability

#### INV-STAB-03: Runtime Stability
- **Guarantee**: Runtime is stable within major version
- **Scope**: Runtime behavior, ABI
- **Breaking Changes**: Require major version bump
- **Status**: Stable (R-1.0.0)

#### Compatibility Rules
- **R-1.x → R-1.y**: Backward compatible (y > x)
- **R-1.x → R-2.0**: May be incompatible
- **R-2.0 → R-1.x**: Incompatible

### 4. IR Stability

#### INV-STAB-04: IR Stability
- **Guarantee**: IR is stable within major version
- **Scope**: MIR instruction set, semantics
- **Breaking Changes**: Require major version bump
- **Status**: Stable (IR-1.0.0)

#### Compatibility Rules
- **IR-1.x → IR-1.y**: Backward compatible (y > x)
- **IR-1.x → IR-2.0**: May be incompatible
- **IR-2.0 → IR-1.x**: Incompatible

### 5. ABI Stability

#### INV-STAB-05: ABI Stability
- **Guarantee**: ABI is stable within major version
- **Scope**: Function calling convention, type layout
- **Breaking Changes**: Require major version bump
- **Status**: Stable (ABI-1.0.0)

#### Compatibility Rules
- **ABI-1.x → ABI-1.y**: Backward compatible (y > x)
- **ABI-1.x → ABI-2.0**: May be incompatible
- **ABI-2.0 → ABI-1.x**: Incompatible

## Version Coordination

### Version Matrix

| Component | Version | Dependencies |
|-----------|---------|--------------|
| Language Spec | LS-1.0.0 | None |
| Compiler | C-1.0.0 | LS-1.0.0, IR-1.0.0 |
| Runtime | R-1.0.0 | ABI-1.0.0 |
| IR | IR-1.0.0 | LS-1.0.0 |
| ABI | ABI-1.0.0 | LS-1.0.0, R-1.0.0 |

### Version Update Rules

#### Language Spec Update
- **LS-1.0.0 → LS-1.0.1**: Patch fix, no breaking changes
- **LS-1.0.0 → LS-1.1.0**: Minor addition, backward compatible
- **LS-1.0.0 → LS-2.0.0**: Major change, may be incompatible

#### Compiler Update
- **C-1.0.0 → C-1.0.1**: Patch fix, no breaking changes
- **C-1.0.0 → C-1.1.0**: Minor addition, backward compatible
- **C-1.0.0 → C-2.0.0**: Major change, may be incompatible

#### Runtime Update
- **R-1.0.0 → R-1.0.1**: Patch fix, no breaking changes
- **R-1.0.0 → R-1.1.0**: Minor addition, backward compatible
- **R-1.0.0 → R-2.0.0**: Major change, may be incompatible

#### IR Update
- **IR-1.0.0 → IR-1.0.1**: Patch fix, no breaking changes
- **IR-1.0.0 → IR-1.1.0**: Minor addition, backward compatible
- **IR-1.0.0 → IR-2.0.0**: Major change, may be incompatible

#### ABI Update
- **ABI-1.0.0 → ABI-1.0.1**: Patch fix, no breaking changes
- **ABI-1.0.0 → ABI-1.1.0**: Minor addition, backward compatible
- **ABI-1.0.0 → ABI-2.0.0**: Major change, may be incompatible

## Deprecation Policy

### Deprecation Process
1. **Announce**: Deprecation announced in release notes
2. **Grace Period**: Minimum 2 minor versions (6 months)
3. **Remove**: Deprecated feature removed after grace period

### Deprecation Example
- **LS-1.0.0**: Feature X introduced
- **LS-1.1.0**: Feature X deprecated
- **LS-1.2.0**: Feature X still available (warning)
- **LS-2.0.0**: Feature X removed

## Compatibility Testing

### Test Suite
- **Golden Programs**: Test backward compatibility
- **Reproducer Suite**: Test bug fixes
- **Security Regression**: Test security fixes

### Compatibility Matrix
- **LS-1.0.0 + C-1.0.0 + R-1.0.0**: ✓ Compatible
- **LS-1.1.0 + C-1.0.0 + R-1.0.0**: ✓ Compatible
- **LS-2.0.0 + C-1.0.0 + R-1.0.0**: ✗ Incompatible

## Release Policy

### Release Cadence
- **Major Releases**: Annually (or when breaking changes needed)
- **Minor Releases**: Quarterly (or when features added)
- **Patch Releases**: As needed (for bug fixes)

### Release Gates
- **All tests pass**: ✓
- **All audits pass**: ✓
- **Compatibility verified**: ✓
- **Documentation updated**: ✓

### Release Process
1. **Prepare**: Update version numbers
2. **Test**: Run full test suite
3. **Audit**: Run all audits
4. **Verify**: Verify compatibility
5. **Document**: Update documentation
6. **Release**: Publish release

## References
- [COMPILER_SPECIFICATION.md](COMPILER_SPECIFICATION.md) - Compiler specification
- [TRUSTED_COMPUTING_BASE.md](TRUSTED_COMPUTING_BASE.md) - Trusted Computing Base
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
