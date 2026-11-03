/// How the IDE reads the CLI's log.
///
/// The compiler prints its own stage banners and the program's stdout to one
/// stream, and separates the program with a line of eighteen `=` on each side
/// (`src/main.rs`, both run paths). Those delimiters are ASCII, which is why
/// the split anchors on them and not on the Arabic banner around them:
/// `src/main.rs` is mojibake in the working tree, so its Arabic words arrive
/// as garbage and cannot be trusted as a marker.
enum LogSplit {
    /// Both delimiters found: the text between them is the program's own bytes.
    Complete {
        before: String,
        program: String,
        after: String,
        extra_delimiters: usize,
    },
    /// The opening delimiter was printed and the closing one never was. The CLI
    /// exits 1 inside `run_exe`'s error branch — which is between the two — so
    /// what follows the opener is the CLI's own report about the program,
    /// including its exit status, stdout and stderr.
    Started { before: String, remainder: String },
    /// No delimiter anywhere: the program never started.
    Absent { log: String },
}

fn split_program_output(stdout: &[u8]) -> LogSplit {
    let text = String::from_utf8_lossy(stdout).into_owned();
    let lines: Vec<&str> = text.split('\n').collect();
    let marks: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim_end_matches('\r') == PROGRAM_OUTPUT_DELIMITER)
        .collect();

    let Some(&open) = marks.first() else {
        return LogSplit::Absent { log: text };
    };
    let before = lines[..open].join("\n");

    let Some(&close) = marks.get(1) else {
        return LogSplit::Started {
            before,
            remainder: lines[open + 1..].join("\n"),
        };
    };

    LogSplit::Complete {
        before,
        program: lines[open + 1..close].join("\n"),
        after: lines[close + 1..].join("\n"),
        extra_delimiters: marks.len().saturating_sub(2),
    }
}

fn append_section(target: &mut String, heading: &str, body: &str) {
    if body.trim().is_empty() {
        return;
    }
    if !target.trim().is_empty() {
        target.push('\n');
    }
    target.push_str("--- ");
    target.push_str(heading);
    target.push_str(" ---\n");
    target.push_str(body.trim_end());
    target.push('\n');
}

#[derive(serde::Serialize)]
struct RunReport {
    ok: bool,
    stage: String,
    exit_code: Option<i32>,
    timed_out: bool,
    elapsed_ms: u128,
    compiler_output: String,
    program_stdout: String,
    program_started: bool,
    warning: Option<String>,
    work_dir: String,
    binary: String,
    arena: bool,
}

/// Compile and run a file through the prebuilt compiler in one bounded process.
///
/// The single invocation is forced, not chosen for convenience: the CLI has no
/// stage that produces `output.exe` without running it, so a "compile here, run
/// there" design would execute the program twice and duplicate every side
/// effect. The IDE therefore reads the program's stdout out of the CLI's log and
/// says plainly which parts of that log it could not separate.
#[tauri::command]
fn run_shahin_code(
    workspace_dir: String,
    file_path: String,
    arena: Option<bool>,
    timeout_ms: Option<u64>,
) -> Result<RunReport, String> {
    let use_arena = arena.unwrap_or(true);
    let source_file = normalize_external_path(resolve_workspace_file(
        &workspace_dir,
        &file_path,
        false,
    )?);
    let compiler = compiler_dir()?;
    let binary = compiler_binary(&compiler)?;
    let work_dir = prepare_run_dir(&workspace_dir, &file_path)?;
    trace_ide_run(&format!(
        "run: binary={} source={} work={} arena={}",
        binary.display(),
        source_file.display(),
        work_dir.display(),
        use_arena
    ));

    let mut command = Command::new(&binary);
    command.arg(&source_file);
    if use_arena {
        command.arg("--arena");
    }
    command.current_dir(&work_dir);
    configure_compiler_command(&mut command, &compiler)?;

    let budget_ms = timeout_ms.unwrap_or(DEFAULT_RUN_TIMEOUT_MS);
    let executed =
        run_bounded(&mut command, std::time::Duration::from_millis(budget_ms))?;

    let stderr_text = String::from_utf8_lossy(&executed.stderr).into_owned();
    let mut stage = "compile".to_string();
    let mut program_stdout = String::new();
    let mut program_started = false;
    let mut warning: Option<String> = None;
    let mut compiler_output = String::new();

    match split_program_output(&executed.stdout) {
        LogSplit::Complete {
            before,
            program,
            after,
            extra_delimiters,
        } => {
            stage = "program".to_string();
            program_stdout = program;
            program_started = true;
            append_section(&mut compiler_output, "سجل المترجم", &before);
            append_section(&mut compiler_output, "سجل المترجم بعد مخرجات البرنامج", &after);
            append_section(&mut compiler_output, "stderr للمترجم", &stderr_text);
            if extra_delimiters > 0 {
                warning = Some(format!(
                    "احتوى السجل على {} سطر فاصل زائد عن زوج مخرجات البرنامج، لذلك لم يستطع \
                     المحرر أن يجزم بأي فاصل ملك المترجم وأيها طبعه برنامجك. راجع القسمين معًا \
                     قبل أن تحكم على المخرجات.",
                    extra_delimiters
                ));
            }
        }
        LogSplit::Started { before, remainder } => {
            stage = "program-failed".to_string();
            program_started = true;
            append_section(&mut compiler_output, "سجل المترجم", &before);
            append_section(&mut compiler_output, "تقرير المترجم عن فشل التشغيل", &remainder);
            append_section(&mut compiler_output, "stderr للمترجم", &stderr_text);
            warning = Some(
                "بدأ البرنامج ولم يكتمل. المترجم هو الذي أبلغ عن ذلك بكلماته في القسم الثاني، \
                 وفيه حالة الخروج ومخرجات البرنامج وstderr الخاصة به؛ المحرر لا يستطيع أن \
                 يستخرجهما في حقل منفصل لأن المترجم لا يرسلهما إليه."
                    .to_string(),
            );
        }
        LogSplit::Absent { log } => {
            append_section(&mut compiler_output, "سجل المترجم", &log);
            append_section(&mut compiler_output, "stderr للمترجم", &stderr_text);
            if executed.exit == Some(0) && !executed.timed_out {
                stage = "unreported".to_string();
                warning = Some(
                    "أنهى المترجم عمله بلا خطأ لكنه لم يطبع قسم مخرجات البرنامج الذي ينتظره \
                     المحرر (سطر من ثمانية عشر علامة =). إما أن مسار التشغيل في الواجهة \
                     الطرفية تغيّر، أو أن الملف لا يحتوي برنامجًا يُشغَّل. لا يقرّر المحرر أن \
                     المخرجات فارغة."
                        .to_string(),
                );
            } else {
                stage = "compile".to_string();
            }
        }
    }

    if compiler_output.trim().is_empty() {
        compiler_output.push_str("(لا مخرجات من المترجم)");
    }

    if executed.timed_out {
        stage = "timeout".to_string();
        warning = Some(format!(
            "انتهت المهلة ({budget_ms} مللي ثانية للعملية كلها: الترجمة ثم البرنامج) وأُوقفت \
             شجرة العمليات. لا يعرف المحرر هل كانت الترجمة بطيئة أم البرنامج في حلقة لا \
             تنتهي، لأن المترجم يشغّل البرنامج داخل نفس العملية. مرّر timeout_ms أكبر لإعادة \
             المحاولة بميزانية أطول."
        ));
    }

    let ok = executed.exit == Some(0) && !executed.timed_out && stage == "program";

    Ok(RunReport {
        ok,
        stage,
        exit_code: executed.exit,
        timed_out: executed.timed_out,
        elapsed_ms: executed.elapsed_ms,
        compiler_output,
        program_stdout,
        program_started,
        warning,
        work_dir: work_dir.to_string_lossy().into_owned(),
        binary: binary.to_string_lossy().into_owned(),
        arena: use_arena,
    })
}
