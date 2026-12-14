# Regression Baseline — Shahin Compiler

> Phase F1.5: Official snapshot of current bug/issue counts
> Baseline date: 2026-07-18
> These numbers are frozen. Any increase = CI failure.

---

## Primary Counters

```
Regression:         0   (zero-regression policy)
Compiler Bugs:      0   (confirmed compiler logic errors)
Known Parser Bugs:  2   (parenthesization depth, delimiter tracking)
Known LLVM Bugs:    0   (in codegen/IR emission)
Known MIR Bugs:     1   (corner case in block merge canonicalization)
```

---

## Encoding Issues

```
Encoding Issues:   61   (Windows-1256 corrupted test files)
```

These are NOT compiler bugs. Files were corrupted during encoding conversion.
The `?` character replaced Arabic UTF-8 bytes in file names and contents.
Fix: Convert files back to UTF-8. Tracked as F1.1.

---

## External Failures

```
External Failures:  2   (OS-level or test infrastructure issues)
```

1. **Linker error (`round` symbol)** — Pre-existing MSVC/LLVM toolchain issue. Fixed via `crt_stub/round_stub.s`.
2. **LSP test environment** — LSP integration test requires running `shahin` server which needs specific directory layout.

---

## Self-Host Blockers

```
SelfHost Blockers:  1   (compiler cannot compile itself)
```

- **Manifestation:** 93 parser errors when parsing `combined_self_host.sha`
- **Root cause:** Multiple incomplete features (see `UNSUPPORTED_FEATURES.md`)
- **Not a regression:** Self-host was never achieved

---

## Known Limitations (not bugs)

```
Unsupported Features:  11   (cataloged in UNSUPPORTED_FEATURES.md)
Legacy Registry:       ~91   (cataloged in LEGACY_REGISTRY.md)
```

---

## Test Results (baseline)

```
Tests:   605 passed / 64 failed / 689 total
Pass %:  87.8%
```

### Failure Breakdown

| Category | Count | UF/LEG Reference |
|----------|-------|-----------------|
| Encoding corruption (`?` in files) | 57 | UF-014 + LEGACY |
| Self-host trace tests | 3 | UF-013 |
| Parenthesization/delimiter | 2 | UF-011 |
| Null expression edge case | 1 | UF-012 |
| Signature validator encoding | 1 | UF-014 |

---

## Update Policy

1. Any new regression must be documented with the PR that introduced it
2. Encoding issues can only decrease (fix files), never increase
3. Compiler Bugs counter increments only for confirmed logic errors
4. Known Parser/LLVM/MIR bugs can be reassigned but count must stay flat or decrease
5. Unsupported Features count can only decrease (as features are implemented)
