# AO-P2-S4-JSON-PKG-DEFECT-04 — `--pkg build`/`--pkg test` ignore `--arena` (recorded before fix)

**Slice:** P2 / S4 — packages / route parity.
**Recorded:** 2026-12-23, before any edit to `src/main.rs`.
**Frozen basis:** `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` §0/§2.
**Probes:** `src/main.rs` inspection and `%TEMP%\s4route.py`.

## Measured baseline

In `src/main.rs` the `--pkg` branch builds the child compiler command as:

```rust
let status = std::process::Command::new(&exe).arg(&entry).status()...
```

and for tests:

```rust
let status = std::process::Command::new(&exe).arg(test_file).status()...
```

Neither child receives `--arena` (nor any route argument). A direct probe
confirmed the observable route difference: `shahin --stop-after mir m.sha`
contains no Arena marker while `shahin --arena --stop-after mir m.sha` prints
the Arena analysis/lowering marker. Thus a user running
`shahin --pkg build --arena` or `shahin --pkg test --arena` silently gets the
Legacy route; both S4 route controls cannot be exercised through the package
CLI.

## Fix direction

Accept `--arena` (and explicit `--legacy`) after `--pkg build` / `--pkg test`,
put the selected route flag on the child compiler invocation, and reject
unknown/duplicate route flags with exit `2`. The Arena marker becomes an
assertable outcome of `--pkg build --arena` and `--pkg test --arena`.

Guards: controls 9, 11 and 13 in `tests/p2_s4_json_pkg_controls.rs`; mutation
`p2s4-pkg-route-arena-not-propagated`.
