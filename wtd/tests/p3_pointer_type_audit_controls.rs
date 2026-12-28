#![cfg(target_os = "windows")]
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn compile(
    arena: bool,
    dir: &std::path::Path,
    source: &str,
    extra_args: &[&str],
) -> (i32, String) {
    let source_path = dir.join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source_path).current_dir(dir);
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
    (code, combined)
}

fn build_c_lib(dir: &std::path::Path) {
    let c_path = dir.join("ptrlib.c");
    fs::write(
        &c_path,
        "#include <stdint.h>\n\
         char* shahin_strdup(char*);\n\
         void* echo_ptr(void* p) { return p; }\n\
         int64_t is_nonnull(void* p) { return p != 0 ? 1 : 0; }\n\
         void write_i64(void* p, int64_t v) { if (p) *(int64_t*)p = v; }\n\
         int64_t text_size(char* s) { int64_t n = 0; while (s && s[n]) n++; return n; }\n\
         char* make_text(void) { return shahin_strdup(\"hello\"); }\n",
    )
    .expect("write C");
    let w64 = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("w64devkit");
    let status = Command::new(w64.join("bin").join("gcc.exe"))
        .args(["-c", "ptrlib.c", "-o", "ptrlib.o"])
        .current_dir(dir)
        .status()
        .expect("gcc");
    assert!(status.success(), "gcc failed to build pointer C library");
    let status = Command::new(w64.join("bin").join("ar.exe"))
        .args(["rcs", "libptrlib.a", "ptrlib.o"])
        .current_dir(dir)
        .status()
        .expect("ar");
    assert!(status.success(), "ar failed to build libptrlib.a");
}

#[test]
fn pointer_builtin_and_extern_abi_both_routes() {
    let cases: &[(&str, &str)] = &[
        (
            "builtin pointer into text binding",
            "دالة رئيسية() {\n    متغير س: نص = ذاكرة_احصل(8)\n}\n",
        ),
        (
            "extern نص result into pointer binding",
            "خارجي \"get_text\" دالة get_text() -> نص\nدالة رئيسية() {\n    متغير ع: مؤشر = get_text()\n}\n",
        ),
        (
            "extern pointer result into text binding",
            "خارجي \"get_ptr\" دالة get_ptr() -> مؤشر\nدالة رئيسية() {\n    متغير س: نص = get_ptr()\n}\n",
        ),
        (
            "extern pointer result into text parameter",
            "خارجي \"get_ptr\" دالة get_ptr() -> مؤشر\nدالة استقبل(س: نص) {\n}\nدالة رئيسية() {\n    غير_آمن { استقبل(get_ptr()) }\n}\n",
        ),
        (
            "builtin pointer into text parameter",
            "دالة استقبل(س: نص) {\n}\nدالة رئيسية() {\n    غير_آمن { استقبل(ذاكرة_احصل(8)) }\n}\n",
        ),
        (
            "extern نص result into pointer parameter",
            "خارجي \"get_text\" دالة get_text() -> نص\nخارجي \"take_ptr\" دالة take_ptr(p: مؤشر) -> عدد\nدالة رئيسية() -> عدد {\n    متغير ر: عدد\n    غير_آمن { ر = take_ptr(get_text()) }\n    أرجع ر\n}\n",
        ),
    ];
    for (label, source) in cases {
        for arena in [false, true] {
            let dir = tempfile::tempdir().expect("workspace");
            let (code, combined) = compile(arena, dir.path(), source, &["--stop-after", "ir"]);
            assert_ne!(
                code, 0,
                "{label} must be rejected (arena={arena}):\n{combined}"
            );
            assert!(
                !dir.path().join("output.exe").exists(),
                "{label} produced an executable (arena={arena})"
            );
        }
    }
}

#[test]
fn plain_reassignment_keeps_declared_type_both_routes() {
    // Legacy used to REPLACE the binding's type with the RHS type on a plain
    // `=` store, so `س = <pointer>` was accepted for `متغير س: نص` and every
    // later read of `س` became a pointer. The arena route checks the RHS
    // against the LHS type; both routes must now refuse the same stores.
    let rejected: &[(&str, &str)] = &[
        (
            "pointer value into a نص binding",
            "دالة رئيسية() -> عدد {\n    متغير س: نص = \"x\"\n    غير_آمن {\n        س = مؤشر_من(0)\n    }\n    أرجع 0\n}\n",
        ),
        (
            "text value into a مؤشر binding",
            "دالة رئيسية() -> عدد {\n    متغير ع: مؤشر\n    غير_آمن { ع = ذاكرة_احصل(8) }\n    ع = \"x\"\n    أرجع 0\n}\n",
        ),
        (
            "text value into an عدد binding",
            "دالة رئيسية() -> عدد {\n    متغير ن: عدد = 1\n    ن = \"x\"\n    أرجع 0\n}\n",
        ),
        (
            "pointer value into an عدد binding",
            "دالة رئيسية() -> عدد {\n    متغير ن: عدد = 1\n    غير_آمن { ن = مؤشر_من(0) }\n    أرجع 0\n}\n",
        ),
    ];
    for (label, source) in rejected {
        for arena in [false, true] {
            let dir = tempfile::tempdir().expect("workspace");
            let (code, combined) = compile(arena, dir.path(), source, &["--stop-after", "ir"]);
            assert_ne!(
                code, 0,
                "{label} must be rejected (arena={arena}):\n{combined}"
            );
            assert!(
                combined.contains("E20003")
                    || combined.contains("تضارب في الأنواع")
                    || combined.contains("عدم تطابق النوع"),
                "{label} must report a type mismatch (arena={arena}):\n{combined}"
            );
            assert!(
                !dir.path().join("output.exe").exists(),
                "{label} produced an executable (arena={arena})"
            );
        }
    }

    // Same-type stores stay accepted: the check must not reject legal code.
    let accepted = "دالة رئيسية() -> عدد {\n    متغير ن: عدد = 1\n    ن = ن + 1\n    متغير س: نص = \"a\"\n    س = \"b\"\n    متغير ف: عدد32 = 3\n    ف = 4\n    متغير ع: مؤشر\n    غير_آمن { ع = ذاكرة_احصل(8) }\n    غير_آمن { ع = مؤشر_من(0) }\n    غير_آمن { ذاكرة_أرجع(ع) }\n    أرجع 0\n}\n";
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined) = compile(arena, dir.path(), accepted, &[]);
        assert_eq!(
            code, 0,
            "same-type reassignment must stay accepted (arena={arena}):\n{combined}"
        );
    }
}

#[test]
fn pointer_builtins_and_extern_roundtrip_both_routes() {
    let source = r#"خارجي "echo_ptr" دالة echo_ptr(p: مؤشر) -> مؤشر
خارجي "is_nonnull" دالة is_nonnull(p: مؤشر) -> عدد
خارجي "write_i64" دالة write_i64(p: مؤشر, v: عدد)
خارجي "text_size" دالة text_size(s: نص) -> عدد
خارجي "make_text" دالة make_text() -> نص
دالة رئيسية() -> عدد {
    متغير أ: مؤشر
    غير_آمن { أ = ذاكرة_احصل(8) }
    غير_آمن { write_i64(أ, 42) }
    متغير ن: عدد
    غير_آمن { ن = مؤشر_احصل(أ) }
    اطبع_عدد(ن)
    متغير ب: مؤشر
    غير_آمن { ب = echo_ptr(أ) }
    متغير ك: عدد
    غير_آمن { ك = is_nonnull(ب) }
    اطبع_عدد(ك)
    متغير ج: عدد
    غير_آمن { ج = مؤشر_إلى_عدد(ب) }
    متغير د: عدد
    غير_آمن { د = مؤشر_إلى_عدد(أ) }
    غير_آمن { ذاكرة_أرجع(أ) }
    متغير ز: مؤشر
    غير_آمن { ز = مؤشر_من(7) }
    متغير ص: عدد
    غير_آمن { ص = مؤشر_إلى_عدد(ز) }
    اطبع_عدد(ص)
    متغير ت: نص
    غير_آمن { ت = make_text() }
    اطبع_نص(ت)
    متغير ل: عدد
    غير_آمن { ل = text_size(ت) }
    اطبع_عدد(ل)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_c_lib(dir.path());
        let dir_str = dir.path().to_string_lossy().to_string();
        let (code, combined) = compile(
            arena,
            dir.path(),
            source,
            &["--link-dir", &dir_str, "--link-lib", "ptrlib"],
        );
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        assert!(
            ir.contains("declare i8* @echo_ptr(i8*)"),
            "echo_ptr declare mismatch (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("declare i8* @make_text()"),
            "make_text declare mismatch (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("declare i64 @text_size(i8*)"),
            "text_size declare mismatch (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("call i8* @echo_ptr(i8* "),
            "echo_ptr call mismatch (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("call i8* @make_text()"),
            "make_text call mismatch (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("call i64 @text_size(i8* %"),
            "text_size call mismatch (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("call i64 @shahin_ptr_read(i8* "),
            "ptr_read call mismatch (arena={arena}):\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        assert!(
            !combined.to_uppercase().contains("MEMORY LEAK"),
            "unexpected leak line (arena={arena}):\n{combined}"
        );
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert_eq!(
            lines,
            vec!["42", "1", "7", "hello", "5"],
            "pointer roundtrip output mismatch (arena={arena}):\n{run_out}\n{combined}"
        );
    }
}

#[test]
fn pointer_returning_builtins_emit_i8ptr_both_routes() {
    let source = r#"دالة رئيسية() -> عدد {
    متغير أ: مؤشر
    غير_آمن { أ = ذاكرة_احصل(8) }
    متغير ب: مؤشر
    غير_آمن { ب = حجز(8) }
    متغير ج: مؤشر
    غير_آمن { ج = مؤشر_من(42) }
    متغير د: مؤشر = جيسون_كائن_جديد()
    متغير ز: مؤشر = قفل_عدد_جديد(0)
    متغير ص: مؤشر = قناة_عدد_جديدة(2)
    متغير ن: عدد
    غير_آمن { ن = مؤشر_إلى_عدد(ب) }
    اطبع_عدد(ن)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined) = compile(arena, dir.path(), source, &["--stop-after", "ir"]);
        assert_eq!(code, 0, "IR gen failed (arena={arena}):\n{combined}");
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        for expected in [
            "declare i8* @shahin_malloc(i64)",
            "declare i8* @shahin_ptr_from_number(i64)",
            "declare i64 @shahin_ptr_to_number(i8*)",
            "declare i8* @shahin_json_object_new()",
            "declare i8* @shahin_mutex_new(i64)",
            "declare i8* @shahin_channel_new(i64)",
            "call i8* @shahin_malloc(i64 8)",
            "call i8* @shahin_ptr_from_number(i64 42)",
            "call i8* @shahin_json_object_new()",
            "call i8* @shahin_mutex_new(i64 0)",
            "call i8* @shahin_channel_new(i64 2)",
            "call i64 @shahin_ptr_to_number(i8* %",
        ] {
            assert!(
                ir.contains(expected),
                "missing `{expected}` (arena={arena}):\n{ir}"
            );
        }
        let main_ir = ir
            .split("define i64 @shahin_main()")
            .nth(1)
            .unwrap_or("");
        let body = main_ir.split("\n}\n").next().unwrap_or("");
        let ptr_allocas: Vec<String> = body
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                let rest = line.strip_prefix('%')?;
                let (name, _) = rest.split_once(" = alloca i8*")?;
                Some(format!("%{}", name.trim()))
            })
            .collect();
        assert!(
            ptr_allocas.len() >= 6,
            "expected pointer locals to be i8* slots (arena={arena}), found {}:\n{body}",
            ptr_allocas.len()
        );
        for slot in &ptr_allocas {
            assert!(
                !body.contains(&format!("load i64, i64* {slot},"))
                    && !body.contains(&format!("load i64, i64* {slot}\n"))
                    && !body.contains(&format!("load i32, i32* {slot},"))
                    && !body.contains(&format!("load i32, i32* {slot}\n")),
                "pointer slot {slot} loaded as an integer (arena={arena}):\n{body}"
            );
        }
    }
}

#[test]
fn struct_field_store_type_check_both_routes() {
    // Legacy used to skip the type check on a field store (`ص.ح = …`), so a
    // pointer value was accepted into a `نص`/`عدد` field while the arena
    // route rejected it. Both routes must now refuse the same stores.
    let rejected: &[(&str, &str)] = &[
        (
            "pointer value into an عدد field",
            "هيكل ص {\n    ح: عدد\n}\nدالة رئيسية() -> عدد {\n    متغير ص: ص\n    غير_آمن { ص.ح = ذاكرة_احصل(8) }\n    أرجع 0\n}\n",
        ),
        (
            "pointer value into a نص field",
            "هيكل ص {\n    ح: نص\n}\nدالة رئيسية() -> عدد {\n    متغير ص: ص\n    غير_آمن { ص.ح = ذاكرة_احصل(8) }\n    أرجع 0\n}\n",
        ),
        (
            "text value into an عدد field",
            "هيكل ص {\n    ح: عدد\n}\nدالة رئيسية() -> عدد {\n    متغير ص: ص\n    ص.ح = \"x\"\n    أرجع 0\n}\n",
        ),
    ];
    for (label, source) in rejected {
        for arena in [false, true] {
            let dir = tempfile::tempdir().expect("workspace");
            let (code, combined) = compile(arena, dir.path(), source, &["--stop-after", "ir"]);
            assert_ne!(
                code, 0,
                "{label} must be rejected (arena={arena}):\n{combined}"
            );
            assert!(
                combined.contains("E20003")
                    || combined.contains("تضارب في الأنواع")
                    || combined.contains("عدم تطابق النوع"),
                "{label} must report a type mismatch (arena={arena}):\n{combined}"
            );
            assert!(
                !dir.path().join("output.exe").exists(),
                "{label} produced an executable (arena={arena})"
            );
        }
    }

    // Same-type field stores stay accepted: the check must not reject legal code.
    let accepted = "هيكل ص {\n    ح: عدد\n}\nدالة رئيسية() -> عدد {\n    متغير ص: ص\n    ص.ح = 5\n    ص.ح = ص.ح + 1\n    أرجع 0\n}\n";
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined) = compile(arena, dir.path(), accepted, &[]);
        assert_eq!(
            code, 0,
            "same-type field store must stay accepted (arena={arena}):\n{combined}"
        );
    }
}


#[test]
fn deref_store_type_check_both_routes() {
    let rejected: &[(&str, &str)] = &[
        (
            "pointer value into a byte slot",
            "دالة رئيسية() -> عدد {\n    متغير p: مؤشر\n    غير_آمن { p = ذاكرة_احصل(8) }\n    غير_آمن { *p = مؤشر_من(0) }\n    أرجع 0\n}\n",
        ),
    ];
    for (label, source) in rejected {
        for arena in [false, true] {
            let dir = tempfile::tempdir().expect("workspace");
            let (code, combined) = compile(arena, dir.path(), source, &["--stop-after", "ir"]);
            assert_ne!(
                code, 0,
                "{label} must be rejected (arena={arena}):\n{combined}"
            );
            assert!(
                combined.contains("E20003")
                    || combined.contains("تضارب في الأنواع")
                    || combined.contains("عدم تطابق النوع"),
                "{label} must report a type mismatch (arena={arena}):\n{combined}"
            );
            assert!(
                !dir.path().join("output.exe").exists(),
                "{label} produced an executable (arena={arena})"
            );
        }
    }

    let accepted = "دالة رئيسية() -> عدد {\n    متغير س = 0\n    متغير م = &متحرك س\n    *م = 7\n    أرجع 0\n}\n";
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined) = compile(arena, dir.path(), accepted, &[]);
        assert_eq!(
            code, 0,
            "same-type deref store must stay accepted (arena={arena}):\n{combined}"
        );
    }
}
