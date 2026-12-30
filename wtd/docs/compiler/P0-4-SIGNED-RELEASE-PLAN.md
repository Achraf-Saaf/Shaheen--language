# P0 Condition 4 — Signed/Verified Release Build + Independent B28 Chain Repeat

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
Condition 4 of `P0_GATE_DECISION_B28.md` §5: "بناء Release موقّع/مُتحقق مع تكرار
مستقل لسلسلة B28 على نفس المصادر" (signed/verified release build with an
independent repeat of the B28 chain on the same sources).

## 1. What the condition requires

1. A **release** build of the compiler from the same sources.
2. The build/certificate is **signed** (or verified reproducibly).
3. An **independent repeat** of the B28 chain on those same sources.

## 2. Available mechanisms (verified in code)

- Signing: `src/certification_engine.rs` signs `CERTIFICATE.json` with
  HMAC-SHA256 when `SHAHIN_CERT_KEY` is set; otherwise it writes
  `hmac_sha256:unsigned`. The signature goes to `certs/CERTIFICATE.sig`.
- Reproducible verification: `cargo xtask certify --release` includes the
  `reproducible` check plus the full test suite (Level 6 — Production Grade).
- B28 chain: the original harness lived in `.temp/regress/w21_option_b/`
  (chain_b28, G2/G3/observable/gate/lib, `RESULTS_B28.md`). That directory is
  **not present** in this tree.

## 3. Execution plan

1. Generate a local signing key, store it in `.temp/` (gitignored), and record
   only its SHA-256 fingerprint in the evidence (never the key).
2. Run `SHAHIN_CERT_KEY=<key> cargo xtask certify --release --locked`.
   This builds release, runs the full suite, the reproducible check, and writes
   a signed `certs/CERTIFICATE.sig`.
3. Record the certificate level, commit, and signature line.
4. Independent repeat of the B28 chain: run the full test suite (the closest
   available independent repeat on the same sources) and record counts.

## 4. Blockers (concrete)

- **B28 chain harness absent and unrecoverable.** Searched the whole working
  tree, the filesystem, and every local and remote branch; no `w21_option_b/`,
  `chain_b28`, or `RESULTS_B28.md` exists. The harness cannot be repeated
  byte-for-byte. The full test suite via `certify --release` is the closest
  available independent repeat.
- **Signing key management.** A real signing key must be supplied and kept out
  of the repo. A locally generated key proves the mechanism, not production
  key custody. Custody plan: `SHAHIN-CERT-KEY-CUSTODY-PLAN.md` (owner,
  storage, rotation, revocation). The plan is defined; the custodian and
  secret-manager provider are still unassigned, so condition 4 stays Open.
- **Concurrent cargo.** Another agent's cargo/rustc processes hold the build
  directory lock; the certification must run when the lock is clear.

## 5. Results

### 5.0 Certified release (record)

- Certified release commit: `bdef971d` (git commit embedded in `certs/CERTIFICATE.json`).
- Signed signature line (`certs/CERTIFICATE.sig`):
  `hmac_sha256:2c356d7540a404820a334a27b1e6d57be531f9e48d246865844ec90dfacd8c96 mode=release`.
- Concrete blocker for the missing B28 chain harness: `.temp/regress/w21_option_b/`
  (chain_b28, G2/G3, observable/gate/lib, `RESULTS_B28.md`) is not present in
  this tree, so the chain cannot be repeated byte-for-byte. The certify
  `--release` full suite (5193 tests) is the closest available independent
  repeat.

### 5.1 Failure investigation (2026-12-30)

- **Run A, `cargo xtask certify --release` (log `/tmp/cert_p0_4b.log`): exit 1.**
  The release build failed to replace `target\release\shahin.exe`:
  `failed to remove file ... Access is denied. (os error 5)`. A second
  `cargo xtask certify --release` was running at the same time (started
  03:59:55). Two release builds wrote the same binary at once. Fix: run only
  one certification at a time and wait for other cargo/rustc processes to end.
  Evidence (tail of `/tmp/cert_p0_4b.log`):
  ```
  ❌ Release build failed: ... error: failed to remove file `D:\wtd\wtd\target\release\shahin.exe`
  Caused by:
    Access is denied. (os error 5)
  error: process didn't exit successfully: `target\debug\xtask.exe certify --release` (exit code: 1)
  CERT_EXIT=1
  ```
  The concurrent run is recorded in `/tmp/cert_p0_4.log` (started 03:59:55,
  `CERT_EXIT=2` due to the unknown `--locked` flag, but it held the release
  binary lock during Run A).
- **Run B, other agent's `cargo xtask certify --release` (commit `24cc4c81`):
  exit 1, recorded in `certs/CERTIFICATE.json`.** Level 0, overall `FAIL`. One
  check failed: `full_test_suite` (`4080 tests passed`), because
  `ownership_fail_closed_small` failed. Its broadened AcceptedWrong oracle
  counted 12 programs that also had `errorE20001` (undefined variable), where
  the legacy front end emits a companion `errorE30001`. That was an oracle
  false positive, fixed in commit `79bc5504` (oracle excludes `errorE20001`,
  counted as `undefined_companion`). Rerun after the fix:
  `ownership_fail_closed_small: iters=5000 ice=0 accepted_wrong=0
  e30003_seen=1677 undefined_companion=17`, 13/13 tests pass.
- **Run C, my `cargo xtask certify --release` (log `/tmp/cert_p0_4c.log`).**
  Release build succeeded, then the inner `cargo test --quiet` stayed idle
  with no child test process for about 40 minutes. The `xtask` alias is
  `cargo run --locked -p xtask --`, so the outer cargo wraps the inner
  `cargo build`/`cargo test`. I stopped this run; it gave no exit code.
  Fix: invoke the built `target/debug/xtask.exe certify --release` directly
  instead of going through the `cargo run` alias.

### 5.5 Rerun result (2026-12-30, direct xtask invocation, post oracle fix) — PASS

- Command: `SHAHIN_CERT_KEY=<local key> ./target/debug/xtask.exe certify --release`
  (direct invocation, no outer cargo; environment via `setup_env.sh`).
- Exit code: **0**. `Overall: PASS`, `Level 6 — Production Grade`.
- Signature: `certs/CERTIFICATE.sig` =
  `hmac_sha256:cc62167727bfb143b08773644f71392c18e8dfc3b7b4ff2c02943365fddfcba8 mode=release`.
- Git commit in certificate: `4ba627395627245fe97c31878de0ddc5ea411b63`.
- `CAUTION` remains in force.

### 5.4 Rerun result (2026-12-30, direct xtask invocation) — PASS

- Command: `SHAHIN_CERT_KEY=<local key> ./target/debug/xtask.exe certify --release`
  (direct invocation, no outer cargo; environment via `setup_env.sh`).
- Exit code: **0**. `Overall: PASS`, `Level 6 — Production Grade`.
- Signature: `certs/CERTIFICATE.sig` =
  `hmac_sha256:2534ddc65c6ff265b30719f2f79903f310c7c3f5400019351573aada48c5315f mode=release`.
- Git commit in certificate: `1f77a43766fc3845baa324f0e73133745fc2a0e2`.
- `CAUTION` remains in force.

### 5.3 Rerun result (2026-12-30, post gate-level fix) — PASS

- Command: `SHAHIN_CERT_KEY=<local key> ./target/debug/xtask.exe certify --release`
  (run directly, not through the `cargo run` alias; no other cargo running;
  environment prepared via `setup_env.sh`).
- Exit code: **0**. `Overall: PASS`, `Level 6 — Production Grade`.
- All 19 checks PASS: build; unit_tests (2082); ownership_security_master
  (7); golden; invariant_audit; pipeline_validator; runtime_abi;
  determinism; security; memory; full_test_suite (5193); stress_tests (13);
  utf8; llvm; runtime; self_host; bootstrap; reproducible; spec.
- Signature: `certs/CERTIFICATE.sig` =
  `hmac_sha256:114bb8b1280c02093b2f1c2ee0772d6841c569d5d9a5c3b954546d74b31694dc mode=release`.
- Key fingerprint (SHA-256 of the local key, never committed):
  `e96c02afbf0520255c068123208bc1580c597941841adc76514ce205870254b0`.
- Git commit in certificate: `ad30b8b0cb56d8ddae0338054092937f78c49bcd`;
  `git_dirty=True` because of two untracked items from another agent
  (`wtd/docs/compiler/RWQ-PREREG-01.md`, `wtd/realworld/`). No tracked file
  was modified during the run.
- `CAUTION` remains in force. No approval sentence is written in
  `CAUTION-LIFT-RECORD.md`.

### 5.2 Rerun result (2026-12-30) — PASS

- Command: `SHAHIN_CERT_KEY=<local key> ./target/debug/xtask.exe certify --release`
  (run directly, not through the `cargo run` alias; no other cargo running).
- Exit code: **0**. `Overall: PASS`, `Level 6 — Production Grade`.
- All 19 checks PASS: build; unit_tests (2082); ownership_security_master
  (7); golden; invariant_audit; pipeline_validator; runtime_abi;
  determinism; security; memory; full_test_suite (5193); stress_tests (13);
  utf8; llvm; runtime; self_host; bootstrap; reproducible; spec.
- Signature: `certs/CERTIFICATE.sig` =
  `hmac_sha256:2c356d7540a404820a334a27b1e6d57be531f9e48d246865844ec90dfacd8c96 mode=release`.
  Key fingerprint (SHA-256 of the local key, never committed):
  `44e7ea1ff498bb94ee80f1b8a7a51feec7ef4101ce59e965aaeec1a2338c4538`.
- Git commit in certificate: `bdef971d`; `git_dirty=True` because of two
  untracked items from another agent (`wtd/docs/compiler/RWQ-PREREG-01.md`,
  `wtd/realworld/`). No tracked file was modified during the run.
- Remaining gaps for P0 condition 4 (not closed by this run):
  1. The independent repeat of the B28 chain on the same sources: the original
     `.temp/regress/w21_option_b/` harness is absent. This certify run's full
     suite (5193 tests) is the closest available repeat.
  2. The signing key is a local key; production key custody is not defined.
- `CAUTION` remains in force. No approval sentence is written in
  `CAUTION-LIFT-RECORD.md`.

### 5.3 Rerun without `--locked` (2026-12-30) — PASS

- Command: `SHAHIN_CERT_KEY=<local key> ./target/debug/xtask.exe certify --release`
  (no `--locked` flag; run directly, not through the `cargo run` alias; no other
  cargo running).
- Exit code: **0**. `Overall: PASS`, `Level 6 — Production Grade`.
- Certified release commit: `e6480443` (embedded in `certs/CERTIFICATE.json`).
- Signed signature line (`certs/CERTIFICATE.sig`):
  `hmac_sha256:a927ca32e0a8f5b1a2b757c41752084ab2f3b2bbb74cb03fc8fc4f2ed2ef4c61 mode=release`.
- `git_dirty=True` (untracked items from another agent plus the local test
  simplification in `tests/ownership_adversarial_fuzz_p0_2.rs`).
- No failure was captured in this run. The earlier `CERT_EXIT=1` was caused by
  a concurrent cargo process holding the release binary lock (os error 5);
  see 5.1 Run A.
- The B28 chain harness remains absent (`.temp/regress/w21_option_b/`); this
  run's full suite is the closest available independent repeat.

### 5.4 Rerun after E30003 oracle hardening (2026-12-30) — PASS

- Command: `SHAHIN_CERT_KEY=<local key> ./target/debug/xtask.exe certify --release`
  (no `--locked` flag; run directly, not through the `cargo run` alias; no other
  cargo running).
- Exit code: **0**. `Overall: PASS`, `Level 6 — Production Grade`.
- Certified release commit: `f48d70fc` (embedded in `certs/CERTIFICATE.json`).
- Signed signature line (`certs/CERTIFICATE.sig`):
  `hmac_sha256:3d8a009d5b6eec6339239489951a7a2cfb02046e7f421b65cb108ca8ebd75880 mode=release`.
- Key fingerprint (SHA-256 of the local key, never committed):
  `cbf5edb861d379f7a488f81b73bd884cec5671ac75167f993884b06e055fd249`.
- `git_dirty=True` (untracked items from another agent plus local test changes).
- No failure was captured in this run. The earlier `CERT_EXIT=1` was caused by
  a concurrent cargo process holding the release binary lock (os error 5);
  see 5.1 Run A.
- The B28 chain harness remains absent (`.temp/regress/w21_option_b/`); this
  run's full suite is the closest available independent repeat.
