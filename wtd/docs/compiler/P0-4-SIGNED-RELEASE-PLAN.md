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

- **B28 chain harness absent.** `.temp/regress/w21_option_b/` (chain scripts
  and frozen `RESULTS_B28.md`) is not in the tree. The chain cannot be repeated
  byte-for-byte. The full test suite via `certify --release` is the closest
  independent repeat.
- **Signing key management.** A real signing key must be supplied and kept out
  of the repo. A locally generated key proves the mechanism, not production
  key custody.
- **Concurrent cargo.** Another agent's cargo/rustc processes hold the build
  directory lock; the certification must run when the lock is clear.

## 5. Results

_(to be filled after the certification run finishes)_
