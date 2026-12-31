# Contributing to Shahin

## Encoding Policy

All source files in `src/`, `tests/`, and `stdlib/` **MUST** be valid UTF-8.

### What is forbidden

- Any file containing 3+ consecutive `?` (0x3F) bytes that are NOT Rust `?` operators.
  This is the signature of corrupted Arabic UTF-8 text.
- PowerShell `Set-Content` without `-Encoding UTF8`.

### File writing rules

| Language | Rule |
|----------|------|
| Rust     | Use `std::fs::write` or `BufWriter` (always UTF-8) |
| Python   | Always use `encoding="utf-8"` in `open()` |
| PowerShell | Use `-Encoding UTF8` with `Set-Content`, `Out-File`, `Add-Content` |

### CI

Before committing, run:

```bash
python tools/encoding_guard.py --ci
```

This scans all tracked `.rs` and `.sh` files for possible encoding corruption.
If it fails, **do not commit** — fix the corruption first.

## Language Dictionary

The official language dictionary is at `docs/language_dictionary.json`.
This is the single source of truth for Shahin keywords, built-in types,
and common Arabic words used in the codebase.

**Never** add Arabic words to source files unless they exist in this dictionary.
If you need a new word, add it to the dictionary first.

## Corruption Recovery Protocol

Any data corruption incident must follow these stages:

1. **Detection** — identify the problem
2. **Classification** — classify corruption type (E1–E5)
3. **Evidence Collection** — raw bytes, offsets, hex dumps
4. **Repair Plan** — determine fix method
5. **Validation** — verify correctness after fix
6. **Prevention** — add CI guard

All corruption incidents are documented in `docs/forensics/`.

## Coding Standards

(Coming soon)
