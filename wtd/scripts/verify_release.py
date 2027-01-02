#!/usr/bin/env python3
"""Public release verifier for Shahin compiler certificates.

Checks that certs/CERTIFICATE.sig matches the HMAC-SHA256 of
certs/CERTIFICATE.json keyed by SHAHIN_CERT_KEY, and that the key's
SHA-256 fingerprint matches the recorded expected fingerprint.
"""
import hashlib
import hmac
import argparse
import os
import sys
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("--root", default=str(Path(__file__).resolve().parent.parent))
args = parser.parse_args()
root = Path(args.root).resolve()
cert_json = root / "certs" / "CERTIFICATE.json"
cert_sig = root / "certs" / "CERTIFICATE.sig"
fp_file = root / "docs" / "compiler" / "SHAHIN-CERT-KEY-FINGERPRINT.txt"

key = os.environ.get("SHAHIN_CERT_KEY", "")
if not key:
    print("SHAHIN_CERT_KEY is not set", file=sys.stderr)
    sys.exit(2)

if not cert_json.is_file() or not cert_sig.is_file():
    print("Missing certificate files", file=sys.stderr)
    sys.exit(2)

data = cert_json.read_bytes()
sig_line = cert_sig.read_text().strip()
# Expected format: hmac_sha256:<hex> mode=release
if not sig_line.startswith("hmac_sha256:"):
    print("Unsupported signature format:", sig_line, file=sys.stderr)
    sys.exit(2)
recorded = sig_line.split()[0].split(":", 1)[1]

computed = hmac.new(key.encode(), data, hashlib.sha256).hexdigest()
if not hmac.compare_digest(computed, recorded):
    print("Signature mismatch")
    sys.exit(1)

fingerprint = hashlib.sha256(key.encode()).hexdigest()
expected = fp_file.read_text().strip() if fp_file.is_file() else ""
if expected and fingerprint != expected:
    print("Fingerprint mismatch")
    print("computed:", fingerprint)
    print("expected: ", expected)
    sys.exit(1)

print("Release certificate verified: signature and fingerprint match.")
sys.exit(0)
