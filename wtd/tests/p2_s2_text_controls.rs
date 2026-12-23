//! P2/S2 — Text controls (UTF-8 codepoint semantics, glob, formatting, split).
//! Frozen basis: docs/compiler/AO-P2-S2-TEXT-PREREG-01.md.
//!
//! Every runtime control compiles and runs a real program through the
//! production `shahin` binary and `src/qamar/runtime.c` on both routes
//! (Legacy default and Arena `--arena`), then asserts identical stdout and a
//! clean exit. CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in
//! force.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn run_route(name: &str, source: &str, arena: bool) -> (String, String, Duration) {
    let dir = tempfile::tempdir().expect("create tempdir");
    let src_path = dir.path().join(format!("{name}.sha"));
    fs::write(&src_path, source).expect("write .sha source");

    let mut cmd = Command::new(shahin_bin());
    if arena {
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
        !comp_stderr.contains("MEMORY LEAK DETECTED") && !comp_stdout.contains("MEMORY LEAK DETECTED"),
        "[{name} arena={arena}] leak reporter fired during compile/run\nSTDOUT:\n{comp_stdout}\nSTDERR:\n{comp_stderr}"
    );

    let started = Instant::now();
    let run = Command::new(&exe_path)
        .current_dir(dir.path())
        .output()
        .expect("run compiled output.exe");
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
        "[{name} arena={arena}] leak reporter fired\nSTDERR:\n{stderr}"
    );
    (stdout, stderr, elapsed)
}

fn assert_both_routes(name: &str, source: &str, expected: &str) {
    let expected_lines: Vec<&str> = expected.lines().filter(|l| !l.is_empty()).collect();
    let (legacy_stdout, _, _) = run_route(name, source, false);
    let (arena_stdout, _, _) = run_route(name, source, true);

    let legacy_lines: Vec<&str> = legacy_stdout.lines().collect();
    assert_eq!(
        legacy_lines, expected_lines,
        "[{name}] legacy stdout mismatch"
    );
    assert_eq!(
        arena_stdout, legacy_stdout,
        "[{name}] arena stdout differs from legacy"
    );
}

// ─── Control 1: trim keeps UTF-8 intact and trims only ASCII whitespace ───
#[test]
fn p2_s2_trim_ascii_whitespace_preserves_utf8() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ن: نص = "  أهلا بكم  "
    اطبع_عدد(طول_نص(نص_قص_بادئ(ن)))
    اطبع_عدد(طول_نص(نص_قص_نهاية(ن)))
    اطبع_عدد(طول_نص(نص_قص(ن)))
    اطبع_نص(نص_قص(ن))
    إذا (نص_فارغ(نص_قص(" \t\n "))) {
        اطبع_نص("EMPTY_OK")
    }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_trim",
        src,
        "10\n10\n8\nأهلا بكم\nEMPTY_OK",
    );
}

// ─── Control 2: find_from returns codepoint indices and clamps bounds ───
#[test]
fn p2_s2_find_from_codepoint_index_and_bounds() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير س: نص = "السلام عليكم"
    اطبع_عدد(طول_نص(س))
    اطبع_عدد(نص_ابحث(س, "عليكم"))
    اطبع_عدد(نص_ابحث_من(س, "ع", 0))
    اطبع_عدد(نص_ابحث_من(س, "م", 8))
    اطبع_عدد(نص_ابحث_من(س, "م", 12))
    اطبع_عدد(نص_ابحث_من(س, "ز", 0))
    اطبع_عدد(نص_ابحث_من("عليكم", "", 3))
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_find_from",
        src,
        "12\n7\n7\n11\n-1\n-1\n3",
    );
}

// ─── Control 3: substring and length are codepoint based ───
#[test]
fn p2_s2_substring_and_length_codepoints() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير س: نص = "أهلا بالعالم"
    اطبع_عدد(طول_نص(س))
    اطبع_نص(نص_فرعي(س, 0, 4))
    اطبع_نص(نص_فرعي(س, 5, 12))
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_substring",
        src,
        "12\nأهلا\nبالعالم",
    );
}

// ─── Control 4: replace every occurrence; starts/ends edge cases ───
#[test]
fn p2_s2_replace_all_and_starts_ends() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير س: نص = "أهلا أهلا أهلا"
    اطبع_نص(استبدال_كل(س, "أهلا", "مرحبا"))
    اطبع_عدد(طول_نص(استبدال_كل(س, "أهلا", "مرحبا")))
    إذا (نص_يبدأ_ب(س, "أهلا")) { اطبع_نص("STARTS_OK") }
    إذا (نص_ينتهي_ب(س, "أهلا")) { اطبع_نص("ENDS_OK") }
    إذا (نص_يبدأ_ب(س, "مرحبا")) { اطبع_نص("BAD") } وإلا { اطبع_نص("STARTS_NOMATCH") }
    إذا (نص_يبدأ_ب(س, "")) { اطبع_نص("EMPTY_PREFIX_OK") }
    إذا (نص_ينتهي_ب(س, "")) { اطبع_نص("EMPTY_SUFFIX_OK") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_replace",
        src,
        "مرحبا مرحبا مرحبا\n17\nSTARTS_OK\nENDS_OK\nSTARTS_NOMATCH\nEMPTY_PREFIX_OK\nEMPTY_SUFFIX_OK",
    );
}

// ─── Control 5: repeat counts, including non-positive counts ───
#[test]
fn p2_s2_repeat_counts_and_utf8() {
    let src = r#"
دالة رئيسية() -> عدد {
    اطبع_نص(نص_كرر("أب", 3))
    اطبع_عدد(طول_نص(نص_كرر("أب", 3)))
    اطبع_عدد(طول_نص(نص_كرر("أب", 0)))
    اطبع_عدد(طول_نص(نص_كرر("أب", -2)))
    إذا (نص_فارغ(نص_كرر("أب", 0))) { اطبع_نص("ZERO_EMPTY_OK") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_repeat",
        src,
        "أبأبأب\n6\n0\n0\nZERO_EMPTY_OK",
    );
}

// ─── Control 6: ASCII-only case mapping leaves Arabic bytes intact ───
#[test]
fn p2_s2_case_mapping_ascii_only_preserves_arabic() {
    let src = r#"
دالة رئيسية() -> عدد {
    اطبع_نص(نص_أكبر("Hello أهلا"))
    اطبع_نص(نص_أصغر("WORLD أهلا"))
    اطبع_نص(نص_عكس_حالة("AbC أهلا"))
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_case",
        src,
        "HELLO أهلا\nworld أهلا\naBc أهلا",
    );
}

// ─── Control 7: float-to-text precision and integral formatting ───
#[test]
fn p2_s2_float_to_text_precision() {
    let src = r#"
دالة رئيسية() -> عدد {
    اطبع_نص(عشري_إلى_نص(0.1 + 0.2))
    اطبع_نص(عشري_إلى_نص(1.5))
    اطبع_نص(عشري_إلى_نص(1.25))
    اطبع_نص(عشري_إلى_نص(100.0))
    رجع 0
}
"#;
    assert_both_routes("p2_s2_float", src, "0.3\n1.5\n1.25\n100");
}

// ─── Control 8: split lengths and numeric split fallback ───
#[test]
fn p2_s2_split_lengths_and_numeric_split() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير أ = نص_تقسيم("أ,ب,,ج", ",")
    اطبع_عدد(مصفوفة_طول(أ))
    متغير أ2 = نص_تقسيم("abc", "")
    اطبع_عدد(مصفوفة_طول(أ2))
    متغير أ3 = نص_تقسيم("", ",")
    اطبع_عدد(مصفوفة_طول(أ3))
    متغير ن = نص_فاصل_إلى_أرقام("10,x,30", ",")
    اطبع_عدد(مصفوفة_طول(ن))
    اطبع_عدد(مصفوفة_احصل(ن, 0))
    اطبع_عدد(مصفوفة_احصل(ن, 1))
    اطبع_عدد(مصفوفة_احصل(ن, 2))
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_split",
        src,
        "4\n1\n1\n3\n10\n0\n30",
    );
}

// ─── Control 9: glob star/question operate on UTF-8 codepoints ───
#[test]
fn p2_s2_glob_star_and_question_utf8() {
    let src = r#"
دالة رئيسية() -> عدد {
    إذا (نص_يوافق("تقرير_٢٠٢٦.json", "تقرير_*.json")) { اطبع_نص("STAR_OK") }
    إذا (نص_يوافق("مرحبا", "مر?با")) { اطبع_نص("QMARK_ONE_OK") }
    إذا (نص_يوافق("مرحبا", "مر??با")) { اطبع_نص("BAD") } وإلا { اطبع_نص("QMARK_TWO_REJECTED") }
    إذا (نص_يوافق("abc", "a*c")) { اطبع_نص("MID_STAR_OK") }
    إذا (نص_يوافق("", "*")) { اطبع_نص("EMPTY_STAR_OK") }
    إذا (نص_يوافق("abc", "abc*")) { اطبع_نص("TRAILING_STAR_OK") }
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_glob",
        src,
        "STAR_OK\nQMARK_ONE_OK\nQMARK_TWO_REJECTED\nMID_STAR_OK\nEMPTY_STAR_OK\nTRAILING_STAR_OK",
    );
}

// ─── Control 10: adversarial glob completes without backtracking ───
#[test]
fn p2_s2_glob_worst_case_no_backtracking() {
    let src = r#"
دالة رئيسية() -> عدد {
    إذا (نص_يوافق("aaaaaaaaaaaaaaaaaaaaaaaaab", "a*a*a*a*a*c")) {
        اطبع_نص("BAD")
    } وإلا { اطبع_نص("NO_BACKTRACK_OK") }
    إذا (نص_يوافق("aaaaab", "a*a*b")) { اطبع_نص("MATCH_OK") }
    إذا (نص_يوافق("تقرير", "ت?رير")) { اطبع_نص("AR_QMARK_OK") }
    رجع 0
}
"#;
    let expected_lines = vec!["NO_BACKTRACK_OK", "MATCH_OK", "AR_QMARK_OK"];
    let (legacy_stdout, _, legacy_elapsed) = run_route("p2_s2_glob_worst", src, false);
    let (arena_stdout, _, arena_elapsed) = run_route("p2_s2_glob_worst", src, true);
    assert_eq!(
        legacy_stdout.lines().collect::<Vec<_>>(),
        expected_lines,
        "legacy stdout mismatch"
    );
    assert_eq!(arena_stdout, legacy_stdout, "arena stdout differs from legacy");
    let limit = Duration::from_secs(5);
    assert!(
        legacy_elapsed < limit && arena_elapsed < limit,
        "adversarial glob took too long: legacy={legacy_elapsed:?} arena={arena_elapsed:?}"
    );
}

// ─── Control 11: repeated text operations run stably on both routes ───
#[test]
fn p2_s2_text_ops_cycle_stress_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ف: عدد = 0
    متغير مجموع: عدد = 0
    طالما (ف < 200) {
        متغير س: نص = "  أهلا بكم  "
        متغير م: نص = نص_قص(س)
        متغير ر: نص = استبدال_كل(م, "بكم", "شاهين")
        متغير ك: نص = نص_كرر("أب", 2)
        متغير ع: نص = نص_أكبر("Hello أهلا")
        متغير ج: نص = نص_أصغر("WORLD أهلا")
        متغير خ: نص = نص_عكس_حالة("AbC أهلا")
        متغير رق: نص = عشري_إلى_نص(0.3)
        مجموع = مجموع + طول_نص(رق)
        إذا (نص_يوافق("تقرير_٢٠٢٦.json", "تقرير_*.json")) {
            مجموع = مجموع + طول_نص(ر)
        }
        متغير ن = نص_فاصل_إلى_أرقام("10,x,30", ",")
        مجموع = مجموع + مصفوفة_احصل(ن, 2)
        متغير أ = نص_تقسيم("أ,ب,ج", ",")
        مجموع = مجموع + مصفوفة_طول(أ)
        ف = ف + 1
    }
    اطبع_عدد(مجموع)
    اطبع_نص("CYCLE_DONE")
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_cycle",
        src,
        "9200\nCYCLE_DONE",
    );
}

// ─── Control 12: text-result locals receive MIR Drop sites ───
#[test]
fn p2_s2_text_locals_have_mir_drop_sites() {
    let src = r#"
        دالة main() -> عدد {
            متغير س: نص = "  أهلا  ";
            متغير ص: نص = نص_قص(س);
            متغير ت: نص = استبدال_كل(ص, "أهلا", "مرحبا");
            متغير ك: نص = نص_كرر(ت, 2);
            أرجع 0
        }
    "#;
    let sites = shahin::check_with_drop_sites(src)
        .unwrap_or_else(|e| panic!("text program must lower to MIR: {e:?}"));
    let named: Vec<String> = sites
        .iter()
        .filter_map(|site| site.local_name.clone())
        .collect();
    assert!(
        sites.len() >= 3,
        "expected drop sites for text-result locals, got {sites:?}"
    );
    for local in ["ص", "ت", "ك"] {
        assert!(
            named.iter().any(|name| name == local),
            "missing Drop site for text local {local:?}; named={named:?} sites={sites:?}"
        );
    }
}

// ─── Control 13: combined pipeline yields identical output on both routes ───
#[test]
fn p2_s2_routes_parity_on_combined_text_pipeline() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير س: نص = "  تقرير ٢٠٢٦  "
    متغير م: نص = نص_قص(س)
    اطبع_عدد(طول_نص(م))
    اطبع_عدد(نص_ابحث_من(م, "٢", 0))
    اطبع_نص(نص_فرعي(م, 0, 5))
    اطبع_نص(استبدال_كل(م, " ", "_"))
    اطبع_نص(نص_كرر("ش", 2))
    اطبع_نص(نص_أكبر("shaheen"))
    اطبع_نص(عشري_إلى_نص(0.1 + 0.2))
    إذا (نص_يوافق(م, "تقرير *")) { اطبع_نص("GLOB_OK") }
    متغير ن = نص_فاصل_إلى_أرقام("3,4,5", ",")
    اطبع_عدد(مصفوفة_احصل(ن, 0) + مصفوفة_احصل(ن, 2))
    اطبع_عدد(طول_نص(نص_كرر("أب", -1)))
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_combined",
        src,
        "10\n6\nتقرير\nتقرير_٢٠٢٦\nشش\nSHAHEEN\n0.3\nGLOB_OK\n8\n0",
    );
}

// ─── Control 14: literal-involved string concatenation on both routes ───
#[test]
fn p2_s2_literal_concat_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير س: نص = "أهلا"
    اطبع_نص("[" + "مرحبا" + "]")
    اطبع_نص(س + " بكم")
    اطبع_نص("قل " + س)
    اطبع_نص(("A" + "B") + ("ج" + "د"))
    اطبع_نص("[" + نص_قص("  نص  ") + "]")
    رجع 0
}
"#;
    assert_both_routes(
        "p2_s2_literal_concat",
        src,
        "[مرحبا]\nأهلا بكم\nقل أهلا\nABجد\n[نص]",
    );
}
