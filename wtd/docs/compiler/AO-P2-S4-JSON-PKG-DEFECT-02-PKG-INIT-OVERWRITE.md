# AO-P2-S4-JSON-PKG-DEFECT-02 — `--pkg init` overwrites existing manifest and reports success after failed source creation (recorded before fix)

**Slice:** P2 / S4 — packages.
**Recorded:** 2026-12-23, before any edit to `src/main.rs` or
`src/package_manager.rs`.
**Frozen basis:** `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` §0/§2.
**Probe:** `%TEMP%\s4pkg_precise.py`.

## Measured baseline

1. **Existing manifest overwritten silently.** In a freshly initialized
   project (`name = "أصلي"`, manifest edited to `name = "مخصص"`), running
   `shahin --pkg init ثاني` exits `0`, prints the success line, and rewrites
   `shahin.toml` with `name = "ثاني"`. The previous manifest content is lost.
   `src/main.sha` that already existed is preserved (`// CUSTOM MAIN\n`
   remained), so the overwrite is manifest-only.
2. **False success when `src` cannot be created.** When `src` exists as a
   regular file, `shahin --pkg init تطبيق` exits `0` and prints
   `✅ تم إنشاء حزمة ...` while only `shahin.toml` and the blocking `src` file
   exist; no `src/main.sha` is created and the `create_dir_all` error is
   ignored (`let _ =`).
3. **Library drift.** `PackageManager::init` in `src/package_manager.rs`
   writes `shahin.toml` unconditionally (same overwrite behavior) and writes a
   different, older template (`داله رئيسي()` / `اطبع(...)` / `رئيسي()`) than
   the CLI template (`دالة رئيسية() -> عدد` / `اطبع_نص("مرحبا من شاهين")`).

The older template was separately measured to compile on both routes
(`%TEMP%\s4libinit.py`), so the defect is contract drift and overwrite/false
success, not a compile crash.

## Fix direction

- Add explicit existing-manifest refusal (new `PackageError` variant) in
  `PackageManager::init`, create `src` with error propagation before writing
  the manifest, preserve existing `src/main.sha`, and use the single current
  template in both library and CLI.
- Make CLI `--pkg init` delegate to that implementation and exit `1` with a
  diagnostic on error.

Guards: controls 7 and 14 in `tests/p2_s4_json_pkg_controls.rs`; mutation
`p2s4-pkg-init-overwrites-existing`.
