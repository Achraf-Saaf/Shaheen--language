# SH-AUDIT-SHA256-LENGTH-ENCODING-FIX-01

Status: **FIXED** (source + verification)
Scope: `certification_engine::sha256` length encoding
Discovered by: `ownership_gate::shadow::tests::sha256_known_answer`
Date: 2026-10-25

---

## 1. Defect

`src/certification_engine.rs::sha256` appended the message length in **bytes**
instead of **bits** to the final padding block:

```rust
// before
message.extend_from_slice(&(len as u64).to_be_bytes());
// after
message.extend_from_slice(&((len as u64).wrapping_mul(8)).to_be_bytes());
```

FIPS 180-4 / RFC 6234 require the 64-bit big-endian field to hold the message
length in bits. The defect is invisible for inputs whose byte length is 0
(`0 * 8 == 0`), which is why `sha256("")` matched the standard vector while
every non-empty input was wrong.

## 2. Observed failure

```
left:  203b1d9016060802fe5ef80436611159de1868b58d44940e3d3979eab5f4d193
right: ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
```

`left` is the pre-fix digest of `"abc"`; `right` is the FIPS 180-4 vector.

## 3. Blast radius

`sha256` / `sha256_hex` is the digest authority used by:

- `certification_engine`: compiler/runtime file hashes, certificate body
  digests, and `hmac_sha256_hex` (certificate signature when
  `SHAHIN_CERT_KEY` is set);
- `ownership_gate::shadow`: witness digests, TCB build digest, and
  `compilation_id` / manifest content-address;
- `hash_file_if_exists` and every consumer of those values.

Because both producer and verifier used the same non-standard function, the
internal sign/verify path stayed self-consistent; the digest was simply not
SHA-256. Any external verifier (standard `sha256sum`, OpenSSL, CI, or a future
independent oracle) would disagree, and pre-fix certificates/manifests are not
reproducible against the standard. This is a correctness/interoperability
defect in a security-relevant primitive, not a signature-forgery bug.

## 4. Verification

```
cargo test --lib ownership_gate
  test result: ok. 151 passed; 0 failed; 0 ignored

cargo test --lib
  test result: FAILED. 1822 passed; 12 failed; 7 ignored
```

Of the 12, **8 are environmental** (`tempfile` cannot create `.tmp*` under
`A:\Temp` from cargo child processes; Access Denied). All 8 pass when `TEMP`
points inside the workspace:

```
cargo test --lib diagnostics::report::tests   -> 3 passed
cargo test --lib qamar::compile::tests        -> 6 passed
```

The remaining **4** are pre-existing array-ownership gaps
(`tests::test_array_for_loop`, `test_array_full_pipeline_multi_use`,
`test_array_get_operations`, `test_array_set_get_operations`): the semantic
guard conservatively treats the untyped extern element type `غير معروف`
(unknown) as drop-owning and rejects raw indexed access. This is the documented
Debt-002 surface, not a regression from this fix.

`sha256("")` remains `e3b0c442...`; `sha256("abc")` now equals the FIPS vector.

## 5. Residual / follow-up

- Regenerate any persisted certificates/manifests produced before this fix;
  their digests are non-standard.
- Add further known-answer vectors (multi-block, 55/56/64-byte boundaries) if
  the digest surface grows; the single `"abc"` vector is the regression anchor
  that caught this defect.
- The 4 array tests and the `A:\Temp` sandbox restriction are tracked
  separately.
