# Reproducible Compiler

This document defines the reproducible compiler requirements for Shahin, ensuring that Binary A == Binary B on different machines, at different times, and in different directories.

## Reproducibility Definition

### INV-REP-01: Binary Reproducibility
Identical source code produces identical binaries across different environments.

### INV-REP-02: Deterministic Compilation
Compilation is deterministic and reproducible.

### INV-REP-03: Environment Independence
Compilation is independent of build environment.

## Reproducibility Dimensions

### 1. Machine Independence
- **Requirement**: Binary A == Binary B on different machines
- **Scope**: Same OS, same architecture, same compiler version
- **Status**: Partial (same machine only)

### 2. Time Independence
- **Requirement**: Binary A == Binary B at different times
- **Scope**: No timestamps in binary
- **Status**: Implemented (no timestamps)

### 3. Directory Independence
- **Requirement**: Binary A == Binary B in different directories
- **Scope**: No absolute paths in binary
- **Status**: Implemented (no absolute paths)

### 4. User Independence
- **Requirement**: Binary A == Binary B for different users
- **Scope**: No user-specific data in binary
- **Status**: Implemented (no user data)

### 5. Hostname Independence
- **Requirement**: Binary A == Binary B on different hostnames
- **Scope**: No hostname in binary
- **Status**: Implemented (no hostname)

## Reproducibility Requirements

### 1. Source Determinism
- **Requirement**: Source code is deterministic
- **Implementation**: No random data in source
- **Status**: Implemented

### 2. Compilation Determinism
- **Requirement**: Compilation is deterministic
- **Implementation**: No random data in compilation
- **Status**: Implemented

### 3. Code Generation Determinism
- **Requirement**: Code generation is deterministic
- **Implementation**: LLVM deterministic mode
- **Status**: Partial

### 4. Linking Determinism
- **Requirement**: Linking is deterministic
- **Implementation**: Deterministic linker flags
- **Status**: Partial

### 5. Binary Layout Determinism
- **Requirement**: Binary layout is deterministic
- **Implementation**: No timestamps, no build IDs
- **Status**: Partial

## Non-Determinism Sources Eliminated

### 1. Timestamps
- **Eliminated**: No timestamps in binary
- **Implementation**: Fixed timestamps (Unix epoch)
- **Status**: Implemented

### 2. Random Seeds
- **Eliminated**: No random seeds in compilation
- **Implementation**: Deterministic algorithms
- **Status**: Implemented

### 3. File System Order
- **Eliminated**: Symbol IDs independent of file order
- **Implementation**: SymbolId based on declaration order
- **Status**: Implemented

### 4. Environment Variables
- **Eliminated**: No environment variables affect compilation
- **Implementation**: All configuration explicit
- **Status**: Implemented

### 5. Build Path
- **Eliminated**: No build path in binary
- **Implementation**: Relative paths only
- **Status**: Implemented

### 6. User Information
- **Eliminated**: No user information in binary
- **Implementation**: No user data
- **Status**: Implemented

### 7. Hostname
- **Eliminated**: No hostname in binary
- **Implementation**: No hostname
- **Status**: Implemented

## Reproducibility Verification

### 1. Same Machine Test
```bash
# Build binary A
shahin build source.sha -o binary_a

# Build binary B
shahin build source.sha -o binary_b

# Compare
cmp binary_a binary_b
```

### 2. Different Directory Test
```bash
# Build in directory A
cd /path/to/dir_a
shahin build source.sha -o binary_a

# Build in directory B
cd /path/to/dir_b
shahin build source.sha -o binary_b

# Compare
cmp binary_a binary_b
```

### 3. Different Time Test
```bash
# Build at time A
shahin build source.sha -o binary_a
sleep 60

# Build at time B
shahin build source.sha -o binary_b

# Compare
cmp binary_a binary_b
```

### 4. Different Machine Test
```bash
# Build on machine A
shahin build source.sha -o binary_a

# Build on machine B
shahin build source.sha -o binary_b

# Compare
# Transfer binaries and compare
```

## Reproducibility Metrics

### Current Status
- **Machine Independence**: Partial (same machine only)
- **Time Independence**: Implemented
- **Directory Independence**: Implemented
- **User Independence**: Implemented
- **Hostname Independence**: Implemented

### Target Status
- **Machine Independence**: Implemented
- **Time Independence**: Implemented
- **Directory Independence**: Implemented
- **User Independence**: Implemented
- **Hostname Independence**: Implemented

## Reproducibility Build Flags

### LLVM Flags
```bash
# Deterministic LLVM IR
-ffunction-sections
-fdata-sections
-Wl,--gc-sections
```

### Linker Flags
```bash
# Deterministic linking
-Wl,--build-id=none
-Wl,--no-undefined
```

### Compiler Flags
```bash
# Deterministic compilation
--remap-path-prefix=
-- deterministic
```

## Reproducibility CI

### CI Integration
```yaml
# .github/workflows/reproducibility.yml
name: Reproducibility Test
on: [push, pull_request]
jobs:
  reproducibility:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v2
      - run: shahin build source.sha -o binary_1
      - run: shahin build source.sha -o binary_2
      - run: cmp binary_1 binary_2
```

## References
- [DETERMINISTIC_BUILD_PROOF.md](DETERMINISTIC_BUILD_PROOF.md) - Deterministic build proof
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [ZERO_HIDDEN_STATE.md](ZERO_HIDDEN_STATE.md) - Zero hidden state policy

## Local CI Dry Run

Note: this project's CI runs on windows-latest only. The Linux path is unverified.
A green Windows job is not proof that Linux works.

Run the windows-latest steps locally from the `wtd` directory:

    source ./setup_env.sh
    cargo build --bin shahin --locked
    cargo xtask certify --fast
    cargo test --all --no-fail-fast
    cargo test --test ownership_security_master --no-fail-fast
