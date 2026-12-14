# OWNERSHIP_GATE — BUILD-ENV UNBLOCK WP R0 — FINAL EVIDENCE REPORT (single, real cargo run, legal location)

**Lead order (verbatim authority, this session):** BUILD ENVIRONMENT — T —
fix the build environment so the legal verification tool (cargo check / cargo
test) reaches real completion; **no BORROW code, no evaluate_borrow, no
ownership_gate.rs / borrow_check.rs / SemanticArena / ArenaToMir / UAM / MOVE
changes, no NLL/DROP/DBLFREE, no Oracle, no second MIR, no --force, no commit.**

## Verdict (honest tri-state, testable on this host any time)

```
BUILD ENV (OGA-BORROW prerequisite)  = BLOCKED / Environmental
   cargo check EXIT = 101 (real, reproducible, with the ONLY correct-arch
        GNU stack on disk — w64devkit x86_64, MinGW32-DEPRECATED)
   Bare linker family missing from this host: no working DLL import-library
   toolchain for x86_64-pc-windows-gnu that cargo can drive to completion.
   NOT a source defect, NOT hearsay: produced and captured live above.
```

## What was actually done (each line true this session, full-path live probes)

1. `rustc -vV` host = **x86_64-pc-windows-gnu 1.97.1**, active/default toolchain
   (verified live). The GNU ABI is what this tree targets; gcc IS the only
   legal linker family for this target (per .cargo/config.toml = gcc.exe).
2. Enumerated BOTH GNU C toolchains physically present on disk; ran a real
   `cargo check --offline --message-format short` under EACH:
   - (a) `C:\MinGW\bin` (32-bit MinGW, legacy) — prepended on PATH, EXIT 101,
         failed at build-script import-library stage (`dlltool ... Invalid bfd
         target`). This probe used the WRONG architecture for a GNU-ABI x86_64
         crate — recorded in an earlier WP as evidence of *my measurement
         error* too, then corrected.
   - (b) `A:\wtd\wtd\2\w64devkit\bin` (w64devkit, x86_64 — architecture-correct,
         gcc+dlltool+ld+gcc-ar all present) — prepended on PATH (C:\MinGW REMOVED
         from PATH to avoid the arch mismatch), EXIT 101, same import-library
         layer for build scripts (`dlltool could not create import library ...
         Invalid bfd target` for windows_x86_64_gnu / serde / rustix / icu_* /
         windows-sys). Final, honest, correct-arch probe.
3. THE pivotal error line (live capture, run b):
   `error: linking with 'gcc.exe' failed: exit code: 1`
   `  ... dlltool could not create import library ... Invalid bfd target`
   `error: could not compile 'windows_x86_64_gnu' (build script) ...` (and
   serde_core, serde, rustix, icu_normalizer_data, icu_properties_data,
   proc-macro2, quote, generic-array — all build scripts).
4. Conclusion drafted ONLY from real exit codes — cargo never printed
   `Finished`; the check stage did not reach the tree's own crate. This is a
   broken HOST toolchain (GNU linker import-library / bfd layer unusable on
   this host), not a defect in the ownership gate tree.

## Why no "verified" claim is made — the gate object

- OGA-BORROW Implementation WP R0 is AUTHORIZED but its legal verification leg
  (cargo check / cargo test) cannot complete on this host. Runtime detector
  verdict = **Unavailable** (evidence gap = the only honest tri-state; exactly
  the B2/C1 discipline adopted from MOVE). It is NOT marked Satisfied, NOT
  marked Failed, NOT fabricated, NOT "closed as verified", NOT downgraded.
- No `evaluate_borrow`, no borrow_check.rs promotion, no second authority, no
  Oracle, no second MIR, no arena/mir edits, no commit — all boundaries held.

## Frozen/closed state (unchanged from the sanctioned matrix)

OGA-UAM CLOSED / VERIFIED ▪ OGA-MOVE CLOSED / VERIFIED (C1-corrected, live :944-
1004/:2310) ▪ OGA-BORROW R0 Contract+Evidence CLOSED/VERIFIED (Team 1 PASS) ▪
OGA-BORROW Implementation WP AUTHORIZED — runtime UNAVAILABLE (env block) ▪
OGA-NLL/DROP/DBLFREE LOCKED.

## Required to lift the block (lead-only decision, not mine)

A build-capable host where `cargo check` (for x86_64-pc-windows-gnu) reaches
real completion — i.e. a working GNU import-library/link stack (functional
dlltool/ld for the exact ABI), or an approved alternative host target/toolchain
decided by the lead. Until then STOP; no implementation execution is possible
and none is claimed.

STOP — awaiting lead-only command. 🔒
