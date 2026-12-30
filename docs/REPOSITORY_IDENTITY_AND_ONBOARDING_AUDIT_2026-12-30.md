# Repository Identity and Onboarding Audit — 2026-12-30

## Status

This is a repository-level audit snapshot, not a compiler certification. It records what was directly observed through GitHub and separates confirmed facts from unresolved decisions.

## 1. Repository identity — blocking issue

Two public repositories are currently visible under the same owner:

- `Achraf-Saaf/Shaheen--language` — approximately 13.5 MB; contains the Rust compiler, self-hosting sources, tests, specifications, documentation, examples, fuzz assets, and build tooling. Its default branch is `main`.
- `Achraf-Saaf/shahin-language` — approximately 70 KB; its README says “Official website for the Shahin programming language” and its root contains an Astro site structure (`astro.config.mjs`, `package.json`, `src/`, `public/`).

The language/compiler source is therefore not currently located in the repository whose slug most closely matches the canonical product name. This contradicts a language-only repository presentation and creates ambiguity for contributors, automation, and external agents.

**Required resolution:** designate one canonical compiler repository, then plan a non-destructive repository rename or migration. Do not delete either repository or overwrite the site repository until source history, branches, tags, issues, workflows, and external links have been accounted for.

## 2. Naming — partially clarified

Observed naming:

- Product/language: Shahin (شاهين).
- Rust crate and executable: `shahin`.
- Language examples use the `.sha` extension.
- Current compiler repository slug: `Shaheen--language`.
- Root `shahin.toml` currently contains placeholder-looking package metadata (`name = "test"`, dependency `dep1 = "1.0.0"`).

The README now distinguishes the product name from the legacy repository slug. The `shahin.toml` file must not be renamed or deleted until its consumers and intended role are traced through source, tests, examples, and tooling.

## 3. Onboarding — README improvement committed on this branch

The README now includes:

- A short Shahin code example linked to the existing `examples/e01_hello_stdlib.sha` source.
- A clear experimental / not-production-ready warning.
- A precise distinction between the currently Windows x64 CI-verified environment and unsupported or unverified platforms.
- Canonical product, crate, executable, and source-extension naming.
- A reminder that CI evidence applies to the exact commit tested.

The example is illustrative; its presence in the README is not a claim that every feature is implemented or that the compiler is production-ready.

## 4. Platform support — Windows verified; other platforms unresolved

The current `.github/workflows/shahin-ci.yml` uses `windows-latest`, installs the Windows MSVC LLVM toolchain and w64devkit, and runs the compiler checks and tests.

This proves the configured CI path is Windows-based. It does **not** prove that the compiler is architecturally Windows-only, nor does it establish Linux/macOS support.

**Required resolution:** either keep Windows x64 as the only advertised, verified development platform for now, or add a separate Linux/macOS porting and CI track. Do not advertise cross-platform support before those jobs pass on clean runners.

## 5. Documentation and implementation claims — audit still required

The repository contains substantial specifications, including memory, security, parser, IR, threat-model, and deterministic-build documents. Their presence is evidence of design intent and documentation effort, not proof that every stated invariant is implemented or independently verified.

**Required resolution:** build a claim-to-evidence matrix for high-risk guarantees. Each claim should point to:
1. the implementation site;
2. the enforcing compiler/runtime mechanism;
3. positive and negative regression tests;
4. the latest CI run and exact commit;
5. known exclusions and unresolved cases.

Absolute claims such as “no undefined behavior” must be scoped to the language-defined behavior and supported implementation boundary; they must not imply a formal proof of the entire compiler, LLVM, FFI, or host environment.

## 6. Immediate follow-up work

1. Resolve canonical repository identity without deleting or overwriting data.
2. Trace all references to root `shahin.toml`; classify it as a real manifest, fixture, or obsolete placeholder before changing it.
3. Verify the README example with the current compiler and record the exact command and output once local execution is available.
4. Add a platform support matrix based on clean CI evidence.
5. Audit security and memory-model claims against code and tests.
6. Keep compiler implementation changes separate from documentation and repository housekeeping.

## Evidence snapshot

- Compiler repository: https://github.com/Achraf-Saaf/Shaheen--language
- Current name-matching repository: https://github.com/Achraf-Saaf/shahin-language
- Compiler README: https://github.com/Achraf-Saaf/Shaheen--language/blob/main/README.md
- Existing example: https://github.com/Achraf-Saaf/Shaheen--language/blob/main/examples/e01_hello_stdlib.sha
- CI workflow: https://github.com/Achraf-Saaf/Shaheen--language/blob/main/.github/workflows/shahin-ci.yml
- Placeholder-looking root config: https://github.com/Achraf-Saaf/Shaheen--language/blob/main/shahin.toml

**Boundary:** no compiler source, ownership logic, code generation, build scripts, configuration files, repository deletion, or default-branch history was changed by this audit.
