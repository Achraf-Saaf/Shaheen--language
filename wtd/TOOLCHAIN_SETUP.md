# Toolchain setup for local builds and tests

## Required toolchains

- LLVM (clang) with `bin/lld-link.exe`, `bin/llvm-mc.exe`, `bin/llvm-lib.exe`.
- w64devkit (gcc) for program-execution tests.

## Layout

Place the toolchains under the `wtd/` directory:

```
wtd/
  clang+llvm-<version>-x86_64-pc-windows-msvc/
  w64devkit/
```

Both folders are gitignored.

## Setup

From the `wtd/` directory, run once per shell:

```
source ./setup_env.sh
```

This sets `SHAHIN_LLVM_PREFIX` to the LLVM toolchain.

## Build and test

```
cargo build
cargo test
```

## Notes

- `setup_env.sh` (or `setup_env.ps1` on PowerShell) detects the toolchains automatically.
- Program-execution tests need w64devkit on `PATH`; `setup_env.sh` adds it.
- LLVM 18 is not required; LLVM 23.1.7 works.