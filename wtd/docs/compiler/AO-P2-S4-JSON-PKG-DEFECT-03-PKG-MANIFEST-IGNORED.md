# AO-P2-S4-JSON-PKG-DEFECT-03 — `--pkg build`/`--pkg test` ignore missing or malformed manifest (recorded before fix)

**Slice:** P2 / S4 — packages / multi-file gate.
**Recorded:** 2026-12-23, before any edit to `src/main.rs`.
**Frozen basis:** `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` §0/§2.
**Probe:** `%TEMP%\s4pkg_defects.py`.

## Measured baseline

- Malformed manifest `[package\nname = "broken"\n` with `src/main.sha`:
  `shahin --pkg build` exits `0`, compiles the program and prints
  `BUILT_DESPITE_BAD_MANIFEST`.
- Same malformed manifest with `tests/a.sha`: `shahin --pkg test` exits `0`
  and reports `النتيجة: 1 ناجح، 0 فاشل`.
- No `shahin.toml` at all but `src/main.sha` present:
  `shahin --pkg build` exits `0`, compiles and runs `BUILT_NOMANI`.

Cause: `--pkg build` reads the manifest with `.ok()` and falls back to the
default entry; `--pkg test` never loads the manifest. `--pkg test` also does
not validate that the project manifest is readable at all.

## Fix direction

Both build and test load and parse `shahin.toml` first and fail closed with
exit `1` and a diagnostic when it is missing or malformed. Build resolves its
entry from the validated manifest (`[shahin.binary].path` or `src/main.sha`).
No silent fallback to a source path without a manifest.

Guards: controls 10 and 12 in `tests/p2_s4_json_pkg_controls.rs`; mutation
`p2s4-pkg-build-ignores-manifest`.
