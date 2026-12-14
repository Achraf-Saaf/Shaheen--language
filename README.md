# شاهين | Shaheen

**An Arabic-native programming language and compiler.**

Shahin is an Arabic-native programming-language project with a unified compiler architecture, explicit safety foundations, and interoperability with established software ecosystems.

> **Development status:** Shahin is experimental and under active development. The compiler and its ownership/security guarantees are not production-ready. Do not use it for safety-critical or security-sensitive production workloads.

## Repository scope

This repository contains the language and compiler project only:

- src/ — compiler implementation.
- compiler/ — self-hosting compiler sources and implementation assets.
- tests/ — compiler, language, regression, and verification tests.
- spec/ and root specifications — language and compiler contracts.
- docs/ — architecture, engineering records, verification evidence, and design decisions.
- examples/ — language examples.
- tools/ — development and verification tools.
- fuzz/ — fuzzing assets.

The website and unrelated site/deployment files are intentionally maintained separately.

## Windows development setup

Requirements: Rust stable MSVC toolchain, Visual Studio C++ Build Tools, Windows SDK, and LLVM 18.1.

From the repository root, prepare the native toolchain and run checks:

    Set-ExecutionPolicy -Scope Process Bypass
    .\setup_env.ps1
    cargo check --locked --all-targets
    cargo test --locked --all --no-fail-fast

If either native toolchain is installed outside the workspace, set SHAHIN_LLVM_PREFIX to the LLVM root and SHAHIN_W64DEVKIT to the w64devkit root before running setup_env.ps1. Each root must contain its expected bin and lib directories.

Some integration and native-toolchain checks may require additional platform tools. A successful cargo check alone is not a compiler release certification.

## Engineering principles

1. One coherent language and compiler architecture.
2. Arabic-native syntax with explicit, documented language rules.
3. Correctness and safety evidence before capability claims.
4. Reproducible builds and regression tests.
5. Explicit review for changes affecting ownership, memory safety, ABI, or compiler trust boundaries.

## Project status

A passing test suite is evidence only for the tests that ran; it is not, by itself, proof that the language or compiler is production-ready.

See docs/, spec/, COMPILER_THREAT_MODEL.md, SECURITY_MODEL.md, and FORMAL_STABILITY_POLICY.md for the engineering record.

## Publishing development changes

Work on the `development` branch. After editing, publish with:

    powershell -NoProfile -ExecutionPolicy Bypass -File .\tools\Publish-Shahin.ps1 -Message "Describe the change"

The script refuses to publish from `main`, checks the toolchain configuration, scans staged changes for common credential patterns and oversized files, runs `cargo check --locked` and the ownership/security master gate; full all-target checks and the complete test suite run in CI, then pushes only to `origin/development`. It never force-pushes. The full CI suite is run for changes targeting `main` through a pull request.
