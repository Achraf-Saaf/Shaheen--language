  const refreshCompilerStatus = async (): Promise<CompilerStatus | null> => {
    try {
      const status = await invoke<CompilerStatus>("compiler_status");
      setCompilerInfo(status);
      return status;
    } catch (error) {
      setOutput(`تعذر التحقق من المترجم:\n${String(error)}`);
      return null;
    }
  };

  const handleRun = async () => {
    if (isSaving || isRunning || isBuilding) {
      setOutput("انتظر اكتمال العملية الحالية قبل بدء تشغيل جديد.");
      return;
    }
    if (!workspaceDir || !currentFile) {
      setOutput("افتح ملف شاهين قبل تشغيله.");
      return;
    }

    // Which binary is about to run is not decoration: the repository can hold
    // several builds under target/, and a stale one explains failures that have
    // nothing to do with the code on screen.
    const status = compilerInfo ?? (await refreshCompilerStatus());
    if (!status?.binary) {
      setReport(null);
      setActivePane("compiler");
      setOutput(status?.error ?? "لم يُعرف مسار المترجم، ولا يُشغَّل شيء بدونه.");
      return;
    }

    setIsRunning(true);
    setOutput("جاري حفظ الملف ثم الترجمة والتشغيل...");
    try {
      const saved = await handleSave();
      if (!saved) return;

      const startedAt = Date.now();
      const result = await invoke<RunReport>("run_shahin_code", {
        workspaceDir,
        filePath: currentFile,
        arena,
        timeoutMs: ARENA_TIMEOUT_MS,
      });
      setReport(result);
      setActivePane(result.program_started && result.stage === "program" ? "program" : "compiler");
      const wallSeconds = ((Date.now() - startedAt) / 1000).toFixed(1);
      setOutput(
        result.ok
          ? `اكتمل التشغيل خلال ${wallSeconds} ثانية (${status.binary}).`
          : `${stageLabel(result.stage)} — حالة الخروج ${result.exit_code ?? "غير معروفة"} خلال ${wallSeconds} ثانية.`,
      );
    } catch (error) {
      setReport(null);
      setActivePane("compiler");
      setOutput(`خطأ أثناء التنفيذ:\n${String(error)}`);
    } finally {
      setIsRunning(false);
    }
  };

  const handleBuildCompiler = async () => {
    if (isSaving || isRunning || isBuilding) {
      setOutput("انتظر اكتمال العملية الحالية.");
      return;
    }

    // `cargo build` locks the compiler's target directory for the whole build,
    // so it never runs quietly: another workstream's build would stall on it.
    const go = await confirm(
      "بناء المترجم يشغّل cargo على مجلد target الخاص بالمترجم ويقفله حتى ينتهي، " +
        "فإن كان فريق آخر يعمل على المترجم الآن فقد يتوقف عمله. هل تريد المتابعة؟",
      { title: "بناء المترجم", kind: "warning", okLabel: "ابنِ الآن", cancelLabel: "إلغاء" },
    );
    if (!go) return;

    setIsBuilding(true);
    setReport(null);
    setActivePane("compiler");
    setOutput("جاري بناء المترجم...");
    try {
      const built = await invoke<BuildReport>("build_compiler", { release: true });
      const status = await refreshCompilerStatus();
      setOutput(
        built.ok
          ? `تم بناء المترجم في ${(built.elapsed_ms / 1000).toFixed(1)} ثانية.\n` +
              `${status?.binary ?? ""}\n\n${built.log}`
          : `فشل بناء المترجم (${
              built.timed_out
                ? "انتهت المهلة"
                : `حالة الخروج ${built.exit_code ?? "غير معروفة"}`
            }):\n${built.log}`,
      );
    } catch (error) {
      setOutput(`تعذر تشغيل بناء المترجم:\n${String(error)}`);
    } finally {
      setIsBuilding(false);
    }
  };
