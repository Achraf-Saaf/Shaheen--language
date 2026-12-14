# AO-ENV-TOOLCHAIN-01 — The compiler could not find its own toolchain

*Package:* `AO-ENV-TOOLCHAIN-01`.
*Status:* **FIXED + verified**.
*Prepared:* 2026-10-17.
*Repo:* `A:/wtd` · **CWD** `A:/wtd/wtd` · branch `milestone/i9.3` · HEAD `df1efa2`.
*Area:* `src/qamar/compile.rs` (the runtime/LLVM/link pipeline).

---

## 1. Symptom (user-visible)

Every invocation that reached code generation ended with:

```
❌ خطأ في التجميع: Failed to compile runtime: program not found
```

`program not found` is the literal text of the Windows `CreateProcess` error for a
non-existent executable. It names neither the missing tool nor the variable that
configures it, so the natural conclusion is "the compiler is broken" — which is
what happened during the ownership audit before the cause was isolated.

Nothing about the compiler's *front end* was wrong: the same program compiles,
links and **runs** as soon as the toolchain is resolvable.

## 2. Root cause

`compile_to_exe` resolved its two toolchains from the environment only:

```rust
fn llvm_bin_path() -> PathBuf { /* SHAHIN_LLVM_PREFIX, else "" (PATH) */ }
fn w64devkit_root() -> Option<PathBuf> { /* SHAHIN_W64DEVKIT, else None (PATH) */ }
```

* With the variables **unset**, the code spawned a bare `gcc.exe` and relied on
  `PATH`; on this machine that produced the opaque `program not found`.
* With a variable set but **wrong**, it silently fell back to `PATH` and produced
  the same opaque failure.
* The *build* side already solved this: `setup_env.ps1` auto-detects a
  `clang+llvm-*` and a `w64devkit*` directory under the workspace, validates the
  expected files and exports the variables. The compiler's **runtime** path never
  learned that trick, so a shell that had not sourced `setup_env.ps1` (or one where
  the script could not be dot-sourced at all, e.g. an execution-policy block) could
  not compile anything.

## 3. Fix (`src/qamar/compile.rs`)

1. **Validated resolution with auto-detection.** A new `resolve_toolchain` helper
   takes the environment variable *first* (and validates it, never trusts it),
   then searches for `clang+llvm-*` / `w64devkit*` directories next to
   (a) the current working directory, (b) the running executable's directory,
   (c) `CARGO_MANIFEST_DIR`, walking their ancestors (bounded: at most 6 levels,
   direct children only — never a recursive disk scan), and accepting the nested
   same-name layout that a double-extracted archive produces
   (`clang+llvm-X/clang+llvm-X/bin/...`).
2. **Toolchain-shaped validation.** A directory is only accepted when it really is
   a toolchain: LLVM needs `bin/lld-link.exe`, `bin/llc.exe`, `bin/clang.exe`,
   `bin/llvm-lib.exe`, `bin/llvm-mc.exe` **and** `lib/` (mirroring
   `setup_env.ps1`); w64devkit needs `bin/gcc.exe`. `bin/llc.exe` alone is rejected.
3. **Actionable failure instead of an OS string.** When nothing is found, or when a
   variable is set to an unusable path, the compiler now reports *which* toolchain
   is missing, *what* it expected, and *how* to fix it:

   ```
   cannot compile the runtime: no usable toolchain found
   (SHAHIN_W64DEVKIT is set but does not point at a usable toolchain).
   Expected a w64devkit root containing bin/gcc.exe.
   Fix: set SHAHIN_W64DEVKIT to the toolchain root, or install/extract it next to
   the compiler so it is found automatically (searched: the working directory, the
   compiler's own directory and their ancestors).
   ```

   An explicit-but-invalid variable is **not** silently replaced by a different
   toolchain: the user's setting is reported, which keeps diagnosis honest.

## 4. Verification

### 4.1 End-to-end, three ways (one command each, same source)

| # | environment | before | after |
|---|---|---|---|
| 1 | full toolchain env | exit 0, prints `مرحبا من شاهين` | exit 0, same |
| 2 | **no** toolchain env, `PATH=C:\Windows\System32` | **exit 1**, `Failed to compile runtime: program not found` | **exit 0**, auto-detected both toolchains, produced `output.exe`, printed `مرحبا من شاهين` |
| 3 | `SHAHIN_W64DEVKIT=A:\no\such\dir` | opaque `program not found` | **exit 1** with the actionable message above |

Cell 2 is the user-facing win: a shell with no toolchain configuration now compiles
and runs a program, and cell 3 proves the failure is diagnosable.

### 4.2 Unit cells (`src/qamar/compile.rs` `mod tests`, 6)

| cell | pins |
|---|---|
| `finds_a_flat_w64devkit_next_to_the_start_directory` | flat layout |
| `finds_a_nested_llvm_toolchain_layout` | `clang+llvm-X/clang+llvm-X/…` layout |
| `walks_up_from_a_nested_start_directory` | ancestor walk |
| `rejects_a_directory_that_only_looks_like_a_toolchain` | `bin/llc.exe` alone is not a toolchain |
| `reports_an_empty_search_as_none` | empty search → `None` (PATH fallback), never a false positive |
| `missing_toolchain_error_names_the_variable_and_the_expectation` | the message names the variable + expectation and is **not** the raw OS text |

### 4.3 Regression baseline

| gate | result |
|---|---|
| `cargo test --lib` | **1775 passed / 28 failed / 7 ignored** — the 28 failing names are byte-identical to the recorded baseline (diff = 0); the count rose by exactly the 6 new cells |

## 5. What this does and does not change

* **Does**: make the compiler self-configuring on a developer machine/CI that has
  the bundled toolchains next to the workspace, and make a genuinely missing
  toolchain a one-line, actionable error.
* **Does not**: ship the toolchains. A machine with neither the environment
  variables nor the directories still needs one of the two — but now it is told
  exactly that, instead of `program not found`.
* **Corrects an earlier observation in this session**: the CLI *can* produce and
  run executables; the earlier "cannot produce an executable" finding was an
  environment artefact (an unset `SHAHIN_W64DEVKIT`), not a compiler defect.

## 6. Reproducibility

```
. .\setup_env.ps1            # optional now: the compiler auto-detects
.\target\debug\shahin.exe hello.sha
```

* Cell 2 is reproduced by clearing the two variables and narrowing `PATH`:
  `cmd /c "set SHAHIN_W64DEVKIT= & set SHAHIN_LLVM_PREFIX= & set PATH=C:\Windows\System32 & \
   .\target\debug\shahin.exe hello.sha"`.
* Encoding: `src/qamar/compile.rs` CRLF-only, no BOM, U+FFFD = 0.
* No `git add/commit/reset/clean/stash`; `HEAD` remains `df1efa2`.
