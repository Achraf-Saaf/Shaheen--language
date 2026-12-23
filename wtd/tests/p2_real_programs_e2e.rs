//! P2 Gate — 10 real end-to-end Shaheen programs compiled to native Windows
//! executables and executed against the real `src/qamar/runtime.c`.
//!
//! Covers:
//! - P2/S1: array builtins with numeric/split data
//! - P2/S2: UTF-8 Arabic text search, replace, trim, repeat, case, float-to-text, glob match
//! - P2/S3: Windows UTF-8 files/dirs, generation-checked file handles, OS/env, CLI args
//! - P2/S4: JSON parse/query/build/stringify/free + multi-stage CLI pipelines
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn run_sha_program(name: &str, source: &str, extra_args: &[&str], use_arena: bool) -> (i32, String, String) {
    let dir = tempfile::tempdir().expect("create tempdir");
    let src_path = dir.path().join(format!("{name}.sha"));
    fs::write(&src_path, source).expect("write .sha source");

    let mut cmd = Command::new(shahin_bin());
    if use_arena {
        cmd.arg("--arena");
    }
    cmd.arg(&src_path);
    cmd.current_dir(dir.path());
    let llvm_prefix = std::env::var("SHAHIN_LLVM_PREFIX").unwrap_or_else(|_| {
        format!("{}\\clang+llvm-18.1.0-x86_64-pc-windows-msvc", env!("CARGO_MANIFEST_DIR"))
    });
    let w64devkit = std::env::var("SHAHIN_W64DEVKIT").unwrap_or_else(|_| {
        format!("{}\\w64devkit", env!("CARGO_MANIFEST_DIR"))
    });
    cmd.env("SHAHIN_LLVM_PREFIX", llvm_prefix);
    cmd.env("SHAHIN_W64DEVKIT", w64devkit);

    let output = cmd.output().expect("invoke shahin compiler");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !extra_args.is_empty() {
        let exe_path = dir.path().join("output.exe");
        if exe_path.exists() {
            let run = Command::new(&exe_path)
                .args(extra_args)
                .current_dir(dir.path())
                .output()
                .expect("run compiled output.exe with args");
            return (
                run.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&run.stdout).to_string(),
                String::from_utf8_lossy(&run.stderr).to_string(),
            );
        }
    }
    (output.status.code().unwrap_or(-1), stdout, stderr)
}

fn assert_ok_contains(name: &str, source: &str, extra_args: &[&str], expected_lines: &[&str]) {
    let (code, stdout, stderr) = run_sha_program(name, source, extra_args, false);
    assert_eq!(
        code, 0,
        "[{name}] compiler/program exited {code}\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}"
    );
    for needle in expected_lines {
        assert!(
            stdout.contains(needle),
            "[{name}] expected stdout to contain {needle:?}\nACTUAL STDOUT:\n{stdout}\nSTDERR:\n{stderr}"
        );
    }
}

#[test]
fn p2_01_text_pipeline_utf8() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير س: نص = "  السلام عليكم  "
    متغير مقصوص: نص = نص_قص(س)
    اطبع_عدد(طول_نص(مقصوص))
    متغير موضع: عدد = نص_ابحث(مقصوص, "عليكم")
    اطبع_عدد(موضع)
    اطبع_نص(نص_فرعي(مقصوص, موضع, طول_نص(مقصوص)))
    اطبع_نص(استبدال_كل(مقصوص, "عليكم", "ورحمة"))
    اطبع_نص(نص_كرر("أب", 3))
    اطبع_نص(نص_أكبر("Hello"))
    اطبع_نص(نص_أصغر("WORLD"))
    اطبع_نص(عشري_إلى_نص(0.1 + 0.2))
    إذا (نص_يبدأ_ب(مقصوص, "السلام")) {
        اطبع_نص("STARTS_OK")
    }
    إذا (نص_ينتهي_ب(مقصوص, "عليكم")) {
        اطبع_نص("ENDS_OK")
    }
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_01_text_pipeline_utf8",
        src,
        &[],
        &[
            "12",
            "7",
            "عليكم",
            "السلام ورحمة",
            "أبأبأب",
            "HELLO",
            "world",
            "0.3",
            "STARTS_OK",
            "ENDS_OK",
        ],
    );
}

#[test]
fn p2_02_glob_matcher_utf8_and_non_backtracking() {
    let src = r#"
دالة رئيسية() -> عدد {
    إذا (نص_يوافق("تقرير_٢٠٢٦.json", "تقرير_*.json")) {
        اطبع_نص("AR_GLOB_OK")
    }
    إذا (نص_يوافق("مرحبا", "مر?با")) {
        اطبع_نص("AR_QMARK_OK")
    }
    إذا (نص_يوافق("abc", "a?c")) {
        اطبع_نص("ASCII_QMARK_OK")
    }
    إذا (نص_يوافق("aaaaaaaaaaaaaaaaaaaaaaaaab", "a*a*a*a*a*c")) {
        اطبع_نص("BAD_MATCH")
    } وإلا {
        اطبع_نص("NO_BACKTRACK_OK")
    }
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_02_glob_matcher_utf8_and_non_backtracking",
        src,
        &[],
        &["AR_GLOB_OK", "AR_QMARK_OK", "ASCII_QMARK_OK", "NO_BACKTRACK_OK"],
    );
}

#[test]
fn p2_03_file_roundtrip_nested_arabic_dir() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير مجلد: نص = "مجلد_اختبار/فرعي"
    متغير خطأ_مجلد: مؤشر = مجلد_أنشئ(مجلد)
    إذا (مجلد_موجود(مجلد)) {
        اطبع_نص("DIR_OK")
    }
    متغير مسار: نص = "مجلد_اختبار/فرعي/بيانات.txt"
    متغير خطأ_كتابة: مؤشر = ملف_اكتب_كامل(مسار, "سطر أول: شاهين")
    إذا (ملف_موجود(مسار)) {
        اطبع_نص("FILE_EXISTS_OK")
    }
    اطبع_عدد(ملف_الحجم(مسار))
    متغير محتوى: نص = ملف_اقرأ_كامل(مسار)
    اطبع_نص(محتوى)
    متغير خطأ_حذف: مؤشر = ملف_احذف(مسار)
    إذا (ملف_موجود(مسار)) {
        اطبع_نص("DELETE_BAD")
    } وإلا {
        اطبع_نص("DELETE_OK")
    }
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_03_file_roundtrip_nested_arabic_dir",
        src,
        &[],
        &["DIR_OK", "FILE_EXISTS_OK", "سطر أول: شاهين", "DELETE_OK"],
    );
}

#[test]
fn p2_04_file_handles_line_reader_and_stale_guard() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير مسار: نص = "lines_test.txt"
    متغير م: عدد = ملف_افتح(مسار, 1)
    اطبع_عدد(ملف_اكتب(م, "أول\n\nثالث\n"))
    اطبع_عدد(ملف_أغلق(م))
    اطبع_عدد(ملف_أغلق(م))
    متغير ق: عدد = ملف_افتح(مسار, 0)
    متغير س1: نص = ملف_اقرأ_سطر(ق)
    متغير س2: نص = ملف_اقرأ_سطر(ق)
    متغير س3: نص = ملف_اقرأ_سطر(ق)
    اطبع_نص(س1)
    إذا (نص_فارغ(س2)) {
        اطبع_نص("BLANK_OK")
    }
    اطبع_نص(س3)
    اطبع_عدد(ملف_أغلق(ق))
    متغير خطأ: مؤشر = ملف_احذف(مسار)
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_04_file_handles_line_reader_and_stale_guard",
        src,
        &[],
        &["0", "-1", "أول", "BLANK_OK", "ثالث"],
    );
}

#[test]
fn p2_05_os_cwd_and_utf8_env() {
    let src = r#"
دالة رئيسية() -> عدد {
    اطبع_نص(نظام_اسم())
    متغير حالي: نص = مسار_التشغيل_الحالي()
    إذا (نص_فارغ(حالي)) {
        اطبع_نص("CWD_BAD")
    } وإلا {
        اطبع_نص("CWD_OK")
    }
    اطبع_عدد(نظام_عيّن_متغير("SHAHIN_P2_ENV", "قيمة_عربية"))
    اطبع_نص(نظام_متغير_البيئة("SHAHIN_P2_ENV"))
    اطبع_عدد(نظام_احذف_متغير("SHAHIN_P2_ENV"))
    إذا (نص_فارغ(نظام_متغير_البيئة("SHAHIN_P2_ENV"))) {
        اطبع_نص("ENV_REMOVED_OK")
    }
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_05_os_cwd_and_utf8_env",
        src,
        &[],
        &["Windows", "CWD_OK", "قيمة_عربية", "ENV_REMOVED_OK"],
    );
}

#[test]
fn p2_06_cli_args_utf8() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ع: عدد = نظام_عدد_وسائط()
    اطبع_عدد(ع)
    إذا (ع >= 3) {
        اطبع_نص(نظام_وسيط(1))
        اطبع_نص(نظام_وسيط(2))
    }
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_06_cli_args_utf8",
        src,
        &["مرحبا", "--flag=42"],
        &["3", "مرحبا", "--flag=42"],
    );
}

#[test]
fn p2_07_json_parse_query_and_fail_closed() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خام: نص = "{\"lang\":\"شاهين\",\"year\":2026,\"items\":[10,20,30]}"
    متغير ج: مؤشر = جيسون_حلل(خام)
    اطبع_عدد(جيسون_احصل_نوع(ج))
    إذا (جيسون_كائن_موجود(ج, "lang") == 1) {
        اطبع_نص(جيسون_احصل_نص(جيسون_احصل_كائن(ج, "lang")))
    }
    اطبع_عدد(جيسون_احصل_عدد(جيسون_احصل_كائن(ج, "year")))
    متغير عناصر: مؤشر = جيسون_احصل_كائن(ج, "items")
    اطبع_عدد(جيسون_مصفوفة_طول(عناصر))
    اطبع_عدد(جيسون_احصل_عدد(جيسون_مصفوفة_احصل(عناصر, 1)))
    جيسون_حذف(ج)
    متغير تالف: مؤشر = جيسون_حلل("{broken")
    اطبع_عدد(مؤشر_إلى_عدد(تالف))
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_07_json_parse_query_and_fail_closed",
        src,
        &[],
        &["5", "شاهين", "2026", "3", "20", "0"],
    );
}

#[test]
fn p2_08_json_build_file_roundtrip() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ك: مؤشر = جيسون_كائن_جديد()
    جيسون_كائن_أضف(ك, "name", جيسون_نص_قيمة("شاهين"))
    جيسون_كائن_أضف(ك, "ver", جيسون_عدد(1))
    متغير م: مؤشر = جيسون_مصفوفة_جديدة()
    جيسون_مصفوفة_أضف(م, جيسون_منطقي(1))
    جيسون_مصفوفة_أضف(م, جيسون_فارغ())
    جيسون_كائن_أضف(ك, "flags", م)
    متغير نص_جيسون: نص = جيسون_نص(ك)
    اطبع_نص(نص_جيسون)
    جيسون_حذف(ك)
    متغير خطأ: مؤشر = ملف_اكتب_كامل("cfg.json", نص_جيسون)
    متغير مقروء: نص = ملف_اقرأ_كامل("cfg.json")
    متغير معاد: مؤشر = جيسون_حلل(مقروء)
    اطبع_نص(جيسون_احصل_نص(جيسون_احصل_كائن(معاد, "name")))
    جيسون_حذف(معاد)
    متغير خطأ2: مؤشر = ملف_احذف("cfg.json")
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_08_json_build_file_roundtrip",
        src,
        &[],
        &[r#"{"name":"شاهين","ver":1,"flags":[true,null]}"#, "شاهين"],
    );
}

#[test]
fn p2_09_csv_sum_report_pipeline() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير مسار: نص = "nums.csv"
    متغير خطأ: مؤشر = ملف_اكتب_كامل(مسار, "10,20,30,40")
    متغير سطر: نص = ملف_اقرأ_كامل(مسار)
    متغير أرقام = نص_فاصل_إلى_أرقام(سطر, ",")
    متغير طول: عدد = مصفوفة_طول(أرقام)
    اطبع_عدد(طول)
    متغير مجموع: عدد = 0
    متغير ف: عدد = 0
    طالما (ف < طول) {
        مجموع = مجموع + مصفوفة_احصل(أرقام, ف)
        ف = ف + 1
    }
    اطبع_عدد(مجموع)
    متغير خطأ2: مؤشر = ملف_احذف(مسار)
    رجع 0
}
"#;
    assert_ok_contains(
        "p2_09_csv_sum_report_pipeline",
        src,
        &[],
        &["4", "100"],
    );
}

#[test]
fn p2_10_json_config_cli_validator() {
    let src = r#"
دالة رئيسية() -> عدد {
    إذا (نظام_عدد_وسائط() < 2) {
        اطبع_نص("MISSING_ARG")
        رجع 1
    }
    متغير مسار: نص = نظام_وسيط(1)
    متغير محتوى: نص = ملف_اقرأ_كامل(مسار)
    متغير ك: مؤشر = جيسون_حلل(محتوى)
    متغير نمط: نص = جيسون_احصل_نص(جيسون_احصل_كائن(ك, "pattern"))
    متغير هدف: نص = جيسون_احصل_نص(جيسون_احصل_كائن(ك, "target"))
    متغير تقرير: مؤشر = جيسون_كائن_جديد()
    إذا (نص_يوافق(هدف, نمط)) {
        جيسون_كائن_أضف(تقرير, "status", جيسون_نص_قيمة("MATCH"))
    } وإلا {
        جيسون_كائن_أضف(تقرير, "status", جيسون_نص_قيمة("NOMATCH"))
    }
    اطبع_نص(جيسون_نص(تقرير))
    جيسون_حذف(تقرير)
    جيسون_حذف(ك)
    رجع 0
}
"#;
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg_path = dir.path().join("config.json");
    fs::write(&cfg_path, r#"{"pattern":"*.sha","target":"رئيسي.sha"}"#).expect("write config");
    let cfg_arg = cfg_path.to_string_lossy().to_string();
    assert_ok_contains(
        "p2_10_json_config_cli_validator",
        src,
        &[cfg_arg.as_str()],
        &[r#"{"status":"MATCH"}"#],
    );
}
