# Release Readiness Review (RRR)

This document defines the checklist that must be completed before any release tag can be created.

## Release Checklist

### Compiler Core

- [ ] `cargo test` passes (all unit tests)
- [ ] Golden Programs pass (all 4+ programs)
- [ ] Reproducer Suite passes (all reproducers)
- [ ] No open regressions
- [ ] No critical debt
- [ ] MIR Validation passes
- [ ] LLVM Validation passes
- [ ] Runtime Validation passes
- [ ] Exit codes are correct

### Quality Metrics

- [ ] Capability Matrix updated
- [ ] Feature Status updated
- [ ] Coverage Dashboard updated
- [ ] Coverage not decreased from previous release
- [ ] Reliability Score >= previous release

### Documentation

- [ ] Known Debt Registry updated
- [ ] Release notes documented
- [ ] Breaking changes documented
- [ ] New features documented

### Orthogonal Coverage

- [ ] Array + Generic coverage
- [ ] Array + Trait coverage
- [ ] Array + Match coverage
- [ ] Array + Ownership coverage
- [ ] Array + Borrow coverage
- [ ] Array + Struct coverage
- [ ] Array + Enum coverage
- [ ] Array + Loop coverage
- [ ] Array + Recursion coverage
- [ ] Array + Method coverage

### Complexity Metrics

- [ ] Special Cases count <= previous release
- [ ] Fallback paths count <= previous release
- [ ] Architectural TODOs count <= previous release
- [ ] Legacy paths count <= previous release
- [ ] Transitional paths count <= previous release
- [ ] Canonical paths count >= previous release

### Stability Requirements

- [ ] No panics or crashes
- [ ] Memory leaks checked
- [ ] Performance regression checked
- [ ] Security audit (for production releases)

## Production Readiness v1.0 Criteria

No release can be marked as Production Ready v1.0 until all criteria are met:

### Must Have (Blockers)

- [ ] No critical regressions
- [ ] No legacy fallbacks in primary paths
- [ ] All Golden Programs pass
- [ ] All Reproducers pass
- [ ] All E2E tests pass
- [ ] No panics or crashes
- [ ] Exit codes correct
- [ ] Capability Matrix updated
- [ ] Feature Status updated
- [ ] Coverage not decreased from previous release
- [ ] Continuous decrease in complexity (Special Cases, Fallbacks, Transitional Paths)

### Should Have (Important)

- [ ] Orthogonal coverage for major feature interactions
- [ ] Known Debt critical items resolved or documented
- [ ] Performance benchmarks stable
- [ ] Documentation complete

### Nice to Have (Enhancements)

- [ ] Security audit completed
- [ ] Performance improvements
- [ ] Additional Golden Programs
- [ ] Additional Reproducers

## Release Process

1. **Pre-Release Phase**
   - Run full test suite
   - Update all documentation
   - Complete Release Checklist
   - Generate Release Notes

2. **Release Readiness Review**
   - Review all checklist items
   - Verify Production Readiness criteria (if applicable)
   - Approve or reject release

3. **Release Phase**
   - Create release tag
   - Publish release notes
   - Update version numbers
   - Archive release artifacts

4. **Post-Release Phase**
   - Monitor for regressions
   - Collect user feedback
   - Plan next release

## Release Types

### Alpha Release
- Experimental features
- May have known bugs
- No stability guarantees
- For testing only

### Beta Release
- Feature complete
- No critical bugs
- Some edge cases may exist
- API may change

### Stable Release
- All features stable
- No known critical bugs
- API stable
- Production ready

### Production Release
- All Stable criteria met
- Extensive real-world usage
- Performance optimized
- Security audited
- Long-term support commitment

## Release Versioning

Follow Semantic Versioning: MAJOR.MINOR.PATCH

- **MAJOR**: Incompatible API changes
- **MINOR**: New functionality (backwards compatible)
- **PATCH**: Bug fixes (backwards compatible)

## Last Updated
2026-08-03
