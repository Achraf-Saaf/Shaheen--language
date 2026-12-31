# MILESTONE — P4/S8: M6 packaging and documentation

**Date:** 2026-12-30 · **Status:** closed by measurement (slice scope)
**Prereg:** `docs/compiler/AO-P4-S8-M6-PACKAGING-PREREG-01.md`
(SHA-256 `7A2FF7ED…A565E`)
**Results:** `docs/compiler/RESULTS_P4_S8_M6_PACKAGING.md`

## Delivered

| M6 item | Mechanism | Result |
|---|---|---|
| Sidecar as Tauri externalBin | `tauri.conf.json` `bundle.externalBin` + `binaries/shahin-lsp-<triple>.exe` staging | config + script + gitignore; installer build deferred (declared) |
| Version handshake | `verify_version_pair` in `lsp_client.rs`: `serverInfo.version` vs sibling `shahin.exe --version` | fail-closed on mismatch/missing/unparseable; applies to explicit overrides too |
| `--version` surface | `shahin --version`, `shahin-lsp --version` early-exit | both print `0.1.0`, exit 0, debug+release |
| Single version source | `server_info.version = env!("CARGO_PKG_VERSION")` | no second hardcoded literal |
| Bundled resolution | `lsp_start` probes exe-dir then resource-dir | `SidecarSource::Bundled` last in resolver order |
| Staging automation | `bundle-sidecar.ps1` + `tauri.ps1` auto-stage (debug for dev, release for build) | `npm run bundle:sidecar` refuses missing artifacts |
| Docs | README LSP/packaging section + stale-claim fix; E2E-SWEEP §8 debt addendum | honest limits recorded |

## Numbers

- `lsp_transport` **22/22** · root `p4_s8` **2/2 debug + 2/2 release**
- `bundle-config.test.mjs` **5/5** · `npm test` **84/84** · `tsc && vite build` green
- Mutation gate: **3/3 killed, 3/3 restored byte-identical**
  (`tools/mutations/p4-s8-m6-packaging-2026-12-30.json`)

## Declared limits

- Handshake compares version strings, not binary provenance.
- `tauri build` not run — no installer artifact claimed.
- Packaged install needs `shahin.exe` beside the sidecar for the handshake;
  bundling the compiler binary itself is follow-up work.
- `CAUTION` remains; P5 re-certification of HEAD still required.
- **P4 is not closed**: IDE-program milestone **M4** (run-path diagnostic
  truth — DEBT-E2E-05/06/07) remains the only open milestone; M4.4's
  agreement gate already exists (`tests/tooling_agreement.rs`, S2) but on
  the lint channel, not the run path.
