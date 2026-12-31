# Shahin Compiler Stability Guarantees

**Version:** 1.0  
**Date:** July 2026  
**Status:** Stable

---

## Overview

This document defines the stability guarantees provided by the Shahin Compiler version 1.x. These guarantees ensure that code written for Shahin 1.x will continue to compile and run correctly across minor version updates within the 1.x series.

---

## Guaranteed Stable APIs

### Language Syntax

The following language syntax elements are **guaranteed stable** for Shahin 1.x:

- **Keywords:** `متغير`, `داله`, `إذا`, `والا`, `بينما`, `لـ`, `كسر`, `استمر`, `ارجع`, `عدد`, `نص`, `منطقي`, `كـ`, `هيكل`, `تطبيق`, `صنف`, `واجهة`
- **Operators:** `+`, `-`, `*`, `/`, `%`, `==`, `!=`, `<`, `>`, `<=`, `>=`, `=`, `&`, `*`, `->`
- **Delimiters:** `{}`, `[]`, `()`, `;`, `,`, `.`
- **Comments:** `//` for single-line, `/* */` for multi-line
- **String literals:** `"..."` for regular strings
- **Number literals:** Decimal, hexadecimal, binary formats

**Breaking changes to syntax will require a major version bump (2.0).**

### Type System

The following type system features are **guaranteed stable**:

- **Built-in types:** `عدد` (integer), `نص` (string), `منطقي` (boolean), `قائمة` (list), `خريطة` (map)
- **Type annotations:** `: نوع` syntax
- **Type casting:** `كـ_عدد()`, `كـ_نص()`, etc.
- **Optional types:** `بعض(T)`, `لا_شئ`
- **Reference types:** `&T`, `&mut T`

**New types may be added in minor versions, but existing types will not change.**

### Ownership System

The ownership system is **guaranteed stable**:

- **Ownership rules:** Move semantics, borrow checker rules
- **Lifetimes:** Non-lexical lifetimes (NLL) behavior
- **Borrowing:** `&` for shared borrows, `&mut` for mutable borrows
- **Copy vs Move:** Copy trait behavior for primitive types

**Ownership semantics will not change in 1.x.**

### MIR Format

The Mid-level Intermediate Representation (MIR) format is **guaranteed stable**:

- **MIR structure:** Basic blocks, terminators, places, rvalues
- **MIR opcodes:** Core instruction set
- **MIR serialization:** JSON format for MIR dumps

**New MIR optimizations may be added, but the core format will remain stable.**

### Package Format

The package format is **guaranteed stable**:

- **Manifest format:** `shahin.toml` structure
- **Lock file format:** `shahin.lock` structure
- **Package layout:** `src/`, `target/`, `stdlib/` directories

**New fields may be added to manifests, but existing fields will not change.**

### ABI

The Application Binary Interface (ABI) is **guaranteed stable**:

- **Struct layout:** Field ordering and padding
- **Enum layout:** Tagged union representation
- **Alignment:** Default alignment rules
- **Name mangling:** Symbol naming convention
- **Calling convention:** Function call ABI

**ABI changes will require a major version bump.**

### Diagnostics Format

The diagnostics format is **guaranteed stable**:

- **Error codes:** E1xxx, E2xxx, E3xxx, E4xxx, E5xxx, W1xxx
- **Severity levels:** error, warning, note, help
- **Diagnostic structure:** code, message, spans, labels, suggestions
- **JSON output format:** Schema for machine-readable diagnostics

**New error codes may be added, but existing codes will not change.**

### Tooling API

The public compiler API is **guaranteed stable**:

```rust
// Stable API for programmatic compilation
pub struct Compiler {
    pub fn new() -> Self;
    pub fn parse(&mut self, source: &str) -> Result<AST, Error>;
    pub fn semantic(&mut self, ast: &AST) -> Result<CheckedAST, Error>;
    pub fn mir(&mut self, ast: &CheckedAST) -> Result<MIR, Error>;
    pub fn optimize(&mut self, mir: &mut MIR);
    pub fn emit_ir(&mut self, mir: &MIR) -> Result<String, Error>;
    pub fn emit_object(&mut self, mir: &MIR) -> Result<Vec<u8>, Error>;
    pub fn emit_library(&mut self, mir: &MIR) -> Result<Vec<u8>, Error>;
}
```

**New methods may be added, but existing methods will maintain their signatures.**

---

## Unstable / Experimental Features

The following features are **explicitly unstable** and may change without notice:

### Experimental Effects

- Effect system implementation
- Algebraic effects and handlers

### Coroutines

- Coroutine syntax and semantics
- Async/await implementation

### Reflection

- Runtime type information
- Dynamic dispatch mechanisms

### Advanced Ownership

- Higher-ranked trait bounds
- Existential types
- Generic associated types

**These features should not be used in production code.**

---

## Versioning Policy

### Semantic Versioning

Shahin follows semantic versioning (SemVer):

- **MAJOR (x.0.0):** Breaking changes to stable APIs
- **MINOR (1.x.0):** New features, backward-compatible changes
- **PATCH (1.0.x):** Bug fixes, performance improvements

### Stability Timeline

- **1.0.x:** Stable release with guarantees above
- **1.1.x:** May add new features, but no breaking changes
- **2.0.0:** May include breaking changes with migration guide

### Deprecation Policy

- Deprecated features will be marked in documentation
- Deprecated features will remain for at least one minor version
- Removal of deprecated features requires a major version bump

---

## Migration Guide

When a breaking change is introduced in a major version:

1. **Documentation:** Detailed migration guide will be provided
2. **Automated tools:** Migration tools will be provided where possible
3. **Grace period:** Previous major version will be supported for 6 months
4. **Communication:** Breaking changes will be announced 3 months in advance

---

## Quality Gates

Before a 1.0 release, the following must be satisfied:

- [x] Parser / Semantic analysis stable
- [x] Ownership system stable
- [x] MIR format stable
- [x] SSA + MemorySSA stable
- [x] Alias Analysis stable
- [x] Escape Analysis stable
- [x] Pass Manager stable
- [x] Optimizer stable
- [x] LLVM Backend stable
- [x] Golden Tests passing
- [x] Conformance Suite complete
- [x] Compiler Contract defined
- [x] Diagnostics Engine stable
- [x] Error Recovery implemented
- [x] Language Server Protocol (LSP) stable
- [x] Package Manager stable
- [x] Incremental Compilation stable
- [x] Parallel Compilation stable
- [x] Self-host infrastructure ready
- [x] Bootstrap verification passing
- [x] Stability Contract defined

---

## Commitments

### For Users

We commit to:

1. **No breaking changes** in 1.x minor versions
2. **Clear documentation** for all stable APIs
3. **Migration support** for major version changes
4. **Performance improvements** without breaking changes
5. **Security updates** for all supported versions

### For Contributors

We commit to:

1. **Review process** for all changes to stable APIs
2. **Test coverage** for all stable features
3. **Documentation updates** for API changes
4. **Deprecation notices** for removals
5. **Backward compatibility** checks

---

## Contact

For questions about stability guarantees:

- **Documentation:** [docs.shahin-lang.org](https://docs.shahin-lang.org)
- **Issues:** [github.com/shahin-lang/shahin/issues](https://github.com/shahin-lang/shahin/issues)
- **Discussions:** [github.com/shahin-lang/shahin/discussions](https://github.com/shahin-lang/shahin/discussions)

---

**This contract is effective as of Shahin Compiler version 1.0.0 and remains in effect until version 2.0.0.**
