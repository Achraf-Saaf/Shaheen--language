# Production Signing-Key Custody Plan — `SHAHIN_CERT_KEY`

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force. The owner approval sentence was recorded on 2027-01-02, but CAUTION is not lifted until a human independent reviewer posts on GitHub issue #4 (see `CAUTION-LIFT-RECORD.md`).
This document defines the custody plan for the production signing key used by
the Shahin compiler certification engine. It does not create or store a key.
No key material is committed to the repository.

## 1. What the key signs

- Mechanism: `src/certification_engine.rs` `write_artifacts()` reads the
  environment variable `SHAHIN_CERT_KEY`. If it is empty, the signature is
  recorded as `unsigned`. If it is set, the signature is
  `hmac_sha256:<hex>` over the canonical `CERTIFICATE.json` body, written to
  `certs/CERTIFICATE.sig` as `hmac_sha256:<hex> mode=<mode>`.
- The key is an HMAC-SHA256 secret. It is never embedded in source, never
  committed, and never printed in full. Only its SHA-256 fingerprint (of the
  key bytes) is recorded in evidence documents.
- The `certs/` directory is gitignored (`.gitignore` line 69). The signature
  file is a build artifact, not a committed source file.

## 2. Current state and custody decision (as of 2026-12-30)

- All signed Level 6 certifications to date used a **locally generated key**
  stored in `.temp/` (gitignored). The key bytes were never committed. Those
  signatures prove the mechanism, not production trust.
- Recorded key fingerprints (SHA-256 of key bytes) from development runs:
  - `44e7ea1ff498bb94ee80f1b8a7a51feec7ef4101ce59e965aaeec1a2338c4538`
  - `e96c02afbf0520255c068123208bc1580c597941841adc76514ce205870254b0`
  - `cbf5edb861d379f7a488f81b73bd884cec5671ac75167f993884b06e055fd249`
- **Production key generated and stored (2026-12-31).** Fingerprint
  `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826` was
  stored in the GitHub Actions encrypted repository secret `SHAHIN_CERT_KEY`
  (secret updated 2026-12-31T00:35:55Z). This fingerprint is **retired** as of
  2027-01-02, when the key was rotated. The old key bytes were not retained
  (the GitHub secret was overwritten), so signatures made with the retired key
  cannot be re-verified; only its fingerprint is recorded here.
  (secret updated 2026-12-31T00:35:55Z); the key bytes are not committed and
  the local `.temp/` copy was removed after signing. The first
  production-signed release was produced with this key: commit
  `c3d1067d4b505462c226c28baa621657c2233db2`, signature
  `hmac_sha256:aa363d52c2cfeddb201800754a8f811001f095ffbcb7601b437643986652520b mode=release`,
  `Overall: PASS`, `Level 6 — Production Grade`; recorded in
  `P0-4-SIGNED-RELEASE-PLAN.md` §5.7. Remaining custody follow-ups: a separate
  Release Engineering Lead / backup custodian and KMS/HSM migration.

## 11. Backup custodian and KMS/HSM migration

### Prerequisites checklist (before migration can start)

- [ ] Google Cloud project created and Cloud KMS enabled.
- [ ] Key ring created in the chosen region.
- [ ] Symmetric signing key created in the key ring.
- [ ] Service account created with `cloudkms.cryptoKeyVersions.useToSign` only.
- [ ] GitHub secret `GCP_KMS_SERVICE_ACCOUNT` set with the service account key.
- [ ] GitHub secret or variable set with the KMS key resource name.
- [ ] Backup custodian named (currently project owner, interim).

- **Backup custodian (interim):** Project owner. This is an interim assignment
  until a separate Release Engineering Lead is named. The backup custodian can
  perform production certification when the primary custodian is unavailable.
- **Selected KMS/HSM provider:** Google Cloud KMS. Provider configuration is
  not complete yet.
- **Backup custodian (current):** project owner (interim).
- **KMS key resource name:** not configured.
- **Implementation status:** future work. Blocked on Google Cloud KMS credentials.

### Credentials plan (Google Cloud KMS)

1. Create a Google Cloud service account with `cloudkms.cryptoKeyVersions.useToSign`
   only.
2. Store the service account key in GitHub Actions as a secret named
   `GCP_KMS_SERVICE_ACCOUNT`.
3. Store the KMS key resource name in a repository variable or secret.
4. Update `production-certify.yml` to sign with Cloud KMS and print only the
   key fingerprint.
5. Run the certification workflow and record the new fingerprint.
6. Keep the GitHub secret available for rollback for 30 days.
- **Concrete migration (Google Cloud KMS):**
  1. Create a Google Cloud project and enable Cloud KMS.
  2. Create a key ring and a symmetric encryption key for signing.
  3. Add a service account with `cloudkms.cryptoKeyVersions.useToSign` only.
  4. Store the service account key in GitHub Actions as a secret.
  5. Update `.github/workflows/production-certify.yml` to sign with Cloud KMS
     and print only the key fingerprint.
  6. Run the certification workflow and record the new fingerprint.
  7. Keep the GitHub secret available for rollback for 30 days, then remove it.
- **Current storage:** GitHub Actions encrypted repository secret
  `SHAHIN_CERT_KEY` (interim, software-backed).
- **Target storage:** a KMS or HSM-backed key, accessed by GitHub Actions
  through a short-lived, least-privilege credential. The key bytes must not be
  readable by CI or by humans.
- **Signature format:** unchanged. The certificate still uses
  `hmac_sha256:<hex> mode=release`. KMS/HSM changes only key storage and access.
- **Backup custodian:** project owner (interim). The backup custodian can run
  production certification if the primary custodian is unavailable.
- **Migration steps:**
  1. Choose a KMS/HSM provider and create a key with rotation enabled.
  2. Record the primary and backup custodians here.
  3. Add a least-privilege CI identity that can use the key for signing only.
  4. Store the old key in a separate secret (for example `SHAHIN_CERT_KEY_PREVIOUS`)
     for 30 days before overwriting `SHAHIN_CERT_KEY`.
  5. Update `.github/workflows/production-certify.yml` to sign with the KMS/HSM
     key and to print only the key fingerprint.
  5. Run the certification workflow and record the new fingerprint.
  6. Keep the GitHub secret available for rollback for 30 days, then remove it.
- **Rotation after migration:**
  1. Create a new key version in the KMS/HSM.
  2. Run the certification workflow and record the new fingerprint.
  3. Mark the old key version retired with the rotation date.
  4. Keep the old key version available for 30 days, then delete it.
- Status: interim backup custodian assigned. KMS/HSM migration not started; no
  KMS/HSM provider is configured yet.
- **Key rotated (2027-01-02).** A new production key was generated and stored
  in the GitHub Actions encrypted repository secret `SHAHIN_CERT_KEY`. The
  workflow run 53285384294 printed its SHA-256 fingerprint without printing the
  key:
  `144b4560188b14b8c749f7a2290f3a7d5983f4ffa61e121621f73d1180b55e5f`.
  This is the current production-key fingerprint.
  CI expected fingerprint: `144b4560188b14b8c749f7a2290f3a7d5983f4ffa61e121621f73d1180b55e5f`.
  The run passed
  (`Overall: PASS`, `Level 6 — Production Grade`). The previous fingerprint
  `6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826` is
  retired as of this rotation.

## 3. Owner (defined)

- **Production custodian (role):** Release Engineering Lead. This role owns
  the production signing key and is responsible for every production
  certification. The role is named, not a personal account, so custody
  survives a person leaving.
- **Interim custodian (current):** Project owner (GitHub account
  `Achraf-Saaf`) holds custody until a separate Release Engineering Lead is
  appointed. While the interim custodian is in place, the custody is single
  person and does not yet prove full production independence; the appointment
  of a separate custodian is a tracked follow-up.
- **Backup custodian:** unassigned as of 2026-12-30. The project owner has no
  second person available at this time. Custody is therefore single-person
  (interim custodian only) and does not yet satisfy the independence
  requirement of section 3. Appointing a backup custodian who can execute
  rotation and revocation (sections 5 and 6) without the primary is a tracked
  follow-up; until then, the interim custodian is the sole holder and the
  production-trust definition in section 8 item 1 is not met.
- **Independence:** the custodian must be independent of the author of the
  threat model and of the gate code (same rule as P0 condition 1 item 12).
  The interim custodian does not satisfy this; a separate custodian is
  required for production trust.
- **Responsibilities of the custodian:**
  - Generate and store the production key in the secret manager (section 4).
  - Inject the key into the release build environment as `SHAHIN_CERT_KEY`.
  - Record only the key fingerprint in evidence documents, never the key.
  - Run or witness every production certification that uses the key.
  - Execute rotation and revocation per sections 5 and 6.
  - Keep the production-key fingerprint mapping current in
    `P0-4-SIGNED-RELEASE-PLAN.md` §5.

## 4. Storage (defined)

- **Secret manager provider (named):** GitHub Actions encrypted repository
  secrets (provider: GitHub). The production key is stored as the repository
  secret `SHAHIN_CERT_KEY`, scoped to the release job. This is the named
  provider for the current repository: the value is encrypted at rest, masked
  in logs, and injected as an environment variable only into the release job.
  It is not a KMS/HSM and does not provide hardware-backed key protection.
- **Production key storage (interim, defined):** as above — GitHub Actions
  encrypted repository secret `SHAHIN_CERT_KEY`. This is the minimum
  acceptable store while no cloud KMS is available.
- **Production key storage (target):** a cloud key management service (KMS)
  or hardware security module (HSM) that exposes the secret to the CI release
  job as `SHAHIN_CERT_KEY`. Upgrade from the interim store to the target
  store is a tracked follow-up; the interim store is acceptable only while
  the project has no KMS available. The upgrade must not change the
  signature format or the verification procedure (section 7).
- **CI injection:** the release job reads `SHAHIN_CERT_KEY` from the store
  at runtime (see `.github/workflows/shahin-ci.yml`, release job). The value
  must not appear in logs, in commit messages, or in issue comments. The
  release job must fail if the secret is empty, so an unsigned build can
  never be published as a production release.
- **Development keys:** may be stored in `.temp/` (gitignored) for local
  certification runs. Development keys must never be used to sign a release
  that ships to users. A development key fingerprint must never equal a
  production key fingerprint.
- **Prohibited locations:** source tree, git history, issue trackers, chat
  logs, and any file tracked by git. `.temp/` is acceptable for development
  keys only because it is gitignored.
- **Fingerprint record:** the SHA-256 fingerprint of the production key bytes
  is recorded in `P0-4-SIGNED-RELEASE-PLAN.md` §5. This is the only
  key-derived value that may be stored in the repository.

## 5. Rotation

- **Trigger events (rotate immediately on any of these):**
  - Suspected or confirmed key exposure (key appears in logs, commits, or
    chat).
  - Departure or role change of a custodian.
  - Scheduled rotation: every 90 days for production keys.
  - Algorithm or length upgrade (e.g. moving from SHA-256 to a stronger
    digest) requires a new key and a new signature format version.
- **Rotation procedure:**
  1. Generate a new key in the secret manager. Do not overwrite the old key
     until step 4 completes.
  2. Run `cargo xtask certify --release` with the new key. Confirm
     `Overall: PASS` and `Level 6 — Production Grade`.
  3. Record the new key fingerprint in the evidence document. Mark the old
     fingerprint as retired with its retirement date.
  4. Switch the CI secret to the new key. Keep the old key available for
     verification of prior releases for 30 days.
  5. After 30 days, delete the old key from the secret manager.
- **Verification of old signatures:** prior releases signed with the retired
  key remain valid for verification. The verifier must know which key
  fingerprint signed which release. This mapping is recorded in the
  certification evidence document.

## 6. Revocation

- **Trigger events (revoke immediately on any of these):**
  - Confirmed key compromise.
  - Loss of control of the secret manager account.
  - A custodian is found to have acted outside the custody policy.
- **Revocation procedure:**
  1. Delete the key from the secret manager immediately.
  2. Mark the key fingerprint as revoked in the evidence document with the
     revocation date and reason.
  3. Any release signed with the revoked key is no longer trusted. Re-run
     certification with a new key and re-sign all affected releases.
  4. Notify all parties that consume signed releases. Publish the revoked
     fingerprint so verifiers can reject signatures made with it.
  5. Investigate the cause of compromise and document findings.
- **No partial revocation:** a key is either fully valid or fully revoked.
  There is no "reduced trust" state.

## 7. Verification

- A release is verified by re-running
  `SHAHIN_CERT_KEY=<key> cargo xtask certify --release` and comparing the
  resulting signature in `certs/CERTIFICATE.sig` with the published signature.
- If the key is unavailable, the signature is `unsigned` and the release
  cannot be verified as signed. An unsigned release is not a production
  release.
- The verifier records the key fingerprint used and confirms it is not on
  the revoked list.

## 8. How the certify signature proves production trust (definition of done)

The certify signature proves production trust only when all of these are
true. A signature from a development key proves only that the mechanism
works.

1. A named custodian (section 3) generated the key and holds custody.
2. The key lives in the production store (section 4), not in `.temp/`.
3. The release job injects `SHAHIN_CERT_KEY` from the store and fails if it is
   empty.
4. `cargo xtask certify --release` exits 0 with `Level 6 — Production Grade`
   and the signature is `hmac_sha256:<hex> mode=release`.
5. The production key fingerprint (not a development fingerprint) is recorded
   in `P0-4-SIGNED-RELEASE-PLAN.md` §5 together with the certified commit.
6. The fingerprint is not on the revoked list (section 6).

Until items 1–6 are met, the signature is evidence of the mechanism only.

## 10. Scheduled rotation reminder

- Last rotation: 2027-01-02 (CI run 53285384294; new fingerprint
  `144b4560188b14b8c749f7a2290f3a7d5983f4ffa61e121621f73d1180b55e5f`).
- Next scheduled rotation due: 2027-04-02 (90 days after the last rotation).
  The due date is stored in `SHAHIN-CERT-KEY-ROTATION-DUE.txt`.
- Automated reminder: `.github/workflows/key-rotation-reminder.yml` runs daily
  and opens a tracking issue 7 days before the due date. It does not lift
  CAUTION.

### Checklist for recording a new fingerprint

1. Generate a new key in the secret manager.
2. Store the old key in a separate secret (for example
   `SHAHIN_CERT_KEY_PREVIOUS`) for 30 days.
3. Set `SHAHIN_CERT_KEY` to the new key without overwriting the old key until
   the new run passes.
4. Run `.github/workflows/production-certify.yml` on `main`.
5. Copy the printed `SHAHIN_CERT_KEY SHA-256 fingerprint: <hash>` from the
   workflow log.
6. Confirm the run passes with `Overall: PASS`, `Level 6 — Production Grade`,
   and a non-unsigned `mode=release` signature.
7. Update this plan: add the new fingerprint, and mark the previous fingerprint
   as retired with the rotation date.
8. Update `P0-4-SIGNED-RELEASE-PLAN.md` and `CAUTION-LIFT-RECORD.md` with the
   run commit, signature, and fingerprint result.
9. Commit and push the doc changes.
10. Keep the old key available for 30 days, then delete it.
11. Update `SHAHIN-CERT-KEY-ROTATION-DUE.txt` with the new due date (90 days
    after rotation).
12. Update `docs/compiler/SHAHIN-CERT-KEY-FINGERPRINT.txt` with the new
    fingerprint so the workflow check stays in sync.

### Copying the current key before rotation

Before overwriting `SHAHIN_CERT_KEY`, create `SHAHIN_CERT_KEY_PREVIOUS` with
the current key value. Use the GitHub repository settings UI or a trusted
secret manager. Do not print the key value in a terminal or commit it.

## 9. What this plan does not do

- It does not generate or store the production key. The custodian generates
  the key and stores it in the store defined in section 4.
- It does not lift CAUTION. CAUTION stays in force until the user writes the
  exact approval sentence in `CAUTION-LIFT-RECORD.md`.
- The B28 chain harness has been recreated (`.temp/regress/w21_option_b/`);
  condition 4 is closed on the chain-repeat axis. Production trust still
  requires items 1–6 in section 8.


## 12. Old key overwritten during rotation (2027-01-02)

The old production key was overwritten during the 2027-01-02 rotation and
cannot be re-verified. The old fingerprint
`6cc464df3f99199d9e8270da84f19e7e184197968019bb8be9fca4fac93e5826` is
marked retired. Evidence that remains:

- GitHub Actions run `53266706890` (commit `cd1532c6`) with signature
  `hmac_sha256:830600ddb95da7643f4fdf60a830eeb08da16c13805735e82e552d7f362f89e0
  mode=release` and fingerprint `6cc...`.
- `P0-4-SIGNED-RELEASE-PLAN.md` section 5.9 records the old run and fingerprint.
- `CAUTION-LIFT-RECORD.md` lists the retired fingerprint.
