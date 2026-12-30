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

This is an illustrative example, not a claim that every language feature is production-ready.

## Repository map

- `src/` — Rust compiler implementation.
- `compiler/` — self-hosting compiler sources.
- `tests/` — compiler, language, regression, and verification tests.
- `spec/` — normative language and compiler contracts.
- `docs/` — architecture, engineering records, verification evidence, and design decisions.
- `examples/` — Shahin source examples.
- `tools/` — development and verification tools.
- `fuzz/` — fuzzing assets.

Start with the **[documentation hub](docs/README.md)**. The technical documents previously scattered across the repository root are being consolidated under [docs/reference/](docs/reference/).

## Platform and build support

The CI workflow currently exercises Windows x64 and Linux POSIX paths. A successful individual job is not, by itself, a release qualification: check the result for the exact commit you intend to use. macOS is not currently verified by the repository's CI.

### Windows x64 prerequisites

- Rust stable with the MSVC target.
- Visual Studio C++ Build Tools and Windows SDK.
- LLVM 18.1.x toolchain.
- The w64devkit GCC runtime toolchain used by the native build.

From the repository root:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\setup_env.ps1
cargo check --locked --all-targets
cargo test --locked --all --no-fail-fast
```

If the toolchains are installed outside the workspace, set `SHAHIN_LLVM_PREFIX` and `SHAHIN_W64DEVKIT` to their respective roots before running `setup_env.ps1`.

A successful `cargo check` alone is not compiler release certification.

## Engineering principles

1. One coherent language and compiler architecture.
2. Arabic-native syntax with explicit, documented language rules.
3. Correctness and safety evidence before capability claims.
4. Reproducible builds and regression tests.
5. Explicit review for changes affecting ownership, memory safety, ABI, or compiler trust boundaries.
6. Clear separation between implemented behavior, tested behavior, and design intent.

## Project status

The compiler is experimental. A passing test suite is evidence only for the tests that ran; it is not, by itself, proof that the language or compiler is production-ready. See the [security policy](SECURITY.md), [formal specifications](spec/README.md), and [documentation hub](docs/README.md).

## Naming

- Product and language: **Shahin** (شاهين).
- Rust crate and compiler executable: `shahin`.
- Shahin source-file extension used by examples: `.sha`.
- Current repository slug: `Shaheen-language`. The product name remains Shahin.

## Publishing development changes

The repository workflow documents development work on the `development` branch. Before publishing, inspect the branch against `main` and confirm it contains the intended base commit.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\tools\Publish-Shahin.ps1 -Message "Describe the change"
```

The publishing script refuses to publish from `main`, checks toolchain configuration, scans staged changes for common credential patterns and oversized files, runs `cargo check --locked` and the ownership/security master gate, then pushes only to `origin/development`. It never force-pushes. Full all-target checks and the complete test suite are expected in CI for pull requests targeting `main`.
