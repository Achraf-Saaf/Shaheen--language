# AO-P2-S4-JSON-PKG-DEFECT-05 — `--pkg` accepts and ignores trailing/unknown arguments (recorded before fix)

**Slice:** P2 / S4 — packages CLI validation.
**Recorded:** 2026-12-23, before any edit to `src/main.rs`.
**Frozen basis:** `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` §0/§2.
**Probe:** `%TEMP%\s4pkgflags.py`.

## Measured baseline

`validate_cli_args` returns immediately once it sees `--pkg` (after checking
only that the next token is a known subcommand), and the handler indexes fixed
positions without validating the remaining tokens. Measured:

| Invocation | Measured result |
|---|---|
| `shahin --pkg init اسم --unknown-flag` | exit 0, project created |
| `shahin --pkg list extra` | exit 0 |
| `shahin --pkg build extra` | exit 0, compiler ran |
| `shahin --pkg` | exit 2 (already rejected by `required_cli_value`) |
| `shahin --pkg bogus` | exit 2 (already rejected by subcommand allow-list) |

Unknown flags and extra positionals therefore have silent side effects, which
hides typos in scripts and tests.

## Fix direction

Validate the subcommand tail in `--pkg` handling before any side effect:
per-subcommand allowed positional count and flags (`--arena`/`--legacy` only
for build/test, at most one); unknown flag/extra positional exits `2` with a
diagnostic. Keep valid `init`/`add` positional forms working.

Guards: control 13 in `tests/p2_s4_json_pkg_controls.rs` (plus the valid
forms in controls 7–12).
