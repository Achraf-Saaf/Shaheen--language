# Production Signing-Key Custody Plan — `SHAHIN_CERT_KEY`

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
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

## 2. Current state (as of 2026-12-30)

- All signed Level 6 certifications to date used a **locally generated key**
  stored in `.temp/` (gitignored). The key bytes were never committed.
- Recorded key fingerprints (SHA-256 of key bytes):
  - `44e7ea1ff498bb94ee80f1b8a7a51feec7ef4101ce59e965aaeec1a2338c4538`
  - `e96c02afbf0520255c068123208bc1580c597941841adc76514ce205870254b0`
  - `cbf5edb861d379f7a488f81b73bd884cec5671ac75167f993884b06e055fd249`
- **Production key custody is not defined.** This is a concrete blocker for
  P0 condition 4. The local key proves the mechanism works; it does not
  prove production key custody.

## 3. Owner

- **Primary owner (key custodian):** to be assigned. Recommended: the release
  engineering lead (a role, not a personal account). Until assigned, the
  project owner (GitHub account `Achraf-Saaf`) holds custody of the
  development key only.
- **Backup custodian:** to be assigned. Must be a different person from the
  primary owner.
- **Independence:** the key custodian must be independent of the author of the
  threat model and of the gate code (same independence rule as P0 condition 1
  item 12).
- **Responsibilities of the custodian:**
  - Generate and store the production key.
  - Inject the key into the release build environment as `SHAHIN_CERT_KEY`.
  - Record only the key fingerprint in evidence documents, never the key.
  - Run or witness every production certification that uses the key.
  - Execute rotation and revocation per sections 5 and 6.

## 4. Storage

- **Production key storage:** a secret manager, not a file on a developer
  machine. Recommended options: a cloud key management service (KMS) or a
  hardware security module (HSM) that exposes the secret to the CI release
  job as an environment variable. The exact provider is to be chosen; the
  requirement is that the key is never written to disk in plaintext outside
  the secret manager.
- **Development keys:** may be stored in `.temp/` (gitignored) for local
  certification runs. Development keys must never be used to sign a release
  that ships to users.
- **CI injection:** the release job reads `SHAHIN_CERT_KEY` from the secret
  manager at runtime. The value must not appear in logs, in commit messages,
  or in issue comments.
- **Prohibited locations:** source tree, git history, issue trackers, chat
  logs, and any file tracked by git. `.temp/` is acceptable for development
  keys only because it is gitignored.
- **Fingerprint record:** the SHA-256 fingerprint of the key bytes is
  recorded in the certification evidence document (e.g.
  `P0-4-SIGNED-RELEASE-PLAN.md` §5). This is the only key-derived value
  that may be stored in the repository.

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

## 8. What this plan does not do

- It does not generate or store a production key. Key generation and storage
  require a decision on the secret manager provider and an assigned custodian.
- It does not lift CAUTION. CAUTION stays in force until the user writes the
  exact approval sentence in `CAUTION-LIFT-RECORD.md`.
- It does not close P0 condition 4. The B28 chain harness remains absent and
  the production key remains undefined.