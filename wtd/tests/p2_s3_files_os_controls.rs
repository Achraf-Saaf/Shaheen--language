//! P2/S3 — Files, paths, and Windows-first OS controls.
//! Frozen basis: docs/compiler/AO-P2-S3-FILES-OS-PREREG-01.md.
//!
//! Every runtime control compiles and runs a real program through the
//! production `shahin` binary and `src/qamar/runtime.c` on both routes
//! (Legacy default and Arena `--arena`), then asserts identical stdout and a
//! clean exit. Two measured Arena defects are guarded:
//! AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION and
//! AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP.
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn run_route_with_args(
    name: &str,
    source: &str,
    arena: bool,
    extra_args: &[&str],
) -> (String, Duration) {
    let dir = tempfile::tempdir().expect("create tempdir");
    let src_path = dir.path().join(format!("{name}.sha"));
    fs::write(&src_path, source).expect("write .sha source");

    let mut cmd = Command::new(shahin_bin());
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg(&src_path);
    cmd.current_dir(dir.path());
    cmd.env("SHAHIN_LLVM_PREFIX", common::toolchain::llvm_prefix());
    cmd.env("SHAHIN_W64DEVKIT", common::toolchain::w64devkit());
    cmd.env_remove("SHAHIN_P2_S3_ENV");
    cmd.env_remove("SHAHIN_P2_S3_PIPE");

    let comp = cmd.output().expect("invoke shahin compiler");
    let comp_stdout = String::from_utf8_lossy(&comp.stdout).to_string();
    let comp_stderr = String::from_utf8_lossy(&comp.stderr).to_string();
    let exe_path = dir.path().join("output.exe");
    assert!(
        comp.status.success() && exe_path.exists(),
        "[{name} arena={arena}] compile failed (status={:?})\nSTDOUT:\n{comp_stdout}\nSTDERR:\n{comp_stderr}",
        comp.status.code()
    );
    assert!(
        !comp_stderr.contains("MEMORY LEAK DETECTED")
            && !comp_stdout.contains("MEMORY LEAK DETECTED"),
        "[{name} arena={arena}] leak reporter fired during compile\nSTDOUT:\n{comp_stdout}\nSTDERR:\n{comp_stderr}"
    );

    let started = Instant::now();
    let mut run_cmd = Command::new(&exe_path);
    if !extra_args.is_empty() {
        run_cmd.args(extra_args);
    }
    run_cmd.current_dir(dir.path());
    run_cmd.env_remove("SHAHIN_P2_S3_ENV");
    run_cmd.env_remove("SHAHIN_P2_S3_PIPE");
    let run = run_cmd.output().expect("run compiled output.exe");
    let elapsed = started.elapsed();
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    assert_eq!(
        run.status.code(),
        Some(0),
        "[{name} arena={arena}] program exited {:?}\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}",
        run.status.code()
    );
    assert!(
        !stderr.contains("MEMORY LEAK DETECTED"),
        "[{name} arena={arena}] leak reporter fired during run\nSTDERR:\n{stderr}"
    );
    (stdout, elapsed)
}

fn run_route(name: &str, source: &str, arena: bool) -> (String, Duration) {
    run_route_with_args(name, source, arena, &[])
}

fn assert_both_routes_with_args(
    name: &str,
    source: &str,
    extra_args: &[&str],
    expected: &str,
) {
    let expected_lines: Vec<&str> = expected.lines().collect();
    let (legacy_stdout, legacy_elapsed) =
        run_route_with_args(name, source, false, extra_args);
    let (arena_stdout, arena_elapsed) =
        run_route_with_args(name, source, true, extra_args);

    let legacy_lines: Vec<&str> = legacy_stdout.lines().collect();
    assert_eq!(
        legacy_lines, expected_lines,
        "[{name}] legacy stdout mismatch (legacy={legacy_elapsed:?} arena={arena_elapsed:?})"
    );
    assert_eq!(
        arena_stdout, legacy_stdout,
        "[{name}] arena stdout differs from legacy (legacy={legacy_elapsed:?} arena={arena_elapsed:?})"
    );
}

fn assert_both_routes(name: &str, source: &str, expected: &str) {
    assert_both_routes_with_args(name, source, &[], expected);
}

// ─── Control 1: UTF-8 Arabic dir/file roundtrip and line reader ───
#[test]
fn p2_s3_roundtrip_utf8_arabic_dirs_files_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير مجلد: نص = "مجلد_اختبار/فرعي"
    متغير خطأ_مجلد = مجلد_أنشئ(مجلد)
    إذا (مجلد_موجود(مجلد)) { اطبع_نص("DIR_OK") } وإلا { اطبع_نص("DIR_BAD") }
    إذا (ملف_موجود(مجلد)) { اطبع_نص("DIR_AS_FILE_BAD") } وإلا { اطبع_نص("DIR_AS_FILE_OK") }
    متغير مسار: نص = "مجلد_اختبار/فرعي/بيانات.txt"
    متغير محتوى: نص = "أ\n\nب"
    متغير خطأ_كتابة = ملف_اكتب_كامل(مسار, محتوى)
    إذا (ملف_موجود(مسار)) { اطبع_نص("FILE_OK") } وإلا { اطبع_نص("FILE_BAD") }
    اطبع_عدد(ملف_الحجم(مسار))
    متغير مقروء = ملف_اقرأ_كامل(مسار)
    اطبع_عدد(طول_نص(مقروء))
    متغير مق = ملف_افتح(مسار, 0)
    متغير س1 = ملف_اقرأ_سطر(مق)
    متغير س2 = ملف_اقرأ_سطر(مق)
    متغير س3 = ملف_اقرأ_سطر(مق)
    متغير س4 = ملف_اقرأ_سطر(مق)
    اطبع_نص(س1)
    إذا (نص_فارغ(س2)) { اطبع_نص("BLANK_LINE_OK") } وإلا { اطبع_نص("BLANK_LINE_BAD") }
    اطبع_نص(س3)
    إذا (نص_فارغ(س4)) { اطبع_نص("EOF_OK") } وإلا { اطبع_نص("EOF_BAD") }
    اطبع_عدد(ملف_أغلق(مق))
    متغير حذف = ملف_احذف(مسار)
    إذا (ملف_موجود(مسار)) { اطبع_نص("DEL_BAD") } وإلا { اطبع_نص("DEL_OK") }
    اطبع_عدد(ملف_الحجم(مسار))
    متغير قراءة = ملف_اقرأ_كامل(مسار)
    إذا (مؤشر_إلى_عدد(قراءة) == 0) { اطبع_نص("MISSING_READ_NULL_OK") } وإلا { اطبع_نص("MISSING_READ_BAD") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_roundtrip",
        src,
        "DIR_OK\nDIR_AS_FILE_OK\nFILE_OK\n6\n4\nأ\nBLANK_LINE_OK\nب\nEOF_OK\n0\nDEL_OK\n-1\nMISSING_READ_NULL_OK",
    );
}

// ─── Control 2: `: مؤشر` annotation with S3 file APIs (defect 01 guard) ───
#[test]
fn p2_s3_pointer_annotation_with_file_apis() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير د: مؤشر = مجلد_أنشئ("مجلد_مؤشر")
    إذا (مؤشر_إلى_عدد(د) != 0) { اطبع_نص("DIR_ERR") } وإلا { اطبع_نص("DIR_OK") }
    متغير ك: مؤشر = ملف_اكتب_كامل("مجلد_مؤشر/ملف.txt", "بيانات")
    إذا (مؤشر_إلى_عدد(ك) != 0) { اطبع_نص("W_ERR") } وإلا { اطبع_نص("W_OK") }
    متغير مقروء = ملف_اقرأ_كامل("مجلد_مؤشر/ملف.txt")
    اطبع_نص(مقروء)
    متغير ح: مؤشر = ملف_احذف("مجلد_مؤشر/ملف.txt")
    إذا (مؤشر_إلى_عدد(ح) != 0) { اطبع_نص("D_ERR") } وإلا { اطبع_نص("D_OK") }
    متغير رسالة: مؤشر = ملف_اكتب_كامل("مجلد_غير_موجود_2/ملف.txt", "س")
    إذا (مؤشر_إلى_عدد(رسالة) != 0) { تحرير(رسالة); اطبع_نص("ERR_OK") } وإلا { اطبع_نص("ERR_BAD") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_pointer_annotation",
        src,
        "DIR_OK\nW_OK\nبيانات\nD_OK\nERR_OK",
    );
}

// ─── Control 3: concat bound to text local survives scope sweep (defect 02 guard) ───
#[test]
fn p2_s3_concat_bound_text_local_survives_scope_sweep() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ب: نص = "مرح" + "با"
    اطبع_نص(ب)
    متغير غير_مستخدم: نص = "س" + "ص"
    متغير أ: نص = "مرحبا"
    متغير ب2: نص = "مرح" + "با"
    إذا (مقارنة_نصوص(أ, ب2) == 0) { اطبع_نص("CONCAT_EQ_OK") } وإلا { اطبع_نص("CONCAT_EQ_BAD") }
    متغير س: نص = "مرح"
    متغير ص: نص = "با"
    متغير ج: نص = س + ص
    اطبع_نص(ج)
    إذا (1 == 1) {
        متغير د: نص = "أ" + "ب"
        اطبع_نص(د)
    }
    اطبع_نص("مرح" + "با")
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_concat_scope",
        src,
        "مرحبا\nCONCAT_EQ_OK\nمرحبا\nأب\nمرحبا",
    );
}

// ─── Control 4: file handle lifecycle, modes, generation/stale guard ───
#[test]
fn p2_s3_file_handles_lifecycle_modes_and_token_semantics() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير مسار: نص = "handles.txt"
    متغير م1 = ملف_افتح(مسار, 1)
    اطبع_عدد(ملف_اكتب(م1, "أول\nثاني\n"))
    اطبع_عدد(ملف_أغلق(م1))
    اطبع_عدد(ملف_أغلق(م1))
    متغير م2 = ملف_افتح(مسار, 2)
    اطبع_عدد(ملف_اكتب(م2, "ثالث\n"))
    اطبع_عدد(ملف_أغلق(م2))
    متغير م3 = ملف_افتح(مسار, 3)
    إذا (ملف_أغلق(م3) == 0) { اطبع_نص("RPLUS_OPEN_OK") } وإلا { اطبع_نص("RPLUS_OPEN_BAD") }
    متغير مبد = ملف_افتح(مسار, 7)
    اطبع_عدد(مبد)
    اطبع_عدد(ملف_أغلق(0))
    متغير مفقود = ملف_افتح("لا_يوجد_ملف.txt", 0)
    اطبع_عدد(مفقود)
    متغير ق = ملف_افتح(مسار, 0)
    متغير س1 = ملف_اقرأ_سطر(ق)
    متغير س2 = ملف_اقرأ_سطر(ق)
    متغير س3 = ملف_اقرأ_سطر(ق)
    اطبع_نص(س1)
    اطبع_نص(س2)
    اطبع_نص(س3)
    متغير س4 = ملف_اقرأ_سطر(ق)
    إذا (نص_فارغ(س4)) { اطبع_نص("HANDLE_EOF_OK") } وإلا { اطبع_نص("HANDLE_EOF_BAD") }
    اطبع_عدد(ملف_أغلق(ق))
    متغير حذف = ملف_احذف(مسار)
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_handles",
        src,
        "16\n0\n-1\n9\n0\nRPLUS_OPEN_OK\n0\n-1\n0\nأول\nثاني\nثالث\nHANDLE_EOF_OK\n0",
    );
}

// ─── Control 5: C-layer file/dir helpers ───
#[test]
fn p2_s3_c_layer_file_and_dir_helpers() {
    let src = r#"
دالة رئيسية() -> عدد {
    اطبع_عدد(_أنشئ_مجلد_c("مجلد_c/فرعي"))
    اطبع_عدد(_يوجد_مجلد_c("مجلد_c/فرعي"))
    متغير مق = _فتح_ملف_c("مجلد_c/فرعي/ملف.txt", "wb")
    اطبع_عدد(_اكتب_c(مق, "abc", 3))
    اطبع_عدد(_إغلاق_ملف_c(مق))
    اطبع_عدد(_إغلاق_ملف_c(مق))
    اطبع_عدد(_يوجد_ملف_c("مجلد_c/فرعي/ملف.txt"))
    متغير م2 = _فتح_ملف_c("مجلد_c/فرعي/ملف.txt", "rb")
    متغير سطر = _اقرأ_سطر_c(م2)
    اطبع_نص(سطر)
    اطبع_عدد(_اغلاق_ملف_c(م2))
    اطبع_نص(_اقرأ_كامل_c("مجلد_c/فرعي/ملف.txt"))
    اطبع_عدد(_اكتب_كامل_c("مجلد_c/فرعي/ملف2.txt", "مرح", 4))
    اطبع_نص(_اقرا_كامل_c("مجلد_c/فرعي/ملف2.txt"))
    اطبع_عدد(_احذف_ملف_c("مجلد_c/فرعي/ملف.txt"))
    اطبع_عدد(_احذف_ملف_c("مجلد_c/فرعي/ملف2.txt"))
    متغير ح = _احصل_مسار_حالي_c()
    إذا (نص_فارغ(ح)) { اطبع_نص("CWD_BAD") } وإلا { اطبع_نص("CWD_OK") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_clayer",
        src,
        "0\n1\n3\n0\n-1\n1\nabc\n0\nabc\n4\nمر\n0\n0\nCWD_OK",
    );
}

// ─── Control 6: error sentinel contracts (NULL success / heap error text) ───
#[test]
fn p2_s3_error_sentinel_contracts() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير أ = ملف_اقرأ_كامل("غير_موجود.txt")
    إذا (مؤشر_إلى_عدد(أ) == 0) { اطبع_نص("READ_NULL_OK") } وإلا { اطبع_نص("READ_NULL_BAD") }
    متغير خ = ملف_اكتب_كامل("مجلد_غير_موجود/ملف.txt", "س")
    إذا (مؤشر_إلى_عدد(خ) != 0) { تحرير(خ); اطبع_نص("WRITE_ERR_OK") } وإلا { اطبع_نص("WRITE_ERR_BAD") }
    متغير ح = ملف_احذف("غير_موجود.txt")
    إذا (مؤشر_إلى_عدد(ح) != 0) { تحرير(ح); اطبع_نص("DEL_ERR_OK") } وإلا { اطبع_نص("DEL_ERR_BAD") }
    متغير مج = مجلد_أنشئ("")
    إذا (مؤشر_إلى_عدد(مج) != 0) { تحرير(مج); اطبع_نص("MKDIR_ERR_OK") } وإلا { اطبع_نص("MKDIR_ERR_BAD") }
    متغير مج2 = مجلد_أنشئ("مجلد_فارغ/فرعي")
    إذا (مؤشر_إلى_عدد(مج2) == 0) { اطبع_نص("MK_OK") } وإلا { تحرير(مج2); اطبع_نص("MK_BAD") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_errors",
        src,
        "READ_NULL_OK\nWRITE_ERR_OK\nDEL_ERR_OK\nMKDIR_ERR_OK\nMK_OK",
    );
}

// ─── Control 7: file size bytes vs text length codepoints ───
#[test]
fn p2_s3_file_size_bytes_vs_text_length_codepoints() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير نص_عربي: نص = "مرحبا"
    متغير مسار: نص = "ar.txt"
    متغير نتيجة_كتابة = ملف_اكتب_كامل(مسار, نص_عربي)
    اطبع_عدد(ملف_الحجم(مسار))
    اطبع_عدد(طول_نص(نص_عربي))
    متغير محتوى = ملف_اقرأ_كامل(مسار)
    اطبع_عدد(طول_نص(محتوى))
    متغير مسار2: نص = "ascii.txt"
    متغير خ2 = ملف_اكتب_كامل(مسار2, "abc")
    اطبع_عدد(ملف_الحجم(مسار2))
    اطبع_عدد(طول_نص("abc"))
    متغير محتوى2 = ملف_اقرأ_كامل(مسار2)
    اطبع_عدد(طول_نص(محتوى2))
    متغير ح1 = ملف_احذف(مسار)
    متغير ح2 = ملف_احذف(مسار2)
    رجع 0
}
"#;
    assert_both_routes("p2_s3_size_units", src, "10\n5\n5\n3\n3\n3");
}

// ─── Control 8: UTF-8 environment variables ───
#[test]
fn p2_s3_env_utf8_get_set_remove() {
    let src = r#"
دالة رئيسية() -> عدد {
    إذا (نص_فارغ(نظام_متغير_البيئة("SHAHIN_P2_S3_ENV"))) { اطبع_نص("MISSING_EMPTY_OK") } وإلا { اطبع_نص("MISSING_EMPTY_BAD") }
    اطبع_عدد(نظام_عيّن_متغير("SHAHIN_P2_S3_ENV", "قيمة_عربية"))
    اطبع_نص(نظام_متغير_البيئة("SHAHIN_P2_S3_ENV"))
    اطبع_عدد(نظام_احذف_متغير("SHAHIN_P2_S3_ENV"))
    إذا (نص_فارغ(نظام_متغير_البيئة("SHAHIN_P2_S3_ENV"))) { اطبع_نص("ENV_GONE_OK") } وإلا { اطبع_نص("ENV_GONE_BAD") }
    اطبع_عدد(نظام_عيّن_متغير("", "x"))
    اطبع_عدد(نظام_احذف_متغير(""))
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_env",
        src,
        "MISSING_EMPTY_OK\n0\nقيمة_عربية\n0\nENV_GONE_OK\n-1\n-1",
    );
}

// ─── Control 9: UTF-8 CLI arguments ───
#[test]
fn p2_s3_args_utf8_argv_and_argc() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ع = نظام_عدد_وسائط()
    اطبع_عدد(ع)
    اطبع_نص(نظام_وسيط(1))
    اطبع_نص(نظام_وسيط(2))
    اطبع_نص(نظام_وسيط(3))
    إذا (نص_فارغ(نظام_وسيط(-1))) { اطبع_نص("NEG_EMPTY_OK") } وإلا { اطبع_نص("NEG_BAD") }
    إذا (نص_فارغ(نظام_وسيط(99))) { اطبع_نص("OOR_EMPTY_OK") } وإلا { اطبع_نص("OOR_BAD") }
    رجع 0
}
"#;
    assert_both_routes_with_args(
        "p2_s3_args",
        src,
        &["مرحبا", "--flag=42", "مسار ملف.txt"],
        "4\nمرحبا\n--flag=42\nمسار ملف.txt\nNEG_EMPTY_OK\nOOR_EMPTY_OK",
    );
}

// ─── Control 10: OS name and working directory ───
#[test]
fn p2_s3_cwd_and_os_name() {
    // The OS name comes from the host, so the expected name is platform-aware:
    // `Windows` on Windows and `Linux` on Linux. An absolute path contains a
    // drive colon on Windows and starts with `/` on POSIX.
    let (os_name, abs_probe, abs_ok) = if cfg!(target_os = "windows") {
        ("Windows", "نص_ابحث(ح1, \":\") >= 0", "CWD_ABS_OK")
    } else {
        ("Linux", "نص_ابحث(ح1, \"/\") == 0", "CWD_ABS_OK")
    };
    let src = format!(
        r#"
دالة رئيسية() -> عدد {{
    إذا (مقارنة_نصوص(نظام_اسم(), "{os_name}") == 0) {{ اطبع_نص("OS_OK") }} وإلا {{ اطبع_نص("OS_BAD") }}
    متغير ح1 = مسار_التشغيل_الحالي()
    متغير ح2 = نظام_مسار_العمل()
    متغير ح3 = _احصل_مسار_حالي_c()
    إذا (نص_فارغ(ح1)) {{ اطبع_نص("CWD_EMPTY_BAD") }} وإلا {{ اطبع_نص("CWD_NONEMPTY_OK") }}
    إذا ({abs_probe}) {{ اطبع_نص("{abs_ok}") }} وإلا {{ اطبع_نص("CWD_ABS_BAD") }}
    إذا (مقارنة_نصوص(ح1, ح2) == 0) {{ اطبع_نص("CWD_SAME_OK") }} وإلا {{ اطبع_نص("CWD_SAME_BAD") }}
    إذا (مقارنة_نصوص(ح1, ح3) == 0) {{ اطبع_نص("CWD_C_SAME_OK") }} وإلا {{ اطبع_نص("CWD_C_SAME_BAD") }}
    رجع 0
}}
"#
    );
    assert_both_routes(
        "p2_s3_cwd",
        &src,
        "OS_OK\nCWD_NONEMPTY_OK\nCWD_ABS_OK\nCWD_SAME_OK\nCWD_C_SAME_OK",
    );
}

// ─── Control 11: large (>64 KiB) UTF-8 file roundtrip ───
#[test]
fn p2_s3_large_file_over_64kb_roundtrip() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير كبير = نص_كرر("أبجد", 20000)
    متغير مسار: نص = "كبير.txt"
    متغير خ = ملف_اكتب_كامل(مسار, كبير)
    اطبع_عدد(ملف_الحجم(مسار))
    متغير ق = ملف_اقرأ_كامل(مسار)
    اطبع_عدد(طول_نص(ق))
    إذا (مقارنة_نصوص(ق, كبير) == 0) { اطبع_نص("BIG_EQ_OK") } وإلا { اطبع_نص("BIG_EQ_BAD") }
    متغير حذف = ملف_احذف(مسار)
    اطبع_نص("BIG_DONE")
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_large_file",
        src,
        "160000\n80000\nBIG_EQ_OK\nBIG_DONE",
    );
}

// ─── Control 12: Arena temp ownership / MIR Drop evidence (defect 02 MIR guard) ───
#[test]
fn p2_s3_arena_temp_ownership_mir_drop_evidence() {
    let src = r#"
        دالة رئيسية() -> عدد {
            متغير مسار: نص = "مير.txt"
            متغير نص_مدخل: نص = "مرحبا"
            متغير نتيجة_كتابة = ملف_اكتب_كامل(مسار, نص_مدخل)
            متغير مقروء = ملف_اقرأ_كامل(مسار)
            متغير ب: نص = "مرح" + "با"
            متغير نتيجة_حذف = ملف_احذف(مسار)
            أرجع 0
        }
    "#;
    let sites = shahin::check_with_drop_sites(src)
        .unwrap_or_else(|e| panic!("S3 program must lower to MIR: {e:?}"));
    for local in ["مسار", "نص_مدخل", "مقروء", "ب"] {
        let count = sites
            .iter()
            .filter(|site| site.local_name.as_deref() == Some(local))
            .count();
        assert_eq!(
            count, 1,
            "expected exactly one whole-local Drop site for {local:?}, got sites={sites:?}"
        );
    }
    assert!(
        sites
            .iter()
            .all(|site| site.local_name.is_some()),
        "an anonymous consuming temporary must not receive its own Drop site: {sites:?}"
    );
}

// ─── Control 13: combined S3 pipeline parity ───
#[test]
fn p2_s3_routes_parity_combined_files_pipeline() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير مجلد: نص = "خط_أنابيب/فرعي"
    متغير خطأ_مجلد = مجلد_أنشئ(مجلد)
    متغير مسار: نص = "خط_أنابيب/فرعي/تقرير.txt"
    متغير محتوى: نص = "مرحبا\n\nشاهين"
    متغير خطأ_كتابة = ملف_اكتب_كامل(مسار, محتوى)
    اطبع_نص(نظام_اسم())
    متغير ح1 = مسار_التشغيل_الحالي()
    إذا (نص_فارغ(ح1)) { اطبع_نص("CWD_BAD") } وإلا { اطبع_نص("CWD_OK") }
    اطبع_عدد(ملف_الحجم(مسار))
    متغير ق1 = ملف_اقرأ_كامل(مسار)
    اطبع_عدد(طول_نص(ق1))
    متغير مق = ملف_افتح(مسار, 0)
    متغير س1 = ملف_اقرأ_سطر(مق)
    متغير س2 = ملف_اقرأ_سطر(مق)
    متغير س3 = ملف_اقرأ_سطر(مق)
    اطبع_نص(س1)
    إذا (نص_فارغ(س2)) { اطبع_نص("EMPTY_LINE_OK") } وإلا { اطبع_نص("EMPTY_LINE_BAD") }
    اطبع_نص(س3)
    اطبع_عدد(ملف_أغلق(مق))
    اطبع_عدد(نظام_عيّن_متغير("SHAHIN_P2_S3_PIPE", "قيمة"))
    اطبع_نص(نظام_متغير_البيئة("SHAHIN_P2_S3_PIPE"))
    اطبع_عدد(نظام_احذف_متغير("SHAHIN_P2_S3_PIPE"))
    متغير ب: نص = "أهلا " + "بكم"
    اطبع_نص(ب)
    متغير حذف = ملف_احذف(مسار)
    إذا (ملف_موجود(مسار)) { اطبع_نص("PIPE_DEL_BAD") } وإلا { اطبع_نص("PIPE_DEL_OK") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s3_pipeline",
        src,
        if cfg!(target_os = "windows") {
            "Windows
CWD_OK
22
12
مرحبا
EMPTY_LINE_OK
شاهين
0
0
قيمة
0
أهلا بكم
PIPE_DEL_OK"
        } else {
            "Linux
CWD_OK
22
12
مرحبا
EMPTY_LINE_OK
شاهين
0
0
قيمة
0
أهلا بكم
PIPE_DEL_OK"
        },
    );
}

// ─── Control 14: repeated file operation cycles ───
#[test]
fn p2_s3_file_ops_cycle_stress() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ف: عدد = 0
    متغير خ_مجلد = مجلد_أنشئ("دورة")
    طالما (ف < 25) {
        متغير مسار: نص = "دورة/ملف.txt"
        متغير خ1 = ملف_اكتب_كامل(مسار, "بيانات_دورة")
        متغير ق = ملف_اقرأ_كامل(مسار)
        إذا (نص_فارغ(ق)) { اطبع_نص("STRESS_BAD") }
        متغير خ2 = ملف_احذف(مسار)
        ف = ف + 1
    }
    اطبع_نص("STRESS_OK")
    رجع 0
}
"#;
    assert_both_routes("p2_s3_stress", src, "STRESS_OK");
}
