# شاهين | Shahin

**An Arabic-native programming language and compiler, built for correctness, safety, and interoperability.**

Shahin (شاهين) is an experimental programming-language project. Its compiler is implemented in Rust and uses LLVM-based native code-generation tooling.

> **Development status:** Shahin is experimental and under active development. The compiler and its ownership/security guarantees are **not production-ready**. Do not use it for safety-critical or security-sensitive production workloads.

## A first look at Shahin

The following is an existing source example from [examples/e01_hello_stdlib.sha](examples/e01_hello_stdlib.sha):

```shahin
دالة الرئيسه() -> فارغ {
    اطبع_عدد(42)

    متغير ن = جذر(144.0)
    اطبع_عشري(ن)

    اطبع_نص("مرحبا بشاهين")
}
```

This snippet illustrates the language's Arabic-native declarations and standard-library calls. It is not a claim that every language feature or platform is production-ready; use the compiler tests and the current support notes below for evidence.

## Repository scope

This repository contains the language and compiler project:

- `src/` — Rust compiler implementation.
- `compiler/` — self-hosting compiler sources and implementation assets.
- `tests/` — compiler, language, regression, and verification tests.
- `spec/` and root specifications — language and compiler contracts.
- `docs/` — architecture, engineering records, verification evidence, and design decisions.
- `examples/` — Shahin source examples.
- `tools/` — development and verification tools.
- `fuzz/` — fuzzing assets.

The website and unrelated site/deployment files are maintained separately.

## Platform and build support

**The currently documented and CI-verified native development environment is Windows x64.** The repository's current CI workflow runs on `windows-latest` and installs the Windows MSVC LLVM toolchain plus w64devkit.

This does **not** establish that Shahin is inherently Windows-only. It means Linux and macOS are not currently advertised as supported, CI-verified development platforms by this workflow. Treat them as unverified until dedicated build instructions and passing CI jobs are published.

### Windows x64 prerequisites

- Rust stable with the MSVC target.
- Visual Studio C++ Build Tools and Windows SDK.
- LLVM 18.1.x toolchain.
- The w64devkit GCC runtime toolchain used by the native build.

From the repository root, prepare the toolchain and run the checks:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\\setup_env.ps1
cargo check --locked --all-targets
cargo test --locked --all --no-fail-fast
```

If the toolchains are installed outside the workspace, set `SHAHIN_LLVM_PREFIX` and `SHAHIN_W64DEVKIT` to their respective roots before running `setup_env.ps1`. Each root must contain the expected `bin` and `lib` directories.

Some integration and native-toolchain checks require additional platform tools. A successful `cargo check` alone is not a compiler release certification.

## Engineering principles

1. One coherent language and compiler architecture.
2. Arabic-native syntax with explicit, documented language rules.
3. Correctness and safety evidence before capability claims.
4. Reproducible builds and regression tests.
5. Explicit review for changes affecting ownership, memory safety, ABI, or compiler trust boundaries.
6. Clear separation between implemented behavior, tested behavior, and design intent.

## Project status and evidence

A passing test suite is evidence only for the tests that ran; it is not, by itself, proof that the language or compiler is production-ready.

See `docs/`, `spec/`, `COMPILER_THREAT_MODEL.md`, `SECURITY_MODEL.md`, and `FORMAL_STABILITY_POLICY.md` for the engineering record. Consult CI results for the exact commit being evaluated rather than treating historical green runs as current evidence.

## Naming

- Product and language name: **Shahin** (شاهين).
- Rust crate and compiler executable: `shahin`.
- Shahin source-file extension used by examples: `.sha`.
- The current GitHub repository slug, `Shaheen--language`, is a legacy spelling and is not the canonical product spelling. Repository-URL migration is tracked separately so that links and existing clones are not silently broken.

## Publishing development changes

The repository workflow documents development work on the `development` branch. Before publishing, inspect the branch against `main` and confirm it contains the intended base commit.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\\tools\\Publish-Shahin.ps1 -Message "Describe the change"
```

The publishing script refuses to publish from `main`, checks toolchain configuration, scans staged changes for common credential patterns and oversized files, runs `cargo check --locked` and the ownership/security master gate, then pushes only to `origin/development`. It never force-pushes. Full all-target checks and the complete test suite are expected in CI for pull requests targeting `main`.
