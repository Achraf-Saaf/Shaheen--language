        <section className="flex h-56 shrink-0 flex-col border-t border-gray-800 bg-black">
          <div className="flex items-center gap-3 border-b border-gray-800 bg-gray-950 px-4 py-2 text-sm text-gray-400">
            <TerminalIcon className="h-4 w-4 shrink-0" />
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => setActivePane("program")}
                disabled={!report}
                aria-pressed={activePane === "program"}
                className={paneTabClass(activePane === "program", !report)}
                title="ما طبعه برنامجك، مفصولًا عن كلام المترجم"
              >
                مخرجات البرنامج
              </button>
              <button
                type="button"
                onClick={() => setActivePane("compiler")}
                aria-pressed={activePane === "compiler"}
                className={paneTabClass(activePane === "compiler", false)}
                title="ما قاله المترجم، وحالة آخر تشغيل"
              >
                سجل المترجم
              </button>
            </div>
            <span
              className="ms-auto flex min-w-0 items-center gap-2 text-[11px] text-gray-500"
              dir="ltr"
              title={compilerInfo?.binary ?? compilerInfo?.error ?? ""}
            >
              {compilerInfo?.modified_unix_ms != null && (
                <span className="shrink-0">{compilerAgeLabel(compilerInfo.modified_unix_ms)}</span>
              )}
              <span className="truncate">
                {compilerInfo?.binary
                  ? shortPath(compilerInfo.binary).split(/[\\/]/).slice(-3).join("\\")
                  : "لا مترجم"}
              </span>
            </span>
          </div>

          {report && (
            <div className="border-b border-gray-800 bg-gray-950 px-4 py-1.5 text-[11px]">
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <span className={report.ok ? "text-green-400" : "text-red-400"}>
                  {stageLabel(report.stage)}
                </span>
                <span className="text-gray-500" dir="ltr">
                  exit {report.exit_code ?? "—"}
                </span>
                <span className="text-gray-500" dir="ltr">
                  {(report.elapsed_ms / 1000).toFixed(2)}s
                </span>
                <span className="text-gray-500" dir="ltr">
                  {report.arena ? "arena" : "legacy"}
                </span>
                <span className="truncate text-gray-600" dir="ltr" title={report.work_dir}>
                  {shortPath(report.work_dir)}
                </span>
              </div>
              {report.warning && (
                <p className="mt-1 flex items-start gap-1.5 text-amber-400">
                  <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                  <span>{report.warning}</span>
                </p>
              )}
            </div>
          )}

          <pre
            className="ide-scrollbar m-0 flex-1 overflow-auto whitespace-pre-wrap break-words p-4 font-code text-sm text-green-400"
            dir="auto"
          >
            {paneText}
          </pre>
          <div
            className="shrink-0 truncate border-t border-gray-800 bg-gray-950 px-4 py-1 text-[11px] text-gray-500"
            dir="auto"
            title={output}
          >
            {output}
          </div>
        </section>
