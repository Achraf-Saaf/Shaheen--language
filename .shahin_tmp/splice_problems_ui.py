# -*- coding: utf-8 -*-
"""Add the problems pane to the IDE front end.

App.tsx is full of Arabic, and the Edit tool cannot match multi-line Arabic, so
this splices on ASCII anchors with one assertion each.
"""
import io

P = r"A:\wtd\wtd\shahin_ide\src\App.tsx"
text = io.open(P, encoding="utf-8").read()

# 1. The component, just before buildFileTree.
anchor = "function buildFileTree(paths: string[]): FileNode[] {"
assert text.count(anchor) == 1
component = '''// The problems panel is a reading of the compiler's own words, so it states
// what the compiler actually gave rather than what a panel would like to have:
// a code (null on the arena path, which prints none — DEBT-E2E-05), a position
// (null there too), and on the legacy path a coordinate that this compiler
// prints as `1:1` for every error whatever line it is on (DEBT-E2E-06), which
// is labelled as the fallback it is and never drawn as a location. A failed run
// whose log this reader cannot parse says so, instead of showing an empty list
// that would read as "the program is clean".
function problemPositionLabel(problem: Problem): string {
  if (problem.line != null && problem.column != null) {
    if (problem.position_is_fallback) {
      return "المترجم لم يعطِ موضعًا: يُبلِّغ 1:1 عن كل خطأ، فلا يوضع علامة على السطر الأول";
    }
    return `السطر ${problem.line}، العمود ${problem.column}`;
  }
  if (problem.origin === "arena-block") {
    return "لا موضع: هذا المسار لا يطبع مواضع للأخطاء";
  }
  if (problem.origin === "gate") {
    return "لا موضع: بوابة الملكية لا تعطي سطرًا";
  }
  return "لا موضع في السجل";
}

function ProblemsPane({
  report,
  onOpenLog,
}: {
  report: RunReport | null;
  onOpenLog: () => void;
}) {
  if (!report) {
    return <p className="p-4 text-sm text-gray-500">لم يُشغَّل شيء بعد.</p>;
  }

  const { problems, recognised, internal_noise } = report.diagnostics;

  if (report.ok && problems.length === 0) {
    return (
      <p className="p-4 text-sm text-green-400">لم يبلغ المترجم عن أي مشكلة في برنامجك.</p>
    );
  }

  if (problems.length === 0) {
    return (
      <div className="p-4 text-sm">
        <p className="text-amber-400">
          {recognised
            ? "قرأ المحرر كتلة الأخطاء فلم يجد فيها سطرًا عن برنامجك؛ المشكلة التي أوقفت التشغيل ليست مكتوبة بصيغة يعرفها المحرر."
            : "لم يقرأ المحرر شيئًا من سجل المترجم، لذلك لا يقول إن البرنامج سليم."}
        </p>
        <button
          type="button"
          onClick={onOpenLog}
          className="mt-2 rounded border border-gray-700 px-2 py-1 text-xs text-gray-300 hover:bg-gray-900"
        >
          افتح سجل المترجم
        </button>
      </div>
    );
  }

  return (
    <ul className="ide-scrollbar m-0 flex-1 list-none overflow-auto p-4 font-code text-sm">
      {problems.map((problem, index) => (
        <li key={index} className="mb-3 border-b border-gray-900 pb-2 last:border-b-0">
          <div className="flex flex-wrap items-center gap-2">
            <span className={problem.severity === "warning" ? "text-amber-400" : "text-red-400"}>
              {problem.severity === "warning" ? "تحذير" : "خطأ"}
            </span>
            {problem.code && (
              <code dir="ltr" className="rounded bg-gray-900 px-1.5 py-0.5 text-[11px] text-gray-300">
                {problem.code}
              </code>
            )}
            <span dir="auto" className="text-[11px] text-gray-500">
              {problemPositionLabel(problem)}
            </span>
            {problem.occurrences > 1 && (
              <span dir="ltr" className="text-[11px] text-gray-500">
                ×{problem.occurrences}
              </span>
            )}
          </div>
          <p dir="auto" className="mt-1 break-words text-gray-200">
            {problem.message}
          </p>
        </li>
      ))}
      {internal_noise > 0 && (
        <li className="mt-2 text-[11px] text-gray-600" dir="auto">
          {internal_noise} سطرًا في السجل يتكلم عن المكتبة القياسية داخل المترجم نفسه، لا عن
          برنامجك؛ أُبقيت هنا بعيدًا عن القائمة حتى لا تغطي سطرًا واحدًا يخصك.
          <button
            type="button"
            onClick={onOpenLog}
            className="ms-2 rounded border border-gray-800 px-1.5 py-0.5 text-[11px] text-gray-400 hover:bg-gray-900"
          >
            اقرأها
          </button>
        </li>
      )}
    </ul>
  );
}

'''
text = text.replace(anchor, component + anchor, 1)

# 2. The tab button, inserted before the tab row closes.
anchor2 = """              </button>
            </div>
            <span
              className="ms-auto flex min-w-0 items-center gap-2 text-[11px] text-gray-500\""""
assert text.count(anchor2) == 1, text.count(anchor2)
new_tab = """              </button>
              <button
                type="button"
                onClick={() => setActivePane("problems")}
                disabled={!report}
                aria-pressed={activePane === "problems"}
                className={paneTabClass(activePane === "problems", !report)}
                title="ما بلغ عنه المترجم عن برنامجك، سطرًا سطرًا، بغير مواضع مخترعة"
              >
                المشكلات
                {report && report.diagnostics.problems.length > 0 && (
                  <span className="ms-1 rounded bg-red-950 px-1.5 text-[11px] text-red-300">
                    {report.diagnostics.problems.length}
                  </span>
                )}
              </button>
            </div>
            <span
              className="ms-auto flex min-w-0 items-center gap-2 text-[11px] text-gray-500\""""
text = text.replace(anchor2, new_tab, 1)

# 3. The body: the problems pane replaces the log <pre> when that tab is chosen.
anchor3 = """          <pre
            className="ide-scrollbar m-0 flex-1 overflow-auto whitespace-pre-wrap break-words p-4 font-code text-sm text-green-400"
            dir="auto"
          >
            {paneText}
          </pre>"""
assert text.count(anchor3) == 1
replacement = """          {activePane === "problems" ? (
            <ProblemsPane report={report} onOpenLog={() => setActivePane("compiler")} />
          ) : (
            <pre
              className="ide-scrollbar m-0 flex-1 overflow-auto whitespace-pre-wrap break-words p-4 font-code text-sm text-green-400"
              dir="auto"
            >
              {paneText}
            </pre>
          )}"""
text = text.replace(anchor3, replacement, 1)

io.open(P, "w", encoding="utf-8", newline="\n").write(text)
print("App.tsx spliced; lines:", text.count("\n") + 1)
