//! S1b (`AO-RUNTIME-SOUNDNESS-01`) - an enum destructor must free its payload only when
//! the ACTIVE variant owns it.
//!
//! Measured defect: `tests/features/test_generics_enum.wtd` -- an enum with one number
//! variant and one text variant, binding the NUMBER variant:
//!
//! `text
//! type Result<T> { Ok(T), Err(text) }
//! func Main() { var n = Result::Ok(42); return 0 }
//! ``
//!
//! Pre-fix IR freed the payload slot unconditionally, turning the number into a pointer:
//!
//! `text
//! %6 = load i64, i64* %payload
//! %7 = inttoptr i64 %6 to i8*
//! call void @shahin_free(i8* %7)      ; free((void*)42)  -> 0xc0000374
//! ``
//!
//! After the fix the destructor loads the discriminant and frees only when it selects an
//! owning variant (`icmp eq i64 %tag, 1` + non-null check). The cell runs the real binary,
//! which compiles AND runs the program, so a corrupted heap shows up as a non-zero exit.
//!
//! Arabic Script is embedded as `esc` escapes so this file stays ASCII-only.

use std::path::Path;
use std::process::Command;

const S1B_ENUM_NUMBER_VARIANT: &str = "\u{646}\u{648}\u{639} \u{646}\u{62a}\u{64a}\u{62c}\u{647}<\u{62a}> {
    \u{646}\u{62c}\u{627}\u{62d}(\u{62a}),
    \u{641}\u{634}\u{644}(\u{646}\u{635})
}

\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}() {
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{646}\u{62a}\u{64a}\u{62c}\u{647}::\u{646}\u{62c}\u{627}\u{62d}(42)
    \u{627}\u{631}\u{62c}\u{639} 0
}
";

fn run_program(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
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

#[test]
fn s1b_enum_number_variant_is_not_freed_as_a_pointer() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "s1b_enum.sha", S1B_ENUM_NUMBER_VARIANT);
    assert!(
        !out.contains("0xc0000374"),
        "the enum destructor must not free a numeric payload as a pointer:\n{out}"
    );
    assert_eq!(
        code,
        Some(0),
        "the program must compile and run cleanly (pre-fix: heap corruption):\n{out}"
    );
}
