//! P2/S4 — strict JSON runtime plus local packages (`--pkg`), exit gate:
//! a multi-file project builds with one command.
//! Frozen basis: docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md.
//!
//! Every runtime control compiles and runs a real program through the
//! production `shahin` binary and `src/qamar/runtime.c` on both routes
//! (Legacy default and Arena `--arena`), asserting identical stdout and a
//! clean exit. Package controls invoke the production `--pkg` CLI in isolated
//! temporary directories and assert route propagation for `build`/`test`.
//! Measured defects guarded:
//! AO-P2-S4-JSON-PKG-DEFECT-01-STRICT-JSON,
//! AO-P2-S4-JSON-PKG-DEFECT-02-PKG-INIT-OVERWRITE,
//! AO-P2-S4-JSON-PKG-DEFECT-03-PKG-MANIFEST-IGNORED,
//! AO-P2-S4-JSON-PKG-DEFECT-04-PKG-ROUTE-FLAG-IGNORED,
//! AO-P2-S4-JSON-PKG-DEFECT-05-PKG-TRAILING-ARGS-IGNORED.
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::time::Duration;

use shahin::package_manager::{PackageError, PackageManager};

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn set_compile_env(cmd: &mut Command) {
    cmd.env("SHAHIN_LLVM_PREFIX", common::toolchain::llvm_prefix());
    cmd.env("SHAHIN_W64DEVKIT", common::toolchain::w64devkit());
}

/// Encode a runtime string as a Shahin double-quoted literal, so tests can
/// feed arbitrary JSON text (including quotes, backslashes, newlines, tabs).
fn sha_str_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn push_reject_case(src: &mut String, idx: usize, input: &str) {
    let lit = sha_str_lit(input);
    src.push_str(&format!(
        "    متغير ر{idx} = جيسون_حلل({lit})\n    إذا (مؤشر_إلى_عدد(ر{idx}) == 0) {{ اطبع_نص(\"{idx}=REJECT\") }} وإلا {{ اطبع_نص(\"{idx}=ACCEPT\") }}\n    جيسون_حذف(ر{idx})\n"
    ));
}

fn reject_only_program(inputs: &[&str]) -> String {
    let mut src = String::from("دالة رئيسية() -> عدد {\n");
    for (idx, input) in inputs.iter().enumerate() {
        push_reject_case(&mut src, idx, input);
    }
    src.push_str("    رجع 0\n}\n");
    src
}

fn run_compiled_exe(dir: &Path, exe: &Path, label: &str) -> (String, String) {
    let run = Command::new(exe)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("[{label}] run output.exe failed: {e}"));
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(
        run.status.code(),
        Some(0),
        "[{label}] program exited {:?}\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}",
        run.status.code()
    );
    assert!(
        !stderr.contains("MEMORY LEAK DETECTED") && !stdout.contains("MEMORY LEAK DETECTED"),
        "[{label}] leak reporter fired during run\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}"
    );
    (stdout, stderr)
}

fn try_run_program_in_dir(dir: &Path, name: &str, source: &str, arena: bool) -> Result<String, String> {
    let src_path = dir.join(format!("{name}.sha"));
    fs::write(&src_path, source).map_err(|e| format!("write .sha source failed: {e}"))?;
    let mut cmd = Command::new(shahin_bin());
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg(&src_path).current_dir(dir);
    set_compile_env(&mut cmd);
    let comp = cmd.output().map_err(|e| format!("invoke shahin compiler failed: {e}"))?;
    let comp_stdout = String::from_utf8_lossy(&comp.stdout).into_owned();
    let comp_stderr = String::from_utf8_lossy(&comp.stderr).into_owned();
    let exe = dir.join("output.exe");
    if !(comp.status.success() && exe.exists()) {
        return Err(format!(
            "[{name} arena={arena}] compile failed (status={:?})
STDOUT:
{comp_stdout}
STDERR:
{comp_stderr}",
            comp.status.code()
        ));
    }
    if comp_stderr.contains("MEMORY LEAK DETECTED") || comp_stdout.contains("MEMORY LEAK DETECTED") {
        return Err(format!(
            "[{name} arena={arena}] leak reporter fired during compile
STDOUT:
{comp_stdout}
STDERR:
{comp_stderr}"
        ));
    }
    let run = Command::new(&exe)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("[{name} arena={arena}] run output.exe failed: {e}"))?;
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    if run.status.code() != Some(0) {
        return Err(format!(
            "[{name} arena={arena}] program exited {:?}
STDOUT:
{stdout}
STDERR:
{stderr}",
            run.status.code()
        ));
    }
    if stderr.contains("MEMORY LEAK DETECTED") || stdout.contains("MEMORY LEAK DETECTED") {
        return Err(format!(
            "[{name} arena={arena}] leak reporter fired during run
STDOUT:
{stdout}
STDERR:
{stderr}"
        ));
    }
    let _ = fs::remove_file(&exe);
    Ok(stdout)
}

fn run_program_in_dir(dir: &Path, name: &str, source: &str, arena: bool) -> String {
    try_run_program_in_dir(dir, name, source, arena).unwrap_or_else(|e| panic!("{e}"))
}

fn is_windows_file_lock_error(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("os error 32")
        || lower.contains("os error 33")
        || (lower.contains("cannot open output file") && lower.contains("permission denied"))
}

fn run_program_with_lock_retry(name: &str, source: &str, arena: bool) -> String {
    let mut last_error = None;
    for _ in 0..5 {
        let dir = tempfile::tempdir().expect("tempdir");
        match try_run_program_in_dir(dir.path(), name, source, arena) {
            Ok(stdout) => return stdout,
            Err(err) if is_windows_file_lock_error(&err) => {
                last_error = Some(err);
                thread::sleep(Duration::from_millis(100));
            }
            Err(err) => panic!("{err}"),
        }
    }
    panic!(
        "compile/run did not succeed after retries: {}",
        last_error.unwrap_or_else(|| "unknown error".to_string())
    );
}

fn compile_and_run_existing(dir: &Path, source_rel: &str, arena: bool) -> String {
    let mut cmd = Command::new(shahin_bin());
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg(source_rel).current_dir(dir);
    set_compile_env(&mut cmd);
    let comp = cmd.output().expect("invoke shahin compiler");
    let comp_stdout = String::from_utf8_lossy(&comp.stdout).into_owned();
    let comp_stderr = String::from_utf8_lossy(&comp.stderr).into_owned();
    let exe = dir.join("output.exe");
    assert!(
        comp.status.success() && exe.exists(),
        "[{source_rel} arena={arena}] compile failed (status={:?})\nSTDOUT:\n{comp_stdout}\nSTDERR:\n{comp_stderr}",
        comp.status.code()
    );
    let (stdout, _stderr) = run_compiled_exe(dir, &exe, &format!("{source_rel} arena={arena}"));
    let _ = fs::remove_file(&exe);
    stdout
}

fn assert_both_routes(name: &str, source: &str, expected: &str) {
    let expected_lines: Vec<&str> = expected.lines().collect();
    let legacy_dir = tempfile::tempdir().expect("tempdir legacy");
    let legacy = run_program_in_dir(legacy_dir.path(), name, source, false);
    let arena_dir = tempfile::tempdir().expect("tempdir arena");
    let arena = run_program_in_dir(arena_dir.path(), name, source, true);

    let legacy_lines: Vec<&str> = legacy.lines().collect();
    let arena_lines: Vec<&str> = arena.lines().collect();
    assert_eq!(
        legacy_lines, expected_lines,
        "[{name}] legacy stdout mismatch\nACTUAL:\n{legacy}"
    );
    assert_eq!(
        arena_lines, expected_lines,
        "[{name}] arena stdout mismatch\nACTUAL:\n{arena}"
    );
}

fn pkg_run(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(shahin_bin());
    cmd.args(args).current_dir(dir);
    set_compile_env(&mut cmd);
    cmd.output().expect("invoke shahin --pkg")
}

// ─── Control 1: valid parse / query / stringify / roundtrip ───
#[test]
fn p2_s4_json_valid_parse_query_stringify_roundtrip_both_routes() {
    let valid = r#"{"اسم":"شاهين","سعر":42,"نسبة":1.5,"علم":true,"فارغ":null,"قائمة":[1,2,3],"نص":"سطر\nتم","إيموجي":"\uD83D\uDE00"}"#;
    let lit = sha_str_lit(valid);
    let src = format!(
        r#"دالة رئيسية() -> عدد {{
    متغير ج = جيسون_حلل({lit})
    إذا (مؤشر_إلى_عدد(ج) == 0) {{ اطبع_نص("PARSE=REJECT") }} وإلا {{ اطبع_نص("PARSE=ACCEPT") }}
    اطبع_نص(جيسون_نص(ج))
    اطبع_عدد(جيسون_احصل_نوع(ج))
    متغير اسم = جيسون_احصل_كائن(ج, "اسم")
    اطبع_عدد(جيسون_احصل_نوع(اسم))
    اطبع_نص(جيسون_احصل_نص(اسم))
    متغير سعر = جيسون_احصل_كائن(ج, "سعر")
    اطبع_عدد(جيسون_احصل_نوع(سعر))
    اطبع_عدد(جيسون_احصل_عدد(سعر))
    متغير نسبة = جيسون_احصل_كائن(ج, "نسبة")
    اطبع_نص(جيسون_نص(نسبة))
    اطبع_عدد(جيسون_احصل_عدد(نسبة))
    متغير علم = جيسون_احصل_كائن(ج, "علم")
    اطبع_عدد(جيسون_احصل_نوع(علم))
    متغير فارغ = جيسون_احصل_كائن(ج, "فارغ")
    اطبع_عدد(جيسون_احصل_نوع(فارغ))
    إذا (جيسون_كائن_موجود(ج, "فارغ") == 1) {{ اطبع_نص("HAS_NULL_OK") }} وإلا {{ اطبع_نص("HAS_NULL_BAD") }}
    إذا (جيسون_كائن_موجود(ج, "لا_يوجد") == 1) {{ اطبع_نص("MISSING_BAD") }} وإلا {{ اطبع_نص("MISSING_OK") }}
    متغير قائمة = جيسون_احصل_كائن(ج, "قائمة")
    اطبع_عدد(جيسون_مصفوفة_طول(قائمة))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_مصفوفة_احصل(قائمة, 2)))
    اطبع_عدد(مؤشر_إلى_عدد(جيسون_مصفوفة_احصل(قائمة, 3)) == 0)
    اطبع_عدد(مؤشر_إلى_عدد(جيسون_مصفوفة_احصل(قائمة, -1)) == 0)
    متغير نصج = جيسون_احصل_كائن(ج, "نص")
    اطبع_نص(جيسون_احصل_نص(نصج))
    اطبع_نص(جيسون_نص(نصج))
    متغير إيموجي = جيسون_احصل_كائن(ج, "إيموجي")
    اطبع_نص(جيسون_احصل_نص(إيموجي))
    اطبع_نص(جيسون_نص(إيموجي))
    متغير نص_الج = جيسون_نص(ج)
    متغير ج2 = جيسون_حلل(نص_الج)
    اطبع_نص(جيسون_نص(ج2))
    إذا (مقارنة_نصوص(نص_الج, جيسون_نص(ج2)) == 0) {{ اطبع_نص("ROUNDTRIP_OK") }} وإلا {{ اطبع_نص("ROUNDTRIP_BAD") }}
    جيسون_حذف(ج2)
    جيسون_حذف(ج)
    رجع 0
}}
"#
    );
    let stringified = r#"{"اسم":"شاهين","سعر":42,"نسبة":1.5,"علم":true,"فارغ":null,"قائمة":[1,2,3],"نص":"سطر\nتم","إيموجي":"😀"}"#;
    let expected = format!(
        "PARSE=ACCEPT\n{stringified}\n5\n3\nشاهين\n2\n42\n1.5\n1\n1\n0\nHAS_NULL_OK\nMISSING_OK\n3\n3\n1\n1\nسطر\nتم\n\"سطر\\nتم\"\n😀\n\"😀\"\n{stringified}\nROUNDTRIP_OK"
    );
    assert_both_routes("p2_s4_json_valid", &src, &expected);
}

// ─── Control 2: grammar violations rejected ───
#[test]
fn p2_s4_json_rejects_grammar_violations_both_routes() {
    let inputs: &[&str] = &[
        "01",
        "-01",
        "+1",
        ".5",
        "1.",
        "1e",
        "1e+",
        "1e-",
        "-",
        "--1",
        "00",
        "-00",
        "[1,]",
        "{\"a\":1,}",
        "{\"a\" 1}",
        "{\"a\":1 \"b\":2}",
        "[1 2]",
        "{\"a\":}",
        "{:1}",
        "[,1]",
        "[1,,2]",
        "\"\\q\"",
        "\"\\u12G4\"",
        "\"\\u12\"",
        "\"unterminated",
        "\"a\nb\"",
        "\"a\tb\"",
        "",
        "   ",
        "\t\n",
        "1 2",
        "true false",
        "nul",
        "tru",
        "fals",
        "null x",
        "[1,2",
        "{\"a\":1",
        "\"a\"x",
    ];
    let src = reject_only_program(inputs);
    let expected = inputs
        .iter()
        .enumerate()
        .map(|(idx, _)| format!("{idx}=REJECT"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_both_routes("p2_s4_json_grammar", &src, &expected);
}

// ─── Control 3: surrogates, NUL escape, invalid UTF-8 input ───
#[test]
fn p2_s4_json_surrogates_nul_and_invalid_utf8_rejected_both_routes() {
    let invalid_inputs: &[&str] = &[
        "\"\\uD800\"",
        "\"\\uDC00\"",
        "\"\\uD800\\u0041\"",
        "\"\\uD83D\\uD83D\"",
        "\"a\\u0000b\"",
        "\"\\u0000\"",
    ];
    let mut src = String::from("دالة رئيسية() -> عدد {\n");
    for (idx, input) in invalid_inputs.iter().enumerate() {
        push_reject_case(&mut src, idx, input);
    }
    let pair_json = "\"\\uD83D\\uDE00\"";
    let pair_lit = sha_str_lit(pair_json);
    src.push_str(&format!(
        r#"    متغير ز = جيسون_حلل({pair_lit})
    إذا (مؤشر_إلى_عدد(ز) == 0) {{ اطبع_نص("PAIR=REJECT") }} وإلا {{ اطبع_نص("PAIR=ACCEPT") }}
    اطبع_نص(جيسون_احصل_نص(ز))
    اطبع_نص(جيسون_نص(ز))
    جيسون_حذف(ز)
    رجع 0
}}
"#
    ));
    let mut expected = invalid_inputs
        .iter()
        .enumerate()
        .map(|(idx, _)| format!("{idx}=REJECT"))
        .collect::<Vec<_>>()
        .join("\n");
    expected.push_str("\nPAIR=ACCEPT\n😀\n\"😀\"");
    assert_both_routes("p2_s4_json_surrogates", &src, &expected);

    // Invalid UTF-8 bytes in a JSON file must be rejected at parse time.
    let utf8_src = r#"دالة رئيسية() -> عدد {
    متغير خ1: نص = ملف_اقرأ_كامل("bad1.json")
    متغير ج1 = جيسون_حلل(خ1)
    إذا (مؤشر_إلى_عدد(ج1) == 0) { اطبع_نص("BAD1=REJECT") } وإلا { اطبع_نص("BAD1=ACCEPT") }
    جيسون_حذف(ج1)
    متغير خ2: نص = ملف_اقرأ_كامل("bad2.json")
    متغير ج2 = جيسون_حلل(خ2)
    إذا (مؤشر_إلى_عدد(ج2) == 0) { اطبع_نص("BAD2=REJECT") } وإلا { اطبع_نص("BAD2=ACCEPT") }
    جيسون_حذف(ج2)
    متغير خ3: نص = ملف_اقرأ_كامل("bad3.json")
    متغير ج3 = جيسون_حلل(خ3)
    إذا (مؤشر_إلى_عدد(ج3) == 0) { اطبع_نص("BAD3=REJECT") } وإلا { اطبع_نص("BAD3=ACCEPT") }
    جيسون_حذف(ج3)
    رجع 0
}
"#;
    let bad_files: [(&str, &[u8]); 3] = [
        ("bad1.json", b"\"a\xffb\""),
        ("bad2.json", b"\"\xc0\xaf\""),
        ("bad3.json", b"\"\xed\xa0\x80\""),
    ];
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("tempdir bad utf8");
        for (file, bytes) in bad_files {
            fs::write(dir.path().join(file), bytes).expect("write bad json");
        }
        let out = run_program_in_dir(dir.path(), "badutf8", utf8_src, arena);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(
            lines,
            vec!["BAD1=REJECT", "BAD2=REJECT", "BAD3=REJECT"],
            "invalid UTF-8 accepted (arena={arena})"
        );
    }
}

// ─── Control 4: number range and finite contract ───
#[test]
fn p2_s4_json_number_range_and_finite_contract_both_routes() {
    let mut src = String::from("دالة رئيسية() -> عدد {\n");
    let valid: &[(&str, &[&str])] = &[
        ("9223372036854775807", &["ACCEPT", "9223372036854775807"]),
        ("-9223372036854775808", &["ACCEPT", "-9223372036854775808"]),
        ("1e308", &["ACCEPT", "1e+308"]),
        ("0", &["ACCEPT", "0"]),
        ("-0", &["ACCEPT", "0"]),
        ("1.5e2", &["ACCEPT", "150", "150"]),
        ("123.5", &["ACCEPT", "123.5", "123"]),
    ];
    let mut expected: Vec<String> = Vec::new();
    for (idx, (input, outputs)) in valid.iter().enumerate() {
        let lit = sha_str_lit(input);
        let is_floatish = input.contains('.') || input.contains('e');
        src.push_str(&format!(
            "    متغير ص{idx} = جيسون_حلل({lit})\n    إذا (مؤشر_إلى_عدد(ص{idx}) == 0) {{ اطبع_نص(\"V{idx}=REJECT\") }} وإلا {{ اطبع_نص(\"V{idx}=ACCEPT\") }}\n"
        ));
        expected.push(format!("V{idx}={}", outputs[0]));
        if is_floatish {
            src.push_str(&format!("    اطبع_نص(جيسون_نص(ص{idx}))\n"));
            expected.push(outputs[1].to_string());
            if outputs.len() > 2 {
                src.push_str(&format!("    اطبع_عدد(جيسون_احصل_عدد(ص{idx}))\n"));
                expected.push(outputs[2].to_string());
            }
        } else {
            src.push_str(&format!("    اطبع_نص(جيسون_نص(ص{idx}))\n"));
            expected.push(outputs[1].to_string());
        }
        src.push_str(&format!("    جيسون_حذف(ص{idx})\n"));
    }
    let invalid: &[&str] = &[
        "9223372036854775808",
        "-9223372036854775809",
        "10000000000000000000000",
        "99999999999999999999999999999999999999",
        "1e999",
        "-1e999",
        "1e-400",
    ];
    for (idx, input) in invalid.iter().enumerate() {
        let lit = sha_str_lit(input);
        let label = format!("B{idx}");
        src.push_str(&format!(
            "    متغير ب{idx} = جيسون_حلل({lit})\n    إذا (مؤشر_إلى_عدد(ب{idx}) == 0) {{ اطبع_نص(\"{label}=REJECT\") }} وإلا {{ اطبع_نص(\"{label}=ACCEPT\") }}\n    جيسون_حذف(ب{idx})\n"
        ));
        expected.push(format!("{label}=REJECT"));
    }
    // bool is not a number for the numeric accessor.
    src.push_str(
        "    متغير م = جيسون_منطقي(1)\n    اطبع_عدد(جيسون_احصل_عدد(م))\n    جيسون_حذف(م)\n",
    );
    expected.push("0".to_string());
    src.push_str("    رجع 0\n}\n");
    let expected = expected.join("\n");
    let legacy = run_program_with_lock_retry("p2_s4_json_numbers", &src, false);
    let arena = run_program_with_lock_retry("p2_s4_json_numbers", &src, true);
    let legacy_lines: Vec<&str> = legacy.lines().collect();
    let arena_lines: Vec<&str> = arena.lines().collect();
    assert_eq!(
        legacy_lines,
        expected.lines().collect::<Vec<_>>(),
        "legacy:\n{legacy}"
    );
    assert_eq!(
        arena_lines,
        expected.lines().collect::<Vec<_>>(),
        "arena:\n{arena}"
    );
    let lower = legacy.to_lowercase();
    assert!(!lower.contains("inf"), "stringify emitted inf:\n{legacy}");
    assert!(!lower.contains("nan"), "stringify emitted nan:\n{legacy}");
}

// ─── Control 5: build/query API and type contract ───
#[test]
fn p2_s4_json_build_query_and_api_type_contract_both_routes() {
    let src = r#"دالة رئيسية() -> عدد {
    متغير ك = جيسون_كائن_جديد()
    جيسون_كائن_أضف(ك, "ب", جيسون_عدد(7))
    جيسون_كائن_أضف(ك, "أ", جيسون_نص_قيمة("مرحبا"))
    جيسون_كائن_أضف(ك, "فارغ", جيسون_فارغ())
    جيسون_كائن_أضف(ك, "علم", جيسون_منطقي(1))
    جيسون_كائن_أضف(ك, "مكرر", جيسون_عدد(1))
    جيسون_كائن_أضف(ك, "مكرر", جيسون_عدد(2))
    متغير م = جيسون_مصفوفة_جديدة()
    جيسون_مصفوفة_أضف(م, جيسون_عدد(10))
    جيسون_مصفوفة_أضف(م, جيسون_عدد(20))
    جيسون_مصفوفة_أضف(م, جيسون_عدد(30))
    جيسون_مصفوفة_أضف(م, جيسون_نص_قيمة("س"))
    جيسون_كائن_أضف(ك, "قائمة", م)
    اطبع_نص(جيسون_نص(ك))
    اطبع_عدد(جيسون_احصل_نوع(ك))
    اطبع_عدد(جيسون_احصل_نوع(جيسون_احصل_كائن(ك, "أ")))
    اطبع_عدد(جيسون_احصل_نوع(جيسون_احصل_كائن(ك, "ب")))
    اطبع_عدد(جيسون_احصل_نوع(جيسون_احصل_كائن(ك, "علم")))
    اطبع_عدد(جيسون_احصل_نوع(جيسون_احصل_كائن(ك, "فارغ")))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_احصل_كائن(ك, "ب")))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_احصل_كائن(ك, "علم")))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_احصل_كائن(ك, "أ")))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_احصل_كائن(ك, "فارغ")))
    اطبع_نص(جيسون_احصل_نص(جيسون_احصل_كائن(ك, "أ")))
    إذا (نص_فارغ(جيسون_احصل_نص(جيسون_احصل_كائن(ك, "ب")))) { اطبع_نص("NONSTRING_EMPTY_OK") } وإلا { اطبع_نص("NONSTRING_EMPTY_BAD") }
    إذا (نص_فارغ(جيسون_احصل_نص(جيسون_احصل_كائن(ك, "مفقود")))) { اطبع_نص("MISSING_EMPTY_OK") } وإلا { اطبع_نص("MISSING_EMPTY_BAD") }
    إذا (جيسون_كائن_موجود(ك, "فارغ") == 1) { اطبع_نص("HAS_NULL_OK") } وإلا { اطبع_نص("HAS_NULL_BAD") }
    إذا (جيسون_كائن_موجود(ك, "مفقود") == 1) { اطبع_نص("MISSING_BAD") } وإلا { اطبع_نص("MISSING_OK") }
    اطبع_عدد(مؤشر_إلى_عدد(جيسون_احصل_كائن(ك, "مفقود")) == 0)
    متغير قائمة = جيسون_احصل_كائن(ك, "قائمة")
    اطبع_عدد(جيسون_احصل_نوع(قائمة))
    اطبع_عدد(جيسون_مصفوفة_طول(قائمة))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_مصفوفة_احصل(قائمة, 0)))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_مصفوفة_احصل(قائمة, 2)))
    اطبع_نص(جيسون_احصل_نص(جيسون_مصفوفة_احصل(قائمة, 3)))
    اطبع_عدد(مؤشر_إلى_عدد(جيسون_مصفوفة_احصل(قائمة, 4)) == 0)
    اطبع_عدد(مؤشر_إلى_عدد(جيسون_مصفوفة_احصل(قائمة, -1)) == 0)
    اطبع_عدد(جيسون_مصفوفة_طول(ك))
    اطبع_عدد(جيسون_احصل_نوع(جيسون_احصل_كائن(ك, "مفقود")))
    اطبع_نص(جيسون_نص(جيسون_احصل_كائن(ك, "مفقود")))
    متغير د = جيسون_حلل("{\"a\":1,\"a\":2}")
    اطبع_نص(جيسون_نص(د))
    جيسون_حذف(د)
    جيسون_حذف(ك)
    رجع 0
}
"#;
    let expected = "{\"ب\":7,\"أ\":\"مرحبا\",\"فارغ\":null,\"علم\":true,\"مكرر\":2,\"قائمة\":[10,20,30,\"س\"]}\n5\n3\n2\n1\n0\n7\n0\n0\n0\nمرحبا\nNONSTRING_EMPTY_OK\nMISSING_EMPTY_OK\nHAS_NULL_OK\nMISSING_OK\n1\n4\n4\n10\n30\nس\n1\n1\n0\n0\nnull\n{\"a\":2}";
    assert_both_routes("p2_s4_json_api", src, expected);
}

// ─── Control 6: depth bound 64 for parse and stringify ───
#[test]
fn p2_s4_json_depth_bound_64_both_routes() {
    let depth64_arr = format!("{}0{}", "[".repeat(64), "]".repeat(64));
    let depth65_arr = format!("{}0{}", "[".repeat(65), "]".repeat(65));
    let depth64_obj = format!("{}0{}", "{\"a\":".repeat(64), "}".repeat(64));
    let depth65_obj = format!("{}0{}", "{\"a\":".repeat(65), "}".repeat(65));
    let src = format!(
        r#"دالة رئيسية() -> عدد {{
    متغير ج64 = جيسون_حلل({a64})
    إذا (مؤشر_إلى_عدد(ج64) == 0) {{ اطبع_نص("ARR64=REJECT") }} وإلا {{ اطبع_نص("ARR64=ACCEPT") }}
    اطبع_عدد(طول_نص(جيسون_نص(ج64)))
    جيسون_حذف(ج64)
    متغير ج65 = جيسون_حلل({a65})
    إذا (مؤشر_إلى_عدد(ج65) == 0) {{ اطبع_نص("ARR65=REJECT") }} وإلا {{ اطبع_نص("ARR65=ACCEPT") }}
    جيسون_حذف(ج65)
    متغير ع64 = جيسون_حلل({o64})
    إذا (مؤشر_إلى_عدد(ع64) == 0) {{ اطبع_نص("OBJ64=REJECT") }} وإلا {{ اطبع_نص("OBJ64=ACCEPT") }}
    جيسون_حذف(ع64)
    متغير ع65 = جيسون_حلل({o65})
    إذا (مؤشر_إلى_عدد(ع65) == 0) {{ اطبع_نص("OBJ65=REJECT") }} وإلا {{ اطبع_نص("OBJ65=ACCEPT") }}
    جيسون_حذف(ع65)
    متغير جذر1 = جيسون_مصفوفة_جديدة()
    متغير حالي1 = جذر1
    متغير ع1 = 0
    طالما (ع1 < 64) {{
        متغير تال1 = جيسون_مصفوفة_جديدة()
        جيسون_مصفوفة_أضف(حالي1, تال1)
        حالي1 = تال1
        ع1 = ع1 + 1
    }}
    اطبع_نص(جيسون_نص(جذر1))
    جيسون_حذف(جذر1)
    متغير جذر2 = جيسون_مصفوفة_جديدة()
    متغير حالي2 = جذر2
    متغير ع2 = 0
    طالما (ع2 < 65) {{
        متغير تال2 = جيسون_مصفوفة_جديدة()
        جيسون_مصفوفة_أضف(حالي2, تال2)
        حالي2 = تال2
        ع2 = ع2 + 1
    }}
    اطبع_نص(جيسون_نص(جذر2))
    جيسون_حذف(جذر2)
    رجع 0
}}
"#,
        a64 = sha_str_lit(&depth64_arr),
        a65 = sha_str_lit(&depth65_arr),
        o64 = sha_str_lit(&depth64_obj),
        o65 = sha_str_lit(&depth65_obj),
    );
    let sixty_five_brackets = format!("{}{}", "[".repeat(65), "]".repeat(65));
    let expected = format!(
        "ARR64=ACCEPT\n129\nARR65=REJECT\nOBJ64=ACCEPT\nOBJ65=REJECT\n{sixty_five_brackets}\nnull"
    );
    assert_both_routes("p2_s4_json_depth", &src, &expected);
}

// ─── Control 7: --pkg init creates, refuses overwrite, template builds ───
#[test]
fn p2_s4_pkg_init_creates_and_refuses_overwrite_both_routes() {
    let dir = tempfile::tempdir().expect("tempdir pkg init");
    let init = pkg_run(dir.path(), &["--pkg", "init", "تطبيق"]);
    assert_eq!(
        init.status.code(),
        Some(0),
        "init failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    let manifest_path = dir.path().join("shahin.toml");
    let main_path = dir.path().join("src").join("main.sha");
    assert!(manifest_path.exists());
    assert!(main_path.exists());
    let manifest_before = fs::read(&manifest_path).expect("read manifest");
    let main_before = fs::read_to_string(&main_path).expect("read main");
    assert!(main_before.contains("دالة رئيسية() -> عدد"), "template: {main_before}");
    assert!(main_before.contains("مرحبا من شاهين"), "template: {main_before}");

    for arena in [false, true] {
        let args: Vec<&str> = if arena {
            vec!["--pkg", "build", "--arena"]
        } else {
            vec!["--pkg", "build"]
        };
        let build = pkg_run(dir.path(), &args);
        let out = String::from_utf8_lossy(&build.stdout).into_owned();
        let err = String::from_utf8_lossy(&build.stderr).into_owned();
        assert_eq!(
            build.status.code(),
            Some(0),
            "template build {args:?} failed\nSTDOUT:\n{out}\nSTDERR:\n{err}"
        );
        assert!(out.contains("مرحبا من شاهين"), "program output missing: {out}");
        if arena {
            assert!(out.contains("Arena"), "arena marker missing: {out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker: {out}");
        }
        let exe = dir.path().join("output.exe");
        assert!(exe.exists(), "output.exe missing for {args:?}");
        let (run_out, _) = run_compiled_exe(dir.path(), &exe, "pkg init template");
        assert_eq!(run_out.lines().collect::<Vec<_>>(), vec!["مرحبا من شاهين"]);
        let _ = fs::remove_file(&exe);
    }

    // Second init refuses and leaves the existing manifest/main byte-identical.
    let second = pkg_run(dir.path(), &["--pkg", "init", "ثاني"]);
    assert_eq!(
        second.status.code(),
        Some(1),
        "second init must fail: {}",
        String::from_utf8_lossy(&second.stdout)
    );
    assert!(!second.stderr.is_empty(), "second init lacks diagnostic");
    assert_eq!(fs::read(&manifest_path).unwrap(), manifest_before);
    assert_eq!(fs::read_to_string(&main_path).unwrap(), main_before);

    // Existing src/main.sha is preserved on a fresh init.
    let preserved = tempfile::tempdir().expect("tempdir preserved");
    fs::create_dir_all(preserved.path().join("src")).unwrap();
    fs::write(preserved.path().join("src").join("main.sha"), "// CUSTOM MAIN\n").unwrap();
    let r = pkg_run(preserved.path(), &["--pkg", "init", "محفوظ"]);
    assert_eq!(r.status.code(), Some(0), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        fs::read_to_string(preserved.path().join("src").join("main.sha")).unwrap(),
        "// CUSTOM MAIN\n"
    );
    assert!(preserved.path().join("shahin.toml").exists());

    // A regular file occupying `src` makes init fail before creating a manifest.
    let blocked = tempfile::tempdir().expect("tempdir blocked");
    fs::write(blocked.path().join("src"), "blocking").unwrap();
    let r = pkg_run(blocked.path(), &["--pkg", "init", "محجوب"]);
    assert_eq!(r.status.code(), Some(1), "init must fail when src is a file");
    assert!(!r.stderr.is_empty());
    assert!(!blocked.path().join("shahin.toml").exists());
    assert_eq!(fs::read_to_string(blocked.path().join("src")).unwrap(), "blocking");
}

// ─── Control 8: --pkg add/list/info contract and errors ───
#[test]
fn p2_s4_pkg_add_list_info_contract_and_errors_both_routes() {
    for arena_prefix in [false, true] {
        let dir = tempfile::tempdir().expect("tempdir pkg meta");
        let prefix: Vec<&str> = if arena_prefix { vec!["--arena"] } else { vec![] };
        let run = |tail: &[&str]| {
            let mut args = prefix.clone();
            args.extend_from_slice(tail);
            pkg_run(dir.path(), &args)
        };
        assert_eq!(run(&["--pkg", "init", "مشروع"]).status.code(), Some(0));

        let add1 = run(&["--pkg", "add", "json_helper", "1.2.0"]);
        assert_eq!(add1.status.code(), Some(0), "{}", String::from_utf8_lossy(&add1.stderr));
        assert!(String::from_utf8_lossy(&add1.stdout).contains("json_helper"));
        let add2 = run(&["--pkg", "add", "json_helper", "2.0.0"]);
        assert_eq!(add2.status.code(), Some(0));
        let add3 = run(&["--pkg", "add", "other"]);
        assert_eq!(add3.status.code(), Some(0));

        let list = run(&["--pkg", "list"]);
        assert_eq!(list.status.code(), Some(0));
        assert_eq!(
            String::from_utf8_lossy(&list.stdout).lines().collect::<Vec<_>>(),
            vec!["json_helper = \"2.0.0\"", "other = \"0.1.0\""]
        );
        let info = run(&["--pkg", "info"]);
        assert_eq!(info.status.code(), Some(0));
        let info_out = String::from_utf8_lossy(&info.stdout);
        assert!(info_out.contains("الاسم: مشروع"), "info: {info_out}");
        assert!(info_out.contains("الإصدار: 0.1.0"), "info: {info_out}");
        let manifest = fs::read_to_string(dir.path().join("shahin.toml")).unwrap();
        assert!(manifest.contains("مشروع"), "manifest: {manifest}");
        assert!(manifest.contains("0.1.0"), "manifest: {manifest}");
        assert!(manifest.contains("json_helper"), "manifest: {manifest}");

        let missing_name = run(&["--pkg", "add"]);
        assert_eq!(missing_name.status.code(), Some(2));

        let empty = tempfile::tempdir().expect("tempdir missing manifest");
        for (sub, args) in [
            ("add", vec!["--pkg", "add", "x", "1.0.0"]),
            ("list", vec!["--pkg", "list"]),
            ("info", vec!["--pkg", "info"]),
        ] {
            let r = pkg_run(empty.path(), &args);
            assert_eq!(r.status.code(), Some(1), "missing manifest {sub}");
            assert!(!r.stderr.is_empty(), "missing manifest {sub} lacks diagnostic");
        }

        let bad = tempfile::tempdir().expect("tempdir malformed manifest");
        fs::write(bad.path().join("shahin.toml"), "[package\nname = \"broken\"\n").unwrap();
        for (sub, args) in [
            ("add", vec!["--pkg", "add", "x", "1.0.0"]),
            ("list", vec!["--pkg", "list"]),
            ("info", vec!["--pkg", "info"]),
        ] {
            let r = pkg_run(bad.path(), &args);
            assert_eq!(r.status.code(), Some(1), "malformed manifest {sub}");
            assert!(!r.stderr.is_empty(), "malformed manifest {sub} lacks diagnostic");
        }
    }
}

// ─── Control 9: multi-file project gate builds with one command ───
#[test]
fn p2_s4_pkg_build_multifile_project_one_command_both_routes() {
    let dir = tempfile::tempdir().expect("tempdir multi");
    assert_eq!(
        pkg_run(dir.path(), &["--pkg", "init", "مشروع_متعدد"]).status.code(),
        Some(0)
    );
    fs::write(
        dir.path().join("src").join("helpers.sha"),
        "عام دالة جمع(أ: عدد, ب: عدد) -> عدد {\n    رجع أ + ب\n}\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("src").join("mathx.sha"),
        "عام دالة ضعف(ق: عدد) -> عدد {\n    رجع ق * 2\n}\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("src").join("main.sha"),
        "استورد \"helpers\"\nاستورد \"mathx\"\nدالة رئيسية() -> عدد {\n    متغير س = جمع(20, 22)\n    متغير ص = ضعف(س)\n    اطبع_عدد(س)\n    اطبع_عدد(ص)\n    رجع 0\n}\n",
    )
    .unwrap();

    let variants: [(&[&str], bool); 3] = [
        (&["--pkg", "build"], false),
        (&["--pkg", "build", "--legacy"], false),
        (&["--pkg", "build", "--arena"], true),
    ];
    for (args, arena) in variants {
        let r = pkg_run(dir.path(), args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        let err = String::from_utf8_lossy(&r.stderr).into_owned();
        assert_eq!(
            r.status.code(),
            Some(0),
            "build {args:?} failed\nSTDOUT:\n{out}\nSTDERR:\n{err}"
        );
        if arena {
            assert!(out.contains("Arena"), "arena marker missing for {args:?}:\n{out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker for {args:?}:\n{out}");
        }
        let exe = dir.path().join("output.exe");
        assert!(exe.exists(), "output.exe missing after {args:?}");
        let (run_out, _) = run_compiled_exe(dir.path(), &exe, "pkg multi build");
        assert_eq!(
            run_out.lines().collect::<Vec<_>>(),
            vec!["42", "84"],
            "run output mismatch for {args:?}"
        );
        let _ = fs::remove_file(&exe);
    }
}

// ─── Control 10: manifest / binary entry contract ───
#[test]
fn p2_s4_pkg_build_manifest_and_binary_entry_contract_both_routes() {
    let main_src = "دالة رئيسية() -> عدد {\n    اطبع_نص(\"NO_MANIFEST\")\n    رجع 0\n}\n";

    // Missing manifest: fail closed, never fall back to src/main.sha.
    let d1 = tempfile::tempdir().expect("tempdir no manifest");
    fs::create_dir_all(d1.path().join("src")).unwrap();
    fs::write(d1.path().join("src").join("main.sha"), main_src).unwrap();
    for args in [vec!["--pkg", "build"], vec!["--pkg", "build", "--arena"]] {
        let r = pkg_run(d1.path(), &args);
        assert_eq!(r.status.code(), Some(1), "build without manifest {args:?}");
        assert!(!r.stderr.is_empty());
        assert!(!d1.path().join("output.exe").exists());
        assert!(!String::from_utf8_lossy(&r.stdout).contains("NO_MANIFEST"));
    }

    // Malformed manifest with src/main.sha present: fail closed, no fallback.
    let d2 = tempfile::tempdir().expect("tempdir malformed manifest");
    fs::write(d2.path().join("shahin.toml"), "[package\nname = \"broken\"\n").unwrap();
    fs::create_dir_all(d2.path().join("src")).unwrap();
    fs::write(d2.path().join("src").join("main.sha"), main_src).unwrap();
    for args in [vec!["--pkg", "build"], vec!["--pkg", "build", "--arena"]] {
        let r = pkg_run(d2.path(), &args);
        assert_eq!(r.status.code(), Some(1), "build with malformed manifest {args:?}");
        assert!(!r.stderr.is_empty());
        assert!(!d2.path().join("output.exe").exists());
        assert!(!String::from_utf8_lossy(&r.stdout).contains("NO_MANIFEST"));
    }

    // Custom [shahin.binary].path builds and runs on both routes.
    let d3 = tempfile::tempdir().expect("tempdir custom entry");
    fs::write(
        d3.path().join("shahin.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[shahin.binary]\npath = \"src/entry.sha\"\n",
    )
    .unwrap();
    fs::create_dir_all(d3.path().join("src")).unwrap();
    fs::write(
        d3.path().join("src").join("entry.sha"),
        "دالة رئيسية() -> عدد {\n    اطبع_نص(\"CUSTOM_ENTRY\")\n    رجع 0\n}\n",
    )
    .unwrap();
    for arena in [false, true] {
        let args: Vec<&str> = if arena {
            vec!["--pkg", "build", "--arena"]
        } else {
            vec!["--pkg", "build"]
        };
        let r = pkg_run(d3.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        let err = String::from_utf8_lossy(&r.stderr).into_owned();
        assert_eq!(
            r.status.code(),
            Some(0),
            "custom entry build {args:?} failed\nSTDOUT:\n{out}\nSTDERR:\n{err}"
        );
        assert!(out.contains("CUSTOM_ENTRY"), "custom output missing:\n{out}");
        if arena {
            assert!(out.contains("Arena"), "arena marker missing:\n{out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker:\n{out}");
        }
        let exe = d3.path().join("output.exe");
        assert!(exe.exists());
        let (run_out, _) = run_compiled_exe(d3.path(), &exe, "custom entry");
        assert_eq!(run_out.lines().collect::<Vec<_>>(), vec!["CUSTOM_ENTRY"]);
        let _ = fs::remove_file(&exe);
    }

    // Missing entry path: fail with diagnostic.
    let d4 = tempfile::tempdir().expect("tempdir missing entry");
    fs::write(
        d4.path().join("shahin.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[shahin.binary]\npath = \"src/missing.sha\"\n",
    )
    .unwrap();
    let r = pkg_run(d4.path(), &["--pkg", "build"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(!r.stderr.is_empty());
    assert!(!d4.path().join("output.exe").exists());
}

// ─── Control 11: --pkg test pass/fail aggregation and route propagation ───
#[test]
fn p2_s4_pkg_test_in_language_unit_tests_pass_fail_both_routes() {
    let dir = tempfile::tempdir().expect("tempdir pkg test");
    assert_eq!(
        pkg_run(dir.path(), &["--pkg", "init", "اختبارات"]).status.code(),
        Some(0)
    );
    let tests = dir.path().join("tests");
    fs::create_dir_all(&tests).unwrap();
    fs::write(
        tests.join("a_ok.sha"),
        "دالة رئيسية() -> عدد {\n    اطبع_نص(\"A_OK\")\n    رجع 0\n}\n",
    )
    .unwrap();
    fs::write(
        tests.join("b_ok.sha"),
        "دالة رئيسية() -> عدد {\n    إذا (2 + 2 == 4) { اطبع_نص(\"B_OK\"); رجع 0 }\n    رجع 1\n}\n",
    )
    .unwrap();
    fs::write(
        tests.join("c_fail.sha"),
        "دالة رئيسية() -> عدد {\n    اطبع_نص(\"C_FAIL\")\n    رجع 3\n}\n",
    )
    .unwrap();

    for arena in [false, true] {
        let args: Vec<&str> = if arena {
            vec!["--pkg", "test", "--arena"]
        } else {
            vec!["--pkg", "test"]
        };
        let r = pkg_run(dir.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        let err = String::from_utf8_lossy(&r.stderr).into_owned();
        assert_eq!(
            r.status.code(),
            Some(1),
            "mixed tests must exit 1 (arena={arena})\nSTDOUT:\n{out}\nSTDERR:\n{err}"
        );
        assert!(out.contains("النتيجة: 2 ناجح، 1 فاشل"), "summary missing:\n{out}");
        assert!(
            out.lines().any(|l| l.starts_with('✅') && l.contains("a_ok.sha")),
            "a_ok mark missing:\n{out}"
        );
        assert!(
            out.lines().any(|l| l.starts_with('✅') && l.contains("b_ok.sha")),
            "b_ok mark missing:\n{out}"
        );
        assert!(
            out.lines().any(|l| l.starts_with('❌') && l.contains("c_fail.sha")),
            "c_fail mark missing:\n{out}"
        );
        assert!(out.contains("A_OK") && out.contains("B_OK") && out.contains("C_FAIL"));
        if arena {
            assert!(out.contains("Arena"), "arena marker missing:\n{out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker:\n{out}");
        }
    }

    fs::remove_file(tests.join("c_fail.sha")).unwrap();
    for arena in [false, true] {
        let args: Vec<&str> = if arena {
            vec!["--pkg", "test", "--arena"]
        } else {
            vec!["--pkg", "test"]
        };
        let r = pkg_run(dir.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        assert_eq!(
            r.status.code(),
            Some(0),
            "passing tests must exit 0 (arena={arena})\nSTDOUT:\n{out}\nSTDERR:\n{}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(out.contains("النتيجة: 2 ناجح، 0 فاشل"), "summary missing:\n{out}");
        if arena {
            assert!(out.contains("Arena"), "arena marker missing:\n{out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker:\n{out}");
        }
    }
}

// ─── Control 12: test imports, compile error, no tests, missing manifest ───
#[test]
fn p2_s4_pkg_test_import_compile_error_and_no_tests_both_routes() {
    // Passing test importing a public helper from ../src/helpers.
    let dir = tempfile::tempdir().expect("tempdir test import");
    assert_eq!(
        pkg_run(dir.path(), &["--pkg", "init", "اختبارات"]).status.code(),
        Some(0)
    );
    fs::write(
        dir.path().join("src").join("helpers.sha"),
        "عام دالة جمع(أ: عدد, ب: عدد) -> عدد {\n    رجع أ + ب\n}\n",
    )
    .unwrap();
    let tests = dir.path().join("tests");
    fs::create_dir_all(&tests).unwrap();
    fs::write(
        tests.join("t_import.sha"),
        "استورد \"../src/helpers\"\nدالة رئيسية() -> عدد {\n    إذا (جمع(2, 3) == 5) { اطبع_نص(\"IMP_OK\"); رجع 0 }\n    اطبع_نص(\"IMP_BAD\")\n    رجع 1\n}\n",
    )
    .unwrap();
    for arena in [false, true] {
        let args: Vec<&str> = if arena {
            vec!["--pkg", "test", "--arena"]
        } else {
            vec!["--pkg", "test"]
        };
        let r = pkg_run(dir.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        assert_eq!(
            r.status.code(),
            Some(0),
            "import test failed (arena={arena})\nSTDOUT:\n{out}\nSTDERR:\n{}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(out.contains("IMP_OK"), "import test output missing:\n{out}");
        assert!(out.contains("النتيجة: 1 ناجح، 0 فاشل"), "summary missing:\n{out}");
        if arena {
            assert!(out.contains("Arena"), "arena marker missing:\n{out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker:\n{out}");
        }
    }

    // A syntax-error test counts as failed and makes the command exit 1.
    fs::write(tests.join("u_bad.sha"), "دالة رئيسية( -> عدد {\n").unwrap();
    for arena in [false, true] {
        let args: Vec<&str> = if arena {
            vec!["--pkg", "test", "--arena"]
        } else {
            vec!["--pkg", "test"]
        };
        let r = pkg_run(dir.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        assert_eq!(
            r.status.code(),
            Some(1),
            "syntax-error test must fail command (arena={arena})\nSTDOUT:\n{out}"
        );
        assert!(out.contains("النتيجة: 1 ناجح، 1 فاشل"), "summary missing:\n{out}");
        assert!(
            out.lines().any(|l| l.starts_with('❌') && l.contains("u_bad.sha")),
            "u_bad mark missing:\n{out}"
        );
    }

    // No tests directory: message and exit 0 on both routes.
    let none = tempfile::tempdir().expect("tempdir no tests");
    assert_eq!(
        pkg_run(none.path(), &["--pkg", "init", "بلا_اختبارات"]).status.code(),
        Some(0)
    );
    for args in [vec!["--pkg", "test"], vec!["--pkg", "test", "--arena"]] {
        let r = pkg_run(none.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        assert_eq!(r.status.code(), Some(0), "no tests {args:?}\nSTDOUT:\n{out}");
        assert!(out.contains("لا توجد ملفات اختبار .sha في"), "message missing:\n{out}");
        assert!(out.contains("tests"), "message lacks tests dir:\n{out}");
    }

    // Missing manifest: exit 1 with diagnostic on both routes.
    let empty = tempfile::tempdir().expect("tempdir empty");
    for args in [vec!["--pkg", "test"], vec!["--pkg", "test", "--arena"]] {
        let r = pkg_run(empty.path(), &args);
        assert_eq!(r.status.code(), Some(1), "missing manifest {args:?}");
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(err.contains("shahin.toml"), "diagnostic lacks manifest: {err}");
    }
}

// ─── Control 13: --pkg rejects unknown flags/subcommands/trailing args ───
#[test]
fn p2_s4_pkg_cli_rejects_unknown_flags_and_subcommands_both_routes() {
    let cases: &[&[&str]] = &[
        &["--pkg"],
        &["--pkg", "bogus"],
        &["--pkg", "init", "اسم", "--bad"],
        &["--pkg", "init", "اسم", "زائد"],
        &["--pkg", "add", "x", "1.0.0", "--bad"],
        &["--pkg", "add", "x", "1.0.0", "زائد"],
        &["--pkg", "list", "extra"],
        &["--pkg", "info", "extra"],
        &["--pkg", "build", "extra"],
        &["--pkg", "test", "extra"],
        &["--pkg", "build", "--legacy", "--arena"],
        &["--pkg", "test", "--legacy", "--arena"],
        &["--arena", "--pkg", "build", "extra"],
    ];
    for case in cases {
        let dir = tempfile::tempdir().expect("tempdir cli reject");
        let r = pkg_run(dir.path(), case);
        assert_eq!(
            r.status.code(),
            Some(2),
            "case {case:?} expected exit 2, stdout={} stderr={}",
            String::from_utf8_lossy(&r.stdout),
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(!r.stderr.is_empty(), "case {case:?} lacks diagnostic");
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(entries.is_empty(), "case {case:?} had side effects: {entries:?}");
    }
}

// ─── Control 14: library PackageManager::init contract ───
#[test]
fn p2_s4_pkg_library_init_contract_both_routes() {
    let dir = tempfile::tempdir().expect("tempdir library init");
    let pm = PackageManager::new(dir.path().to_path_buf());
    pm.init("مكتبة".to_string(), "0.2.0".to_string())
        .expect("library init");
    let manifest_path = dir.path().join("shahin.toml");
    let main_path = dir.path().join("src").join("main.sha");
    assert!(manifest_path.exists());
    assert!(main_path.exists());
    let manifest_bytes = fs::read(&manifest_path).unwrap();
    let manifest_text = String::from_utf8_lossy(&manifest_bytes).into_owned();
    assert!(manifest_text.contains("مكتبة"), "manifest: {manifest_text}");
    assert!(manifest_text.contains("0.2.0"), "manifest: {manifest_text}");
    let main_text = fs::read_to_string(&main_path).unwrap();
    assert_eq!(main_text, PackageManager::PROJECT_TEMPLATE);
    assert!(main_text.contains("دالة رئيسية() -> عدد"), "template: {main_text}");
    assert!(main_text.contains("مرحبا من شاهين"), "template: {main_text}");

    for arena in [false, true] {
        let out = compile_and_run_existing(dir.path(), "src/main.sha", arena);
        assert_eq!(
            out.lines().collect::<Vec<_>>(),
            vec!["مرحبا من شاهين"],
            "library template run mismatch (arena={arena})"
        );
    }

    let err = pm
        .init("آخر".to_string(), "9.9.9".to_string())
        .expect_err("repeat init must fail");
    assert!(
        matches!(err, PackageError::ManifestExists(_)),
        "unexpected error: {err}"
    );
    assert_eq!(fs::read(&manifest_path).unwrap(), manifest_bytes);
    assert_eq!(fs::read_to_string(&main_path).unwrap(), main_text);

    // Library init also fails before creating a manifest when `src` is a file.
    let blocked = tempfile::tempdir().expect("tempdir library blocked");
    fs::write(blocked.path().join("src"), "blocking").unwrap();
    let pm2 = PackageManager::new(blocked.path().to_path_buf());
    assert!(pm2.init("فشل".to_string(), "0.1.0".to_string()).is_err());
    assert!(!blocked.path().join("shahin.toml").exists());
}
