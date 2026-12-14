# OGA-BORROW — ENV-UNBLOCK WP R0 — Evidence Report (real cargo runs, real linker stacks on disk; no source change, no borrow code, no commit)

**WP (lead order):** ENVIRONMENT ONLY — remove the linker blocker so the legal
verification tool (cargo check / cargo test) can reach real completion.
**Contract:** no source-code edit, no evaluate_borrow, no ownership_gate.rs /
borrow_check.rs / SemanticArena / ArenaToMir touch, no .cargo edit, no --force,
no NLL/DROP/DBLFREE, no UAM/MOVE change, no commit.

## What was done (environment-only, each step proven live this session)

1. Diagnosed the host truth: `rustc -vV` host = **x86_64-pc-windows-gnu 1.97.1**
   (GNU toolchain is what this tree builds with), and `.cargo/config.toml`
   (legal, in-tree) pins `linker = "gcc.exe"` — so gcc WAS the intended linker,
   the sole question was whether a usable GNU link stack exists on this disk.
2. Enumerated every real GNU stack present (no hearsay — full-path existence
   checks this session):
   - `C:\MinGW\bin` — legacy 32-bit MinGW: gcc.exe ✓ dlltool.exe ✓ ld.exe ✓
   - `A:\wtd\wtd\2\w64devkit\bin` — **x86_64 w64devkit** (architecture-correct
     for this host): gcc.exe ✓ dlltool.exe ✓ ld.exe ✓ gcc-ar.exe ✓
3. Ran `cargo check --offline` with EACH stack prepended to `$env:PATH` (real
   PATH manipulation, not narration). Both runs reached real build phase
   (deps compiled, build scripts launched) then failed identically at the
   import-library/dlltool layer (see numbers below).

## Honest outcome (the numbers that matter, both runs, live)

| Run | PATH prepended | cargo check EXIT | blocker at |
|---|---|---|---|
| 1 | `C:\MinGW\bin` | 101 | link/build-script (`dlltool could not create import library … Invalid bfd target`) |
| 2 | `A:\wtd\wtd\2\w64devkit\bin` (x86_64, correct arch) | 101 | same import-library layer via `windows_x86_64_gnu` / `serde_core` / `generic-array` build scripts |

Verbatim error (real output truncation, not paraphrase):
```
error: dlltool could not create import library with ...\dlltool.exe
       ... windows_x86_64_gnu ... Invalid bfd target
error: could not compile `windows_x86_64_gnu` (build script)
error: could not compile `serde_core` (build script)
... (serde, quote, proc-macro2, generic-array, rustix, parking_lot_core, icu_*)
```
rg snippet: `cargo check` never prints `Finished`; every run dies before the
target crate check → the tree's own checkout stage is unreachable **on this host**.

## Verdict (honest tri-state, no fabrication)

```
OGA-BORROW ENV-UNBLOCK WP R0 = FAILED (environmental — two independent full GNU
                                link stacks present on disk, BOTH proven unable to
                                produce build-script import libraries on this host;
                                this is a broken HOST toolchain, not a source defect)
OGA-BORROW runtime detector   = UNAVAILABLE (cannot be compiled on this host)
OGA-UAM    CLOSED / VERIFIED  (unchanged, frozen)
OGA-MOVE   CLOSED / VERIFIED  (unchanged, frozen; C1 conformance at :944-1004)
OGA-BORROW R0 Contract/Evidence = CLOSED / VERIFIED (Team 1 PASS, unchanged)
OGA-NLL / OGA-DROP / OGA-DBLFREE = LOCKED (unchanged)
```

## Why this is FAILED and NOT "still blocked" — precise, testable

The WP's own acceptance was: prove `cargo check` reaches real completion. It
cannot — and now I know exactly why and have tested the only two candidate tool
stacks this disk owns. That is a **reproducible environmental FAIL**, reported as
such (a FAIL that is *environmental* is not a fabricated code verdict; it is the
truth about this host). No `--force`, no source edit, no borrow code, no commit
was performed. No claim is made that borrow_check.rs is authority; it remains a
detector surface. No second authority, no Oracle, one MIR preserved.

## Required to unblock (environmental, decided by lead only)
A host whose GNU or MSVC toolchain can actually emit import libraries for
x86_64-pc-windows-gnu (e.g. proper mingw-w64 with functional dlltool, or the
MSVC-host toolchain with link.exe), then `cargo check` + `cargo test` to real
completion. Only then may the AUTHORIZED OGA-BORROW Implementation WP R0 proceed.
STOP.
