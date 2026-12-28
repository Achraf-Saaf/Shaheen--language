#![cfg(target_os = "windows")]
//! Integer-width audit controls (P3).
//!
//! These controls pin the LLVM IR width conversions that the earlier G4/F1
//! controls did not cover:
//!
//! * a widening `عدد32` -> `عدد` (function return, unary negation, arithmetic
//!   result, struct field) must sign-extend, never zero-extend;
//! * a signed comparison between an `عدد32` and an `عدد` must promote with
//!   `sext` before `icmp slt`;
//! * mixed-width arithmetic (`عدد32` with `عدد64`) must promote to the wider
//!   type instead of emitting `add i32 %a, %b` with an `i64` operand;
//! * a C extern `عدد32` result stored in an `عدد` local keeps its sign.
//!
//! Every control runs on both routes (`--arena` off and on).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn compile_and_run(
    arena: bool,
    source: &str,
    extra_args: &[&str],
) -> (i32, String, String) {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source_path).current_dir(dir.path());
    if arena {
        cmd.arg("--arena");
    }
    for a in extra_args {
        cmd.arg(*a);
    }
    let out = cmd.output().expect("run shahin");
    let code = out.status.code().unwrap_or(-99);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if code != 0 {
        return (code, combined, String::new());
    }
    let ir = fs::read_to_string(dir.path().join("output.exe.ll")).unwrap_or_default();
    let run = Command::new(dir.path().join("output.exe"))
        .current_dir(dir.path())
        .output();
    match run {
        Ok(r) => {
            let run_code = r.status.code().unwrap_or(-99);
            let run_out = String::from_utf8_lossy(&r.stdout).to_string();
            (run_code, format!("{combined}\n{ir}"), run_out)
        }
        Err(e) => (-99, format!("{combined}\nrun failed: {e}"), String::new()),
    }
}

fn build_c_int32_lib(dir: &std::path::Path) {
    let c_path = dir.join("int32_audit.c");
    fs::write(
        &c_path,
        "#include <stdint.h>\nint32_t shahin_add32(int32_t a, int32_t b) { return a + b; }\n",
    )
    .expect("write C");
    let w64 = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("w64devkit");
    let status = Command::new(w64.join("bin").join("gcc.exe"))
        .args(["-c", "int32_audit.c", "-o", "int32_audit.o"])
        .current_dir(dir)
        .status()
        .expect("gcc");
    assert!(status.success(), "gcc failed to build the int32 C library");
    let status = Command::new(w64.join("bin").join("ar.exe"))
        .args(["rcs", "libshahin_i32_audit.a", "int32_audit.o"])
        .current_dir(dir)
        .status()
        .expect("ar");
    assert!(status.success(), "ar failed to build libshahin_i32_audit.a");
}

fn assert_no_zext_i32_to_i64(ir: &str, arena: bool) {
    for line in ir.lines() {
        let line = line.trim();
        assert!(
            !(line.contains("zext i32 ") && line.contains(" to i64")),
            "widening عدد32 must sign-extend, never zero-extend (arena={arena}): {line}"
        );
    }
}

#[test]
fn ctrl_i32_return_widens_with_sext_both_routes() {
    let source = r#"دالة تحويل(س: عدد32) -> عدد {
    رجع س
}
دالة رئيسية() -> عدد {
    متغير ع: عدد
    ع = تحويل(-1)
    اطبع_عدد(ع)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source, &[]);
        assert_eq!(code, 0, "compile/run (arena={arena}):\n{combined}");
        assert!(
            run_out.trim() == "-1",
            "عدد32 return must keep its sign (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("sext i32 "),
            "expected sext i32 return cast (arena={arena}):\n{combined}"
        );
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_i32_comparison_promotes_with_sext_both_routes() {
    let source = r#"دالة مقارنه(س: عدد32, ع: عدد) -> عدد {
    اذا (س < ع) {
        رجع 1
    }
    رجع 0
}
دالة رئيسية() -> عدد {
    متغير ر: عدد
    ر = مقارنه(-1, 0)
    اطبع_عدد(ر)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source, &[]);
        assert_eq!(code, 0, "compile/run (arena={arena}):\n{combined}");
        assert!(
            run_out.trim() == "1",
            "-1 < 0 must be true (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("sext i32 ") && combined.contains("icmp slt i64"),
            "expected sext i32 before icmp slt (arena={arena}):\n{combined}"
        );
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_i32_unary_negation_widens_with_sext_both_routes() {
    let source = r#"دالة سالب(س: عدد32) -> عدد {
    رجع -س
}
دالة رئيسية() -> عدد {
    متغير ر: عدد
    ر = سالب(5)
    اطبع_عدد(ر)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source, &[]);
        assert_eq!(code, 0, "compile/run (arena={arena}):\n{combined}");
        assert!(
            run_out.trim() == "-5",
            "negation of عدد32 must keep its sign (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("sext i32 "),
            "expected sext i32 after negation (arena={arena}):\n{combined}"
        );
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_mixed_i32_i64_arithmetic_promotes_both_routes() {
    let source = r#"دالة خلط(س: عدد32, ع: عدد64) -> عدد64 {
    رجع س + ع
}
دالة رئيسية() -> عدد {
    متغير ر: عدد64
    ر = خلط(-1, 2)
    اطبع_عدد(ر)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source, &[]);
        assert_eq!(
            code, 0,
            "mixed-width arithmetic must lower to valid IR (arena={arena}):\n{combined}"
        );
        assert!(
            run_out.trim() == "1",
            "(-1) + 2 must be 1 (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("add i64 ") && combined.contains("sext i32 "),
            "expected a widened add i64 with sext (arena={arena}):\n{combined}"
        );
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_i32_expression_into_i64_local_keeps_sign_both_routes() {
    let source = r#"دالة عبئ(س: عدد32) -> عدد32 {
    رجع س
}
دالة رئيسية() -> عدد {
    متغير س: عدد32
    س = عبئ(-5)
    متغير ن: عدد
    ن = س + 1
    اطبع_عدد(ن)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source, &[]);
        assert_eq!(code, 0, "compile/run (arena={arena}):\n{combined}");
        assert!(
            run_out.trim() == "-4",
            "عدد32 expression stored in عدد must keep its sign (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("sext i32 "),
            "expected sext i32 for the arithmetic result (arena={arena}):\n{combined}"
        );
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_i32_struct_field_into_i64_field_keeps_sign_both_routes() {
    let source = r#"هيكل ص {
    أ: عدد64
}
دالة عبئ(س: عدد32) -> عدد32 {
    رجع س
}
دالة رئيسية() -> عدد {
    متغير س: عدد32
    س = عبئ(-5)
    متغير ك: ص
    ك = ص { أ: س }
    اطبع_عدد(ك.أ)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source, &[]);
        assert_eq!(code, 0, "compile/run (arena={arena}):\n{combined}");
        assert!(
            run_out.trim() == "-5",
            "عدد32 value in an عدد64 field must keep its sign (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("sext i32 "),
            "expected sext i32 before the i64 field store (arena={arena}):\n{combined}"
        );
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_i32_array_element_word_widens_both_routes() {
    let source = r#"دالة عبئ(س: عدد32) -> عدد32 {
    رجع س
}
دالة رئيسية() -> عدد {
    متغير س: عدد32
    س = عبئ(-5)
    متغير م: مصفوفة<عدد> = مصفوفة_جديدة(4)
    م[0] = س
    مصفوفة_اضف(م, س)
    متغير أ: عدد
    أ = م[0]
    اطبع_عدد(أ)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source, &[]);
        assert_eq!(code, 0, "compile/run (arena={arena}):\n{combined}");
        assert!(
            run_out.trim() == "-5",
            "an عدد32 array element must keep its sign (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("sext i32 "),
            "expected the element word to widen with sext (arena={arena}):\n{combined}"
        );
        // Both element writers must receive the 8-byte word, not an i32.
        let set_lines: Vec<&str> = combined
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.contains("call void @shahin_array_set("))
            .collect();
        let push_lines: Vec<&str> = combined
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.contains("call i8* @shahin_array_push("))
            .collect();
        assert!(
            !set_lines.is_empty() && !push_lines.is_empty(),
            "expected an array set and an array push call (arena={arena}):\n{combined}"
        );
        for line in set_lines.iter().chain(push_lines.iter()) {
            assert!(
                !line.contains(", i32 ") && line.contains(", i64 "),
                "array element word must be i64 (arena={arena}): {line}\n{combined}"
            );
        }
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_c_extern_i32_result_into_i64_local_keeps_sign_both_routes() {
    let source = r#"خارجي "shahin_add32" دالة add32(أ: عدد32, ب: عدد32) -> عدد32
دالة رئيسية() -> عدد {
    متغير ع: عدد
    غير_آمن { ع = add32(-1, 0) }
    اطبع_عدد(ع)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_c_int32_lib(dir.path());
        let dir_str = dir.path().to_string_lossy().to_string();
        let (code, combined, run_out) = compile_and_run(
            arena,
            source,
            &["--link-dir", &dir_str, "--link-lib", "shahin_i32_audit"],
        );
        assert_eq!(code, 0, "compile/run (arena={arena}):\n{combined}");
        assert!(
            combined.contains("declare i32 @shahin_add32(i32, i32)"),
            "missing i32 extern declaration (arena={arena}):\n{combined}"
        );
        assert!(
            combined.contains("= call i32 @shahin_add32(i32 "),
            "expected the C i32 callee to receive i32 arguments (arena={arena}):\n{combined}"
        );
        assert!(
            !combined.contains("= call i32 @shahin_add32(i64"),
            "C i32 callee must receive i32 arguments (arena={arena}):\n{combined}"
        );
        assert!(
            run_out.trim() == "-1",
            "C i32 result stored in عدد must keep its sign (arena={arena}), got {run_out:?}\n{combined}"
        );
        assert!(
            combined.contains("sext i32 "),
            "expected sext i32 for the extern result (arena={arena}):\n{combined}"
        );
        assert_no_zext_i32_to_i64(&combined, arena);
    }
}

#[test]
fn ctrl_array_value_word_declared_i64_both_routes() {
    let source = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = مصفوفة_جديدة(2)
    م[0] = 7
    مصفوفة_اضف(م, 9)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        std::fs::write(&source_path, source).expect("write source");
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
        cmd.arg("--stop-after").arg("ir");
        let out = cmd.output().expect("run shahin");
        let code = out.status.code().unwrap_or(-99);
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let ir = std::fs::read_to_string(dir.path().join("output.exe.ll")).unwrap_or_default();
        let full = format!("{combined}\n{ir}");
        assert_eq!(code, 0, "compile (arena={arena}):\n{full}");
        assert!(
            full.contains("declare void @shahin_array_set(i8*, i64, i64)"),
            "shahin_array_set value word must be i64 (arena={arena}):\n{full}"
        );
        assert!(
            full.contains("declare i8* @shahin_array_push(i8*, i64)"),
            "shahin_array_push value word must be i64 (arena={arena}):\n{full}"
        );
    }
}
