#[cfg(test)]
mod live_run_tests {
    use super::{
        compiler_binary, compiler_dir, file_mtime_ms, run_shahin_code, PROGRAM_OUTPUT_DELIMITER,
    };
    use std::fs;
    use std::path::{Path, PathBuf};

    /// A program the compiler accepts, and one it must reject. The keywords have
    /// to be Arabic; the printed text is ASCII on purpose, so the assertion
    /// below does not depend on how this machine re-encodes Arabic on the way
    /// back out of the process.
    const VALID_SOURCE: &str = "دالة الرئيسي() {\n    اطبع(\"IDE-LIVE-OK\")\n    أرجع 0\n}\n";
    const BROKEN_SOURCE: &str =
        "دالة الرئيسي() {\n    اطبع(اسم_غير_موجود_في_الاختبار)\n    أرجع 0\n}\n";

    /// Where the IDE's own scratch space lives. `prepare_run_dir` computes the
    /// same path; the live tests must check the real cell, not a guessed one.
    fn ide_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("src-tauri must sit inside the IDE folder")
            .to_path_buf()
    }

    fn runs_root() -> PathBuf {
        ide_dir().join(".build-temp").join("runs")
    }

    /// The live run works in a real project folder, because that is what
    /// `run_shahin_code` reads: it resolves a relative path inside a workspace
    /// and takes the file from disk. A temp file outside any project would test
    /// a path the application never takes.
    fn live_workspace(name: &str, source: &str) -> PathBuf {
        let root = ide_dir()
            .join(".build-temp")
            .join("live-workspace")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root)
                .unwrap_or_else(|e| panic!("تعذر تفريغ {}: {e}", root.display()));
        }
        fs::create_dir_all(&root).unwrap_or_else(|e| panic!("تعذر إنشاء {}: {e}", root.display()));
        fs::write(root.join("probe.sha"), source)
            .unwrap_or_else(|e| panic!("تعذر كتابة probe.sha: {e}"));
        root
    }

    /// A missing compiler is reported as a missing compiler. Letting this test
    /// pass quietly because nothing was built would make it worthless.
    fn require_binary() {
        let compiler = compiler_dir().expect("تعذر تحديد مجلد المترجم");
        if let Err(error) = compiler_binary(&compiler) {
            panic!(
                "{error}\n\nهذا اختبار حيّ: ابنِ المترجم أو عيّن SHAHIN_BIN ثم أعد تشغيله."
            );
        }
    }

    #[test]
    #[ignore = "runs the real compiler end to end and needs a built shahin binary"]
    fn a_valid_run_separates_the_program_and_writes_nothing_into_the_repo_root() {
        require_binary();
        let repo_root = compiler_dir().unwrap();
        let stray_exe = repo_root.join("output.exe");
        let stray_before = file_mtime_ms(&stray_exe);

        let workspace = live_workspace("valid", VALID_SOURCE);
        let report = run_shahin_code(
            workspace.to_string_lossy().into_owned(),
            "probe.sha".to_string(),
            Some(true),
            Some(240_000),
        )
        .unwrap_or_else(|error| panic!("رفض IDE مشروعًا سليمًا: {error}"));

        assert!(
            report.ok,
            "stage={} warning={:?}\n--- compiler log ---\n{}",
            report.stage,
            report.warning,
            report.compiler_output
        );
        assert_eq!(report.stage, "program");
        assert_eq!(report.exit_code, Some(0));
        assert!(
            !report.timed_out,
            "the whole compile-and-run took {} ms against a 240000 ms budget",
            report.elapsed_ms
        );
        assert!(
            report.program_stdout.contains("IDE-LIVE-OK"),
            "مخرجات البرنامج يجب أن تكون في program_stdout، والواقع {:?}",
            report.program_stdout
        );
        assert!(
            !report.program_stdout.contains(PROGRAM_OUTPUT_DELIMITER),
            "الفاصل ملك المترجم لا نصٌّ طبعه البرنامج"
        );
        assert!(
            !report.compiler_output.contains("IDE-LIVE-OK"),
            "مخرجات البرنامج لا يجوز أن تُخلط بسجل المترجم"
        );
        assert!(report.program_started, "a completed run started the program");

        // The compiler's artifacts belong in the per-file run cell, which sits
        // under `.build-temp/runs` — never under the project folder.
        let work_dir = Path::new(&report.work_dir);
        let runs_root = runs_root();
        assert_eq!(
            work_dir.parent().map(|p| p.to_path_buf()),
            Some(runs_root),
            "المجلد العامل يجب أن يكون خلية تحت {}\nوالواقع {}",
            runs_root.display(),
            work_dir.display()
        );
        assert!(
            work_dir.join("output.exe").is_file(),
            "الملف التنفيذي يجب أن يُكتب داخل الخلية: {}",
            work_dir.display()
        );

        // And the repository root is exactly as it was found. If this fails, the
        // run path has gone back to writing into the team's tree.
        assert_eq!(
            file_mtime_ms(&stray_exe),
            stray_before,
            "ألمس هذا التشغيل {} — فالمجلد العامل للمترجم خاطئ مجددًا",
            stray_exe.display()
        );
    }

    #[test]
    #[ignore = "runs the real compiler and needs a built shahin binary"]
    fn a_broken_program_is_blamed_on_the_stage_that_actually_failed() {
        require_binary();
        let workspace = live_workspace("broken", BROKEN_SOURCE);
        let report = run_shahin_code(
            workspace.to_string_lossy().into_owned(),
            "probe.sha".to_string(),
            Some(true),
            Some(240_000),
        )
        .expect("على الـIDE أن يجيب ولو رفض المترجم المصدر");

        assert!(!report.ok);
        assert_ne!(
            report.stage, "program",
            "مصدر يرفضه المترجم لا يجوز أن يُبلَّغ كبرنامج اكتمل: {:?}",
            report.compiler_output
        );
        assert!(
            !report.compiler_output.trim().is_empty(),
            "فشل بلا سجل يقرؤه المستخدم طريق مسدود"
        );
        assert!(
            report.program_stdout.is_empty() || report.program_started,
            "نُسبت مخرجات للبرنامج دون أن يبدأ"
        );
    }
}
