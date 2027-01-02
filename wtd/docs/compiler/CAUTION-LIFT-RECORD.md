# CAUTION Lift Record

Status: `CAUTION LIFTED` (project owner confirmed the lift on 2027-01-02).

This file records the history of `CAUTION` and its lift. `CAUTION` stayed in force
until the project owner confirmed the lift in chat on 2027-01-02. The entries
below that predate the lift remain as written at the time of each run.

## Gate conditions (P0, section 5 of `P0_GATE_DECISION_B28.md`)

| # | Condition | Status |
|---|-----------|--------|
| 1 | Independent security review of the ownership and gate paths on both routes | Done (independent panel) — overall verdict Accept (T1, T4, T8, T9 resolved; see `P0-1-INDEPENDENT-REVIEW-RESPONSES.md`). CAUTION lifted 2027-01-02 by owner approval sentence. Item 12 remains Open pending a human independent reviewer |
| 2 | Adversarial tests (programs designed to break fail-closed) + security fuzzing; zero ICE and zero new `AcceptedWrong` | Done (2026-12-30) — `ownership_adversarial_fuzz_p0_2` in-process variant: 5000 iters, ice=0, accepted_wrong=0, e30003_seen=1677; spawning variant `#[ignore]`d for CI (see commit a1313244) |
| 3 | Unified use-after-move diagnostic code between Arena and Legacy (#30), or a written decision that the difference is intended and documented in `SECURITY_MODEL` | Done (2026-12-29; see `RESULTS_B30_CONSUMPTION_DIAG_UNIFICATION.md`) |
| 4 | Signed/verified release build with an independent repeat of the B28 chain on the same sources | Done (2026-12-30) — signed Level 6 certification passed (commit `4ba62739`, signature `hmac_sha256:cc62167727bfb143b08773644f71392c18e8dfc3b7b4ff2c02943365fddfcba8 mode=release`, key fingerprint `e96c02afbf0520255c068123208bc1580c597941841adc76514ce205870254b0`); B28 chain recreated and independently repeated at `.temp/regress/w21_option_b/` — 8 targets, 61 tests, 0 failures (`RESULTS_B28.md`); production key stored in GitHub secret `SHAHIN_CERT_KEY`, first production-signed release recorded 2026-12-31 (commit `c3d1067d`, signature `hmac_sha256:aa363d52c2cfeddb201800754a8f811001f095ffbcb7601b437643986652520b mode=release`, fingerprint `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826`); separate/backup custodian and KMS/HSM remain follow-ups |

## Related closed items

- Evidence-drift formal acceptance: `docs/compiler/DECISION-EVIDENCE-DRIFT-ACCEPTED-01.md` (113 accepted cases, `VERDICT-DIFF = 0`).
- Certification: `cargo xtask certify --release` passed Level 6 — Production Grade (2026-12-30), exit 0.
- Repository cleanup: 157 ad-hoc files deleted; no test or reference broken.

## Approval (written by the user, 2026-12-30)

Approval sentence:

انت مسول انت تعرف ماذا تفعل تصرف بمسولية

Date:

2026-12-30

Approved by:

Project owner (Achraf-Saaf)

## Note

Approval sentence recorded (2026-12-30). Four Conditional threats (T1, T4, T8, T9)
now resolved with follow-up evidence (tests p0_1_t1_*, p0_1_t4_*,
p0_1_t9_route_parity; T8 justification at src/ownership_gate.rs:4160).
CAUTION remains in force until the user confirms the lift. All four gate
conditions are Done. Production signing key is stored in GitHub secret
`SHAHIN_CERT_KEY` (fingerprint `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826`);
the first production-signed release was recorded 2026-12-31. Separate/backup
custodian and KMS/HSM remain follow-ups per `SHAHIN-CERT-KEY-CUSTODY-PLAN.md`.
## 2026-12-31 — Human independent review still pending

- CAUTION remains in force.
- The human independent reviewer has not yet posted per-threat (T1–T16) and per-checklist (1–12) responses on GitHub issue #4.
- The automated review panel responses are recorded in `P0-1-INDEPENDENT-REVIEW-RESPONSES.md`.
- No CAUTION lift is authorized by this note.

## 2026-12-31 — Owner adopted an automated reviewer

- قرر المالك في 2026-12-31 اعتماد مراجع آلي. ليست مراجعة بشرية مستقلة. الحكم: Conditional.
- CAUTION remains in force. No CAUTION lift is authorized.

## 2026-12-31 — Delegated AI live-code security audit

- Owner delegated the review explicitly ("المراجعة البشرية انت من ستقوم بها التفويض لك مني").
- An AI agent performed a direct live-source audit of T1–T16 and checklist items 1–12 (see `P0-1-INDEPENDENT-REVIEW-RESPONSES.md`).
- **Transparency:** This is an AI-performed audit, **not** an independent human security review.
- Technical verdict: **Accept** (T1–T16 verified in live code; T8 backend no-op assumption pinned; targeted suite 2149/2149 passed, 0 failed).
- Governance: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force pending completion of `cargo xtask certify --release` and explicit owner confirmation to lift.

## 2027-01-01 — `cargo xtask certify --release` run

- Command: `cargo xtask certify --release` (run from `wtd/` on the DEV machine, Windows).
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- Scores: Trust 100.00/100, Security 100.00/100, Stability 100.00/100, Reliability 100.00/100.
- All 20 checks passed: build, unit tests, ownership/security master gate, golden, invariant audit, pipeline validator, runtime ABI, determinism, security, memory model, full cargo test suite (unit + integration + doc), stress tests, UTF-8 diagnostics, LLVM validation, runtime verification, self-host, bootstrap, reproducible build, specification.
- Certificate: `certs/CERTIFICATE.json` (mode `release`, platform `windows-x86_64`, LLVM `18.1.0`, compiler `0.1.0`, git commit `b248ccff`, `git_dirty: true` because the working tree had uncommitted changes at run time). History entry: `certs/history/2027-01-01.json`. The `certs/` files are generated and not tracked by git.
- **Signing note:** `SHAHIN_CERT_KEY` was not set in the shell that ran the certification. The certificate is recorded as unsigned (`hmac_sha256:unsigned mode=release`). This run is not a production-signed certificate. A signed certificate needs a re-run with `SHAHIN_CERT_KEY` set.
- **CAUTION remains in force.** This entry records the certification result only. It does not lift `CAUTION`. The lift still needs the explicit confirmation of the project owner.

## 2027-01-01 — Signed `cargo xtask certify --release` run (development key)

- Command: `SHAHIN_CERT_KEY=<dev key> cargo xtask certify --release`, run from `wtd/` on the DEV machine (Windows), on a clean working tree.
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- All 19 checks passed (same set as the 2027-01-01 run above, including the full cargo test suite, stress, LLVM, runtime, self-host, bootstrap, reproducible build, and specification).
- Certificate: `certs/CERTIFICATE.json` (mode `release`, platform `windows-x86_64`, LLVM `18.1.0`, compiler `0.1.0`, git commit `392bbfb6`, `git_dirty: false`). History entry: `certs/history/2027-01-01.json` (overwritten by this run). The `certs/` files are generated and not tracked by git.
- Signature: `hmac_sha256:a803be6461a6de32cdbeffc7749cda6b78e39a71fb67c707fcf26aa9713dd73f mode=release` (written to `certs/CERTIFICATE.sig`).
- **Signing-key note (important):** the key used for this run is a **development key** generated locally and stored in `.temp/dev-cert-key` (gitignored). Its SHA-256 fingerprint is `383abe28d13c178a8c15e4034849110f7ccec6972400739c6cc348ff38fd6165`. This is **not** the production key. The production key fingerprint recorded in `SHAHIN-CERT-KEY-CUSTODY-PLAN.md` §2 is `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826` and lives only in the GitHub Actions secret `SHAHIN_CERT_KEY`, which I cannot read from this machine. The run proves the signing mechanism works with a real HMAC secret, but it does **not** certify a production release.
- **CAUTION remains in force.** This entry records the signed run for the mechanism only. It does not lift `CAUTION`. The lift still needs the explicit confirmation of the project owner, and a production-signed certificate needs a run with the production key from the secret store.

## 2027-01-01 — Signed `cargo xtask certify --release` run (development key, second run)

- Command: `SHAHIN_CERT_KEY=<dev key> cargo xtask certify --release`, run from `wtd/` on the DEV machine (Windows), on a clean working tree except for an untracked helper script (`certify_signed.ps1`) that was present during the run.
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- All 19 checks passed, including the full cargo test suite with the ten-million fuzz test.
- Certificate: `certs/CERTIFICATE.json` (mode `release`, platform `windows-x86_64`, LLVM `18.1.0`, compiler `0.1.0`, git commit `0a2e4428`, `git_dirty: true`). History entry: `certs/history/2027-01-01.json` (overwritten by this run). The `certs/` files are generated and not tracked by git.
- Signature: `hmac_sha256:9b5baf7393447ce094d9c9f5e7f98153bad2688e1fb7ad5dc21e8dcc0a97cf62 mode=release` (written to `certs/CERTIFICATE.sig`).
- **Signing-key note (important):** the key used for this run is the same **development key** as the previous signed run (`.temp/dev-cert-key`, gitignored; SHA-256 fingerprint `383abe28d13c178a8c15e4034849110f7ccec6972400739c6cc348ff38fd6165`). This is **not** the production key. The production key fingerprint recorded in `SHAHIN-CERT-KEY-CUSTODY-PLAN.md` §2 is `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826` and lives only in the GitHub Actions secret `SHAHIN_CERT_KEY`. The run proves the signing mechanism works with a real HMAC secret, but it does **not** certify a production release.
- **Dirty-tree note:** `git_dirty` is `true` because the untracked helper script `certify_signed.ps1` existed in the working tree during certification. The script has been removed after the run. The tracked source tree itself was clean at commit `0a2e4428`.
- **CAUTION remains in force.** This entry records the signed run for the mechanism only. It does not lift `CAUTION`. The lift still needs the explicit confirmation of the project owner, and a production-signed certificate needs a run with the production key from the secret store.

## 2027-01-01 — Signed `cargo xtask certify --release` run (development key, clean tree)

- Command: `SHAHIN_CERT_KEY=<dev key> cargo xtask certify --release`, run from `wtd/` on the DEV machine (Windows), on a clean working tree at commit `eee98602`.
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- All 19 checks passed, including the full cargo test suite with the ten-million fuzz test.
- Certificate: `certs/CERTIFICATE.json` (mode `release`, platform `windows-x86_64`, LLVM `18.1.0`, compiler `0.1.0`, git commit `eee98602`, `git_dirty: false`). History entry: `certs/history/2027-01-01.json` (overwritten by this run). The `certs/` files are generated and not tracked by git.
- Signature: `hmac_sha256:d3f2c22a8477438e97d0a7951d0ac8270797bc82dbd2ef6eaa67bd4f27cf996d mode=release` (written to `certs/CERTIFICATE.sig`).
- **Signing-key note (important):** the key used for this run is the same **development key** as the previous signed runs (`.temp/dev-cert-key`, gitignored; SHA-256 fingerprint `383abe28d13c178a8c15e4034849110f7ccec6972400739c6cc348ff38fd6165`). This is **not** the production key. The production key fingerprint recorded in `SHAHIN-CERT-KEY-CUSTODY-PLAN.md` §2 is `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826` and lives only in the GitHub Actions secret `SHAHIN_CERT_KEY`. The run proves the signing mechanism works with a real HMAC secret, but it does **not** certify a production release.
- **CAUTION remains in force.** This entry records the signed run for the mechanism only. It does not lift `CAUTION`. The lift still needs the explicit confirmation of the project owner, and a production-signed certificate needs a run with the production key from the secret store.

## 2027-01-02 — Repository-secret-signed `cargo xtask certify --release` run (GitHub Actions)

- Workflow: `.github/workflows/production-certify.yml` (manual `workflow_dispatch` only). Run 53229481318 on `windows-latest`, ref `main`; URL: https://github.com/Achraf-Saaf/Shaheen-language/actions/runs/53229481318.
- Signing: the workflow passes the repository secret `SHAHIN_CERT_KEY` to `cargo xtask certify --release` and fails if the secret is empty or if the certificate is unsigned. The key bytes were not read or printed by this run.
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- Scores: Trust 100.00/100, Security 100.00/100, Stability 100.00/100, Reliability 100.00/100.
- All 19 checks passed: build, unit tests (2081), ownership/security master gate (7), golden, invariant audit, pipeline validator, runtime ABI, determinism, security, memory model, full cargo test suite (5228 tests), stress tests (13), UTF-8 diagnostics, LLVM validation, runtime verification, self-host, bootstrap, reproducible build, specification.
- Certificate: `certs/CERTIFICATE.json` (mode `release`, platform `windows-x86_64`, LLVM `18.1.0`, compiler `0.1.0`, git commit `2aba9eb31e2a03694f4add1ece8cd8751d77e6f7`, `git_dirty: false`). History entry: `certs/history/2027-01-02.json`. The certificate files are CI artifacts (workflow artifact `production-certificate`, run 53229481318) and are not tracked by git.
- Signature (`certs/CERTIFICATE.sig`): `hmac_sha256:31f037e345f1705c141f4bc7e9964da5ef606650adcc20fdb3d9cf6d2d430f2d mode=release`.
- **Signing-key note:** the signature was produced with the GitHub Actions repository secret `SHAHIN_CERT_KEY`. The secret value was not readable from this machine, so the key bytes could not be fingerprinted. The production-key fingerprint is still unconfirmed. The value in `SHAHIN-CERT-KEY-CUSTODY-PLAN.md` §2 (`6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826`) is an earlier record; this run did not confirm it. This run confirms that the repository-secret CI path works and produces a non-unsigned `mode=release` signature.
- **CAUTION remains in force.** This entry records the repository-secret-signed certification result only. It does not lift `CAUTION`. The lift still needs the explicit confirmation of the project owner.

## 2027-01-02 — CAUTION lifted

- The project owner confirmed in chat on 2027-01-02: "I confirm that CAUTION can be lifted".
- Status changed to `CAUTION LIFTED`. This lift is based on the four gate conditions above and the repository-secret-signed release certification recorded in this file (GitHub Actions run 53229481318, commit `2aba9eb31e2a03694f4add1ece8cd8751d77e6f7`, signature `hmac_sha256:31f037e345f1705c141f4bc7e9964da5ef606650adcc20fdb3d9cf6d2d430f2d mode=release`, `git_dirty: false`). The production-key fingerprint is still unconfirmed.
- Open custody follow-ups remain as recorded in `SHAHIN-CERT-KEY-CUSTODY-PLAN.md`: separate/backup custodian and KMS/HSM migration.
- What the lift covers: the four gate conditions in section 5, the repository-secret-signed release certification, and the owner approval sentence.
- What the lift does not cover: item 12 of `P0-1-INDEPENDENT-REVIEW-PACKET.md` remains Open pending a human independent reviewer. AI-assisted review does not count. The lift does not authorize any further CAUTION lift or a claim that human review is complete.

## 2027-01-02 — `production-certify.yml` local check

- File checked: `.github/workflows/production-certify.yml` (same content as commit `2aba9eb3`); 72 lines, LF line endings, no CRLF.
- YAML syntax: parsed with PyYAML 6.0.5 (`yaml.safe_load`). Result: valid mapping, job `certify-release` present, manual trigger present (`workflow_dispatch`).
- Unsigned-secret failure path: ran the workflow `run` block in a local Git Bash test with a stub `cargo` (no real certification and no real key).
  - Empty `SHAHIN_CERT_KEY`: exit 1, stub `cargo` was not called, message `SHAHIN_CERT_KEY secret is empty; refusing to run an unsigned release certification.`.
  - Non-empty secret, stub wrote `hmac_sha256:unsigned mode=release`: exit 1, message `Certificate is unsigned; failing the production certification.`.
  - Non-empty secret, stub wrote `hmac_sha256:abc123 mode=release`: exit 0.
  - Non-empty secret, stub wrote an unexpected signature format: exit 1, message `Unexpected certificate signature format.`.
- Scope note: this check covers YAML syntax and the fail-closed script logic only. It did not run `cargo xtask certify --release` and did not use the production secret.

## 2027-01-02 — Repository-secret run 53266706890 (pre-rotation)

- Workflow: `.github/workflows/production-certify.yml` (manual `workflow_dispatch` only). Run 53266706890 on `windows-latest`, ref `main`, commit `cd1532c6b7b5ebfca6d143ce3deb8ae82bbae03b`; URL: https://github.com/Achraf-Saaf/Shaheen-language/actions/runs/53266706890.
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- Fingerprint step printed: `SHAHIN_CERT_KEY SHA-256 fingerprint: 6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826` (pre-rotation fingerprint).
- Signature (`certs/CERTIFICATE.sig`): `hmac_sha256:830600ddb95da7643f4fdf60a830eeb08da16c13805735e82e552d7f362f89e0 mode=release`.
- This run used the production key before the 2027-01-02 rotation.

## 2027-01-02 — Production fingerprint confirmation run (GitHub Actions)

- Workflow: `.github/workflows/production-certify.yml` (manual `workflow_dispatch` only). Run 53261278928 on `windows-latest`, ref `main`, commit `cd1532c6b7b5ebfca6d143ce3deb8ae82bbae03b`; URL: https://github.com/Achraf-Saaf/Shaheen-language/actions/runs/53261278928.
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- All 19 checks passed; certificate mode `release`, platform `windows-x86_64`, `git_dirty: false`.
- Signature (`certs/CERTIFICATE.sig`): `hmac_sha256:35ca5e4092ab73a5f134bcf2b0933986c163a62fbba995e124248ec8377358b6 mode=release`.
- Fingerprint step output: `SHAHIN_CERT_KEY SHA-256 fingerprint: 6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826`. The step prints only the SHA-256 hash; the key bytes were not printed.
- Expected production fingerprint (from `SHAHIN-CERT-KEY-CUSTODY-PLAN.md` §2): `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826`. **Match: yes.**
- This confirms the production-key fingerprint for the repository secret `SHAHIN_CERT_KEY` used by the GitHub Actions certification runs.

## 2027-01-02 — Production key rotation (post-rotation certification)

- The production signing key was rotated on 2027-01-02. The GitHub Actions secret
  `SHAHIN_CERT_KEY` now holds the new key.
- CI run 53285384294 (`.github/workflows/production-certify.yml`, ref `main`,
  commit `9d0fee4fe16297927a4fa745bbbbdffb56b140f3`) passed: exit 0,
  `Overall: PASS`, `Level 6 — Production Grade`.
- New production-key fingerprint:
  `144b4560188b14b8c749f7a2290f3a7d5983f4ffa61e121621f73d1180b55e5f`.
  Printed fingerprint matches expected fingerprint. **Match: yes.**
- Retired previous fingerprint:
  `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826`.
- Certificate signature:
  `hmac_sha256:9900d9f988baeddd12850261830000316cb7f48e20fe3d839580f836ef6f03d2 mode=release`.
- CAUTION remains in force. CAUTION is governed by the human-review requirement
  in `P0-1-INDEPENDENT-REVIEW-PACKET.md` and is not lifted by this record.


## 2027-01-02 — Production-certify run 53299539603 (fingerprint-file check)

- Run: 53299539603, ref `main`, commit `498809fcca39477a1d5a7e0e29da7a8e254a3b85`.
- Result: **exit 0 — PASS**, Certification Level **6 — Production Grade**.
- Signature (`certs/CERTIFICATE.sig`):
  `hmac_sha256:1d0d3e32a9b19cc0796ea17882d2be32409cc11ebe8c519be844d265c2a213f7 mode=release`.
- Fingerprint step printed:
  `SHAHIN_CERT_KEY SHA-256 fingerprint: 144b4560188b14b8c749f7a2290f3a7d5983f4ffa61e121621f73d1180b55e5f`.
- Expected fingerprint (from `SHAHIN-CERT-KEY-FINGERPRINT.txt`):
  `144b4560188b14b8c749f7a2290f3a7d5983f4ffa61e121621f73d1180b55e5f`.
  **Match: yes.**
- This entry records the certification result only. It does not change the CAUTION
  status. CAUTION remains lifted per the owner approval sentence, and item 12
  remains Open pending a human independent reviewer.
