//! F3 / `AO-OWNERSHIP-SIGNATURE-KEY-01` - the name-equivalence boundary of the
//! ownership signature registry, pinned as CLI cells.
//!
//! The registry keys its table by the function name as it arrives
//! (`FunctionOwnershipTable::register` / `::get` in `src/ownership.rs`), and both
//! sides receive their name from the lexer. The lexer folds Arabic orthography in
//! identifiers (`src/lexer.rs::normalize_char`): `U+0629 -> U+0647`, `U+0623 / U+0625
//! / U+0622 -> U+0627`, `U+0649 -> U+064A`. These cells pin the consequence:
//!
//!  * `positive_*` cells assert that the folded spellings ARE the same symbol, so a
//!    definition and a call that differ only by that folding must resolve and be
//!    accepted. They fail if someone introduces a second, divergent normalisation.
//!  * `negative_*` cells assert that spellings which are NOT equal after folding stay
//!    distinct: they must never be silently merged into an accepted program.
//!
//! Arabic Script is embedded as `\u{...}` escapes so this file stays ASCII-only
//! (standing rule in `tests/cli_partial_move_verdict_cells.rs`).

use std::path::Path;
use std::process::Command;

/// Defined with `U+0629` (ta marbuta), called with `U+0647` (ha).
const POS_TA_MARBUTA: &str = "\u{62f}\u{627}\u{644}\u{629} \u{62a}\u{62d}\u{64a}\u{629}(\u{633}: \u{646}\u{635}) -> \u{646}\u{635} {\n    \u{627}\u{631}\u{62c}\u{639} \u{633}\n}\n\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{62a}\u{62d}\u{64a}\u{647}(\"\u{623}\")\n    \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{646})\n}\n";

/// Defined with `U+0623` (alef with hamza), called with bare alef `U+0627`.
const POS_HAMZA_ALEF: &str = "\u{62f}\u{627}\u{644}\u{629} \u{623}\u{62d}\u{645}\u{631}() -> \u{639}\u{62f}\u{62f} {\n    \u{627}\u{631}\u{62c}\u{639} 3\n}\n\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{627}\u{62d}\u{645}\u{631}()\n    \u{627}\u{637}\u{628}\u{639}(\u{639})\n}\n";

/// A leading underscore is part of the identifier on both sides.
const POS_LEADING_UNDERSCORE: &str = "\u{62f}\u{627}\u{644}\u{629} _\u{633}() -> \u{639}\u{62f}\u{62f} {\n    \u{627}\u{631}\u{62c}\u{639} 1\n}\n\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = _\u{633}()\n    \u{627}\u{637}\u{628}\u{639}(\u{639})\n}\n";

/// `U+0646` vs `U+0647` differ in the LAST letter -- two different symbols.
const NEG_DIFFERENT_LAST_LETTER: &str = "\u{62f}\u{627}\u{644}\u{629} \u{62a}\u{62d}\u{64a}\u{646}() -> \u{639}\u{62f}\u{62f} {\n    \u{627}\u{631}\u{62c}\u{639} 1\n}\n\n\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = \u{62a}\u{62d}\u{64a}\u{647}()\n    \u{627}\u{637}\u{628}\u{639}(\u{639})\n}\n";

/// The long name (array_new, ending in ta-marbuta) vs the short one (ending in daal): a suffix is not orthography. The shorter name
/// is never defined, so it must not resolve to the longer one.
const NEG_SUFFIX_VARIANT: &str = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645} = \u{645}\u{635}\u{641}\u{648}\u{641}\u{647}_\u{62c}\u{62f}\u{64a}\u{62f}(3)\n    \u{627}\u{637}\u{628}\u{639}(\u{645})\n}\n";

fn run(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg(&path)
        .output()
        .expect("run shahin");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

fn assert_accept(label: &str, src: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, _code) = run(dir.path(), &format!("{label}.sha"), src);
    assert!(
        out.contains("[GATE-REPORT] verdict=Accept"),
        "{label}: expected Accept:\n{out}"
    );
    assert!(
        !out.contains("E30003"),
        "{label}: an equivalent spelling must not lose its signature:\n{out}"
    );
    out
}

fn assert_not_accept(label: &str, src: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, _code) = run(dir.path(), &format!("{label}.sha"), src);
    assert!(
        !out.contains("[GATE-REPORT] verdict=Accept"),
        "{label}: a DIFFERENT name must never be silently merged into an accepted \
         program:\n{out}"
    );
    out
}

// ---------------------------------------------------------------------------
// Positive: the lexer's folding makes these the SAME symbol.
// ---------------------------------------------------------------------------

#[test]
fn positive_ta_marbuta_and_ha_are_the_same_function() {
    assert_accept("f3_pos_ta_marbuta", POS_TA_MARBUTA);
}

#[test]
fn positive_hamza_alef_and_bare_alef_are_the_same_function() {
    assert_accept("f3_pos_hamza", POS_HAMZA_ALEF);
}

#[test]
fn positive_leading_underscore_is_part_of_the_name() {
    assert_accept("f3_pos_underscore", POS_LEADING_UNDERSCORE);
}

// ---------------------------------------------------------------------------
// Negative: these are different symbols and must stay different.
// ---------------------------------------------------------------------------

#[test]
fn negative_different_last_letter_is_not_the_same_function() {
    let out = assert_not_accept("f3_neg_last_letter", NEG_DIFFERENT_LAST_LETTER);
    // AO-E30003-DIAGNOSTIC-CONTRACT-01 / AO-OWNERSHIP-SIGNATURE-AXIS-01: an unknown
    // callee on the call-ownership axis is reported as `E30010` at the call site —
    // "no ownership signature registered under this name" — instead of the older
    // "unknown function" wording. The point of this cell is that the folded name is
    // NOT merged with the declared one, and every one of these three codes says so;
    // E30010 is simply the code the axis now uses. Measured: the call to `تحيه`
    // produces `[errorE30010] توقيع الملكية مفقود للدالة 'تحيه'`.
    assert!(
        out.contains("E20001") || out.contains("E30003") || out.contains("E30010"),
        "the miss must be reported (undefined function, unusable signature, or missing \
         ownership signature):\n{out}"
    );
}

#[test]
fn negative_suffix_variant_does_not_resolve_to_the_longer_builtin() {
    let out = assert_not_accept("f3_neg_suffix", NEG_SUFFIX_VARIANT);
    // Same restatement as above: `مصفوفه_جديد` is a different symbol from
    // `مصفوفة_ جديد`-style longer names and must not borrow their signature; the axis
    // now says that with E30010 rather than E30003.
    assert!(
        out.contains("E30003") || out.contains("E20001") || out.contains("E30010"),
        "the shorter name must not borrow the longer name's signature:\n{out}"
    );
}
