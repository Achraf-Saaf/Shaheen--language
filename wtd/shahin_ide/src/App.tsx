import { useEffect, useMemo, useRef, useState } from "react";
import { confirm, open } from "@tauri-apps/plugin-dialog";
import { ShahinCodeMirrorEditor } from "./ShahinCodeMirrorEditor";
import {
  Play,
  Folder,
  FolderOpen,
  FileCode2,
  Terminal as TerminalIcon,
  Save,
  RefreshCw,
  Plus,
  ChevronDown,
  ChevronLeft,
  Hammer,
  AlertTriangle,
} from "lucide-react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createLspSession, type LspSession, type LspStatus } from "./lspSession";
import {
  applyTextEditsToString,
  flattenSymbols,
  lspStatusText,
  type LspBinding,
  type LspTextEdit,
  type OutlineRow,
} from "./shahinLsp.ts";
import "./App.css";

const starterCode = `// برنامج الترحيب بلغة شاهين
دالة الرئيسي() {
    اطبع("مرحباً بك في بيئة تطوير شاهين!")
    أرجع 0
}`;

/** file:/// URI the backend echoes in publishDiagnostics — must be built
 *  the same way for didOpen/didChange and diagnosticsFor lookups. */
function workspaceFileUri(workspaceDir: string, relPath: string): string {
  if (!workspaceDir || !relPath) return "";
  const joined = `${workspaceDir}/${relPath}`.replace(/\\/g, "/");
  if (joined.startsWith("file:///")) return joined;
  return `file:///${joined.replace(/^\/+/, "")}`;
}

/** Inverse of workspaceFileUri for navigation/edit callbacks: a
 *  file:/// URI → workspace-relative path, or null when outside. */
function workspaceRelFromUri(workspaceDir: string, uri: string): string | null {
  if (!workspaceDir || !uri.startsWith("file:///")) return null;
  const p = uri.slice("file:///".length).replace(/\\/g, "/");
  const ws = workspaceDir.replace(/\\/g, "/").replace(/\/+$/, "");
  if (!p.startsWith(`${ws}/`)) return null;
  return p.slice(ws.length + 1);
}

// One problem as the compiler stated it. Every field is the compiler's own:
// `code` is null on the path that prints no code, `line`/`column` are null on
// the path that prints no position, and `position_is_fallback` marks the
// coordinate this compiler prints for every error whatever line it is on.
type Problem = {
  code: string | null;
  message: string;
  severity: string;
  line: number | null;
  column: number | null;
  position_is_fallback: boolean;
  origin: string;
  occurrences: number;
};

type Diagnostics = {
  problems: Problem[];
  recognised: boolean;
  internal_noise: number;
};

type RunReport = {
  ok: boolean;
  stage: string;
  exit_code: number | null;
  timed_out: boolean;
  elapsed_ms: number;
  compiler_output: string;
  program_stdout: string;
  program_started: boolean;
  warning: string | null;
  work_dir: string;
  binary: string;
  arena: boolean;
  diagnostics: Diagnostics;
};

type CompilerStatus = {
  compiler_dir: string;
  binary: string | null;
  modified_unix_ms: number | null;
  error: string | null;
};

type BuildReport = {
  ok: boolean;
  exit_code: number | null;
  timed_out: boolean;
  elapsed_ms: number;
  binary: string | null;
  log: string;
};

// Stages the backend can report. An unknown stage is shown verbatim rather than
// mapped to a comfortable label: a stage the IDE does not recognise means the
// compiler's output shape changed, and that is the user's to know about.
const STAGE_LABELS: Record<string, string> = {
  program: "اكتمل البرنامج",
  "program-failed": "بدأ البرنامج وفشل",
  compile: "توقف عند الترجمة",
  timeout: "انتهت المهلة",
  unreported: "أنهى الترجمة بلا قسم مخرجات",
};

// One budget, not two: the compiler runs the program inside its own process, so
// the IDE cannot time the compile apart from the run.
const RUN_TIMEOUT_MS = 195_000;

function stageLabel(stage: string): string {
  return STAGE_LABELS[stage] ?? `مرحلة غير معروفة: ${stage}`;
}

function shortPath(path: string): string {
  return path.replace(/^\\\\\?\\/, "");
}

function compilerAgeLabel(modifiedUnixMs: number | null): string {
  if (modifiedUnixMs === null) return "";
  const ageMinutes = Math.max(0, Math.round((Date.now() - modifiedUnixMs) / 60_000));
  if (ageMinutes < 1) return "قبل لحظات";
  if (ageMinutes < 60) return `قبل ${ageMinutes} دقيقة`;
  const hours = Math.round(ageMinutes / 60);
  if (hours < 48) return `قبل ${hours} ساعة`;
  return `قبل ${Math.round(hours / 24)} يوم`;
}

function paneTabClass(isActive: boolean, isDisabled: boolean): string {
  return `rounded px-2 py-0.5 text-xs transition-colors ${
    isActive ? "bg-gray-800 text-white" : "text-gray-500 hover:bg-gray-900 hover:text-gray-300"
  } ${isDisabled ? "cursor-not-allowed opacity-40 hover:bg-transparent" : ""}`;
}

type FileNode = {
  name: string;
  path: string;
  isDirectory: boolean;
  children: FileNode[];
};

// The problems panel is a reading of the compiler's own words, so it states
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

function buildFileTree(paths: string[]): FileNode[] {
  const root: FileNode[] = [];
  for (const filePath of paths) {
    const parts = filePath.split("/").filter(Boolean);
    let level = root;
    parts.forEach((part, index) => {
      const path = parts.slice(0, index + 1).join("/");
      let node = level.find((item) => item.name === part);
      if (!node) {
        node = {
          name: part,
          path,
          isDirectory: index < parts.length - 1,
          children: [],
        };
        level.push(node);
      }
      if (index < parts.length - 1) {
        node.isDirectory = true;
        level = node.children;
      }
    });
  }

  const sort = (nodes: FileNode[]) => {
    nodes.sort((a, b) => {
      if (a.isDirectory !== b.isDirectory) return a.isDirectory ? -1 : 1;
      return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
    });
    nodes.forEach((node) => sort(node.children));
  };
  sort(root);
  return root;
}

type FileTreeProps = {
  nodes: FileNode[];
  depth: number;
  expanded: Set<string>;
  currentFile: string;
  onToggle: (path: string) => void;
  onSelect: (path: string) => void;
};

function FileTree({
  nodes,
  depth,
  expanded,
  currentFile,
  onToggle,
  onSelect,
}: FileTreeProps) {
  return (
    <>
      {nodes.map((node) => {
        const isOpen = expanded.has(node.path);
        if (node.isDirectory) {
          return (
            <div key={node.path}>
              <button
                type="button"
                onClick={() => onToggle(node.path)}
                className="file-tree-row w-full flex items-center gap-2 rounded px-2 py-1.5 text-right text-gray-400 hover:bg-gray-800 hover:text-white"
                style={{ paddingInlineStart: 8 + depth * 14 }}
                aria-expanded={isOpen}
              >
                {isOpen ? (
                  <ChevronDown className="h-3.5 w-3.5 shrink-0" />
                ) : (
                  <ChevronLeft className="h-3.5 w-3.5 shrink-0" />
                )}
                {isOpen ? (
                  <FolderOpen className="h-4 w-4 shrink-0 text-blue-400" />
                ) : (
                  <Folder className="h-4 w-4 shrink-0 text-blue-400" />
                )}
                <span className="truncate text-sm" dir="auto">{node.name}</span>
              </button>
              {isOpen && (
                <FileTree
                  nodes={node.children}
                  depth={depth + 1}
                  expanded={expanded}
                  currentFile={currentFile}
                  onToggle={onToggle}
                  onSelect={onSelect}
                />
              )}
            </div>
          );
        }

        return (
          <button
            type="button"
            key={node.path}
            onClick={() => onSelect(node.path)}
            className={`file-tree-row w-full flex items-center gap-2 rounded px-2 py-1.5 text-right hover:bg-gray-800 transition-colors ${
              currentFile === node.path
                ? "bg-gray-800 text-white"
                : "text-gray-400"
            }`}
            style={{ paddingInlineStart: 28 + depth * 14 }}
            title={node.path}
          >
            <FileCode2 className="h-4 w-4 shrink-0 text-yellow-500" />
            <span className="truncate text-sm font-code" dir="auto">{node.name}</span>
          </button>
        );
      })}
    </>
  );
}

function App() {
  const isDesktopRuntime = isTauri();
  const [code, setCode] = useState(starterCode);
  const [output, setOutput] = useState("جاري تهيئة بيئة التطوير...");
  const [files, setFiles] = useState<string[]>([]);
  const [workspaceDir, setWorkspaceDir] = useState("");
  const [currentFile, setCurrentFile] = useState("");
  const [isDirty, setIsDirty] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [isRunning, setIsRunning] = useState(false);
  const [isNewFileDialogOpen, setIsNewFileDialogOpen] = useState(false);
  const [newFileName, setNewFileName] = useState("main.sha");
  const [expandedFolders, setExpandedFolders] = useState<Set<string>>(new Set());
  const [cursor, setCursor] = useState({ line: 1, column: 1 });
  const [report, setReport] = useState<RunReport | null>(null);
  const [activePane, setActivePane] = useState<"program" | "compiler" | "problems">("compiler");
  const [arena, setArena] = useState(false);
  const [compilerInfo, setCompilerInfo] = useState<CompilerStatus | null>(null);
  const [isBuilding, setIsBuilding] = useState(false);
  const [lspSession, setLspSession] = useState<LspSession | null>(null);
  const [lspUi, setLspUi] = useState<{ status: LspStatus; latencyMs: number }>({
    status: "stopped",
    latencyMs: 0,
  });
  const [renamePrompt, setRenamePrompt] = useState<{ current: string } | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const renameResolverRef = useRef<((value: string | null) => void) | null>(null);
  const [jumpRequest, setJumpRequest] = useState<{
    line: number;
    character: number;
    nonce: number;
  } | null>(null);
  const jumpNonceRef = useRef(0);
  const [symbols, setSymbols] = useState<{ uri: string; rows: OutlineRow[] }>({
    uri: "",
    rows: [],
  });
  const symbolsTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const fileOpsRef = useRef<{
    openFile: (path: string) => Promise<void>;
    applyEdits: (uri: string, edits: LspTextEdit[]) => Promise<void>;
  }>({ openFile: async () => {}, applyEdits: async () => {} });
  const savedCode = useRef(starterCode);
  const codeRef = useRef(starterCode);
  const workspaceRef = useRef("");
  const fileRef = useRef("");
  fileRef.current = currentFile;
  const lspSessionRef = useRef<LspSession | null>(null);
  const lspBindingRef = useRef<LspBinding | null>(null);

  // P4/S4: one LSP session per app lifetime. Workspace and file are
  // resolved lazily through refs so the binding identity stays stable —
  // the editor builds its extensions once at mount.
  useEffect(() => {
    if (!isDesktopRuntime) return;
    const session = createLspSession({
      invoke: (command, args) => invoke(command, args),
      listen: (event, handler) => listen(event, (e) => handler(e.payload)),
      workspaceDir: () => workspaceRef.current,
    });
    lspSessionRef.current = session;
    lspBindingRef.current = {
      session,
      getUri: () => workspaceFileUri(workspaceRef.current, fileRef.current),
      navigate: (uri, range) => {
        const rel = workspaceRelFromUri(workspaceRef.current, uri);
        if (!rel) {
          setOutput(`التعريف في ملف خارج مساحة العمل: ${uri}`);
          return;
        }
        void fileOpsRef.current.openFile(rel).then(() => {
          setJumpRequest({
            line: range.start.line + 1,
            character: range.start.character,
            nonce: ++jumpNonceRef.current,
          });
        });
      },
      promptRename: (current) =>
        new Promise<string | null>((resolve) => {
          renameResolverRef.current = resolve;
          setRenameValue(current);
          setRenamePrompt({ current });
        }),
      notify: (message) => {
        setOutput((prev) => (prev ? `${prev}\n${message}` : message));
      },
      applyFileEdits: (uri, edits) => fileOpsRef.current.applyEdits(uri, edits),
    };
    setLspSession(session);
    return () => {
      session.dispose();
      lspSessionRef.current = null;
      lspBindingRef.current = null;
      setLspSession(null);
    };
  }, [isDesktopRuntime]);

  /** (Re)start the sidecar for the currently selected workspace. */
  const startLsp = () => {
    void lspSessionRef.current?.start().catch((error) => {
      setOutput(`تعذّر تشغيل خادم اللغة (LSP):\n${String(error)}`);
    });
  };

  // Status bar mirror: the session is mutable state, so subscribe to
  // transitions instead of polling.
  useEffect(() => {
    if (!lspSession) return;
    const update = () =>
      setLspUi({ status: lspSession.status, latencyMs: lspSession.lastLatencyMs });
    update();
    return lspSession.onStatus(update);
  }, [lspSession]);

  // When the sidecar becomes ready, refresh the outline for the open file.
  useEffect(() => {
    if (lspUi.status === "ready") void refreshSymbols();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lspUi.status]);

  const answerRename = (value: string | null) => {
    renameResolverRef.current?.(value);
    renameResolverRef.current = null;
    setRenamePrompt(null);
  };

  /** Cross-file WorkspaceEdit chunk: read → apply → save inside the
   *  workspace (same containment rule as every document command). */
  const applyLspFileEdits = async (uri: string, edits: LspTextEdit[]) => {
    const workspace = workspaceRef.current;
    const rel = workspaceRelFromUri(workspace, uri);
    if (!rel) throw new Error(`rename target outside workspace: ${uri}`);
    if (rel === fileRef.current) return; // current doc is edited in-editor
    const content = await invoke<string>("read_file", {
      workspaceDir: workspace,
      path: rel,
    });
    const next = applyTextEditsToString(content, edits);
    await invoke("save_file", { workspaceDir: workspace, path: rel, content: next });
    setOutput(`طُبّقت إعادة التسمية على ${rel}.`);
  };

  const refreshSymbols = async (pathOverride?: string) => {
    const session = lspSessionRef.current;
    // fileRef only updates on re-render; callers that just selected a
    // file must pass it explicitly or the outline queries the previous
    // document (P4/S6B — measured live: outline stayed empty on open).
    const target = pathOverride ?? fileRef.current;
    const uri = workspaceFileUri(workspaceRef.current, target);
    if (!session || session.status !== "ready" || !uri) {
      setSymbols({ uri: "", rows: [] });
      return;
    }
    try {
      const result = await session.request("lsp_symbols", { uri });
      setSymbols({ uri, rows: flattenSymbols(result) });
    } catch {
      setSymbols({ uri: "", rows: [] });
    }
  };
  const workspaceEpoch = useRef(0);
  const fileReadSequence = useRef(0);
  const fileListSequence = useRef(0);

  useEffect(() => {
    codeRef.current = code;
  }, [code]);

  const fileTree = useMemo(() => buildFileTree(files), [files]);
  const programPaneText = (() => {
    if (!report) return "(لم يُشغَّل شيء بعد)";
    if (report.program_stdout.trim() === "") {
      return report.stage === "program"
        ? "(لم يطبع البرنامج شيئًا)"
        : "(لا مخرجات مفصولة عن سجل المترجم)";
    }
    return report.program_stdout;
  })();
  const paneText =
    activePane === "program" ? programPaneText : report ? report.compiler_output : output;


  const fetchFiles = async (dirPath: string) => {
    if (!dirPath) return;
    const requestId = ++fileListSequence.current;
    try {
      const fileList = await invoke<string[]>("list_files", { dirPath });
      if (requestId !== fileListSequence.current || workspaceRef.current !== dirPath) return;
      setFiles(fileList);
      setExpandedFolders(new Set());
    } catch (error) {
      if (requestId !== fileListSequence.current || workspaceRef.current !== dirPath) return;
      setFiles([]);
      setOutput(`تعذر قراءة ملفات المشروع:\n${String(error)}`);
    }
  };

  useEffect(() => {
    if (!isDesktopRuntime) {
      setOutput("هذه معاينة متصفح فقط. افتح تطبيق Shahin IDE المكتبي لتفعيل اختيار المجلدات والملفات والاتصال بمترجم شاهين.");
      return;
    }

    const loadDefaultWorkspace = async () => {
      const requestEpoch = workspaceEpoch.current;
      try {
        const dirPath = await invoke<string>("get_default_workspace");
        if (requestEpoch !== workspaceEpoch.current) return;
        workspaceRef.current = dirPath;
        setWorkspaceDir(dirPath);
        startLsp();
        await fetchFiles(dirPath);
        if (requestEpoch !== workspaceEpoch.current) return;
        setOutput(`المشروع الحالي: ${dirPath.replace(/^\\\\\?\\/, "")}`);
      } catch (error) {
        if (requestEpoch !== workspaceEpoch.current) return;
        setOutput(`اختر مجلد مشروع للبدء.\n${String(error)}`);
      }
    };
    void refreshCompilerStatus();
    void loadDefaultWorkspace();
  }, []);

  const handleSave = async (): Promise<boolean> => {
    if (!workspaceDir || !currentFile) {
      setOutput("افتح ملفًا من المشروع قبل الحفظ.");
      return false;
    }

    if (isSaving) return false;

    const savePath = currentFile;
    const contentToSave = code;
    lspSessionRef.current?.flushChanges();
    setIsSaving(true);
    try {
      await invoke("save_file", {
        workspaceDir,
        path: savePath,
        content: contentToSave,
      });
      savedCode.current = contentToSave;
      const hasNewerEdits = codeRef.current !== contentToSave;
      setIsDirty(hasNewerEdits);
      setOutput(
        hasNewerEdits
          ? `تم حفظ نسخة من ${savePath}. توجد تعديلات أحدث لم تُحفظ بعد.`
          : `تم حفظ الملف ${savePath} بنجاح.`,
      );
      return true;
    } catch (error) {
      setOutput(`فشل الحفظ:\n${String(error)}`);
      return false;
    } finally {
      setIsSaving(false);
    }
  };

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
        timeoutMs: RUN_TIMEOUT_MS,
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

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();
      if ((event.ctrlKey || event.metaKey) && key === "s") {
        event.preventDefault();
        void handleSave();
      } else if (event.key === "F5" || ((event.ctrlKey || event.metaKey) && event.key === "Enter")) {
        event.preventDefault();
        void handleRun();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [code, currentFile, workspaceDir, isSaving, isRunning, isBuilding, arena, compilerInfo]);

  const handleOpenProject = async () => {
    if (!isDesktopRuntime) {
      setOutput("فتح مجلد المشروع يتطلب تشغيل تطبيق Shahin IDE المكتبي عبر Tauri.");
      return;
    }
    if (isSaving || isRunning) {
      setOutput("انتظر اكتمال الحفظ أو التشغيل قبل تغيير المشروع.");
      return;
    }
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "اختر مجلد مشروع شاهين",
      });
      if (typeof selected !== "string") return;
      if (
        isDirty &&
        !(await confirm("لديك تعديلات غير محفوظة. هل تريد تجاهلها وفتح المشروع الآخر؟", { title: "تأكيد تغيير المشروع", kind: "warning", okLabel: "تجاهل التعديلات", cancelLabel: "إلغاء" }))
      ) return;

      const lsp = lspSessionRef.current;
      if (lsp) {
        const prevUri = workspaceFileUri(workspaceRef.current, currentFile);
        if (prevUri) void lsp.closeDocument(prevUri).catch(() => {});
      }

      workspaceEpoch.current++;
      fileReadSequence.current++;
      workspaceRef.current = selected;
      fileListSequence.current++;
      setFiles([]);
      setWorkspaceDir(selected);
      setCurrentFile("");
      savedCode.current = starterCode;
      setCode(starterCode);
      setIsDirty(false);
      setOutput(`تم فتح مجلد المشروع: ${selected}`);
      startLsp();
      await fetchFiles(selected);
    } catch (error) {
      setOutput(`تعذر فتح مجلد المشروع:\n${String(error)}`);
    }
  };

  const handleFileSelect = async (fileName: string) => {
    if (isSaving || isRunning) {
      setOutput("انتظر اكتمال الحفظ أو التشغيل قبل فتح ملف آخر.");
      return;
    }
    if (!workspaceDir || fileName === currentFile) return;
    const previousFile = currentFile;
    const selectedWorkspace = workspaceRef.current;
    const requestEpoch = workspaceEpoch.current;
    const requestId = ++fileReadSequence.current;
    if (
      isDirty &&
      !(await confirm("لديك تعديلات غير محفوظة. هل تريد تجاهلها وفتح الملف الآخر؟", { title: "تأكيد فتح ملف آخر", kind: "warning", okLabel: "تجاهل التعديلات", cancelLabel: "إلغاء" }))
    ) return;
    if (requestEpoch !== workspaceEpoch.current || requestId !== fileReadSequence.current) return;
    try {
      const content = await invoke<string>("read_file", {
        workspaceDir: selectedWorkspace,
        path: fileName,
      });
      if (requestId !== fileReadSequence.current || selectedWorkspace !== workspaceRef.current) return;
      setCurrentFile(fileName);
      savedCode.current = content;
      setCode(content);
      setIsDirty(false);
      setCursor({ line: 1, column: 1 });
      setOutput(`تم فتح الملف: ${fileName}`);
      const lsp = lspSessionRef.current;
      if (lsp && selectedWorkspace) {
        const prevUri = workspaceFileUri(selectedWorkspace, previousFile);
        const nextUri = workspaceFileUri(selectedWorkspace, fileName);
        if (prevUri && prevUri !== nextUri) {
          void lsp.closeDocument(prevUri).catch(() => {});
        }
        if (nextUri) void lsp.openDocument(nextUri, content).catch(() => {});
      }
      void refreshSymbols(fileName);
    } catch (error) {
      if (requestId !== fileReadSequence.current || selectedWorkspace !== workspaceRef.current) return;
      setOutput(`فشل فتح الملف:\n${String(error)}`);
    }
  };

  const handleNewFile = async () => {
    if (isSaving || isRunning || !workspaceDir) return;
    if (
      isDirty &&
      !(await confirm("لديك تعديلات غير محفوظة. هل تريد تجاهلها وإنشاء ملف جديد؟", {
        title: "تأكيد إنشاء ملف",
        kind: "warning",
        okLabel: "تجاهل التعديلات",
        cancelLabel: "إلغاء",
      }))
    ) return;

    setNewFileName("main.sha");
    setIsNewFileDialogOpen(true);
  };

  const handleCreateFile = async () => {
    if (isSaving || isRunning || !workspaceDir) return;
    const selectedWorkspace = workspaceRef.current;
    const requestEpoch = workspaceEpoch.current;
    const fileName = newFileName.trim();
    if (!/^[^\\/:*?"<>|]+\.(sha|wtd)$/i.test(fileName)) {
      setOutput("اسم الملف غير صالح. استخدم اسمًا ينتهي بـ .sha أو .wtd دون مسارات.");
      return;
    }
    if (files.some((file) => file.toLocaleLowerCase() === fileName.toLocaleLowerCase())) {
      setOutput("يوجد ملف بهذا الاسم بالفعل.");
      return;
    }

    setIsSaving(true);
    try {
      await invoke("save_file", { workspaceDir: selectedWorkspace, path: fileName, content: "" });
      if (requestEpoch !== workspaceEpoch.current || selectedWorkspace !== workspaceRef.current) return;
      setFiles((current) => [...current, fileName].sort((a, b) => a.localeCompare(b)));
      setCurrentFile(fileName);
      savedCode.current = "";
      setCode("");
      setIsDirty(false);
      setCursor({ line: 1, column: 1 });
      setIsNewFileDialogOpen(false);
      setOutput(`تم إنشاء الملف: ${fileName}`);
      const lsp = lspSessionRef.current;
      if (lsp) {
        const prevUri = workspaceFileUri(selectedWorkspace, currentFile);
        const nextUri = workspaceFileUri(selectedWorkspace, fileName);
        if (prevUri && prevUri !== nextUri) {
          void lsp.closeDocument(prevUri).catch(() => {});
        }
        if (nextUri) void lsp.openDocument(nextUri, "").catch(() => {});
      }
    } catch (error) {
      if (requestEpoch === workspaceEpoch.current && selectedWorkspace === workspaceRef.current) {
        setOutput(`تعذر إنشاء الملف:\n${String(error)}`);
      }
    } finally {
      setIsSaving(false);
    }
  };

  const toggleFolder = (path: string) => {
    setExpandedFolders((current) => {
      const next = new Set(current);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  fileOpsRef.current = {
    openFile: (path) => handleFileSelect(path),
    applyEdits: applyLspFileEdits,
  };

  const lspUiText = lspStatusText(isDesktopRuntime ? lspUi.status : "browser");
  const currentFileUri = workspaceFileUri(workspaceRef.current, fileRef.current);
  const outlineRows = symbols.uri === currentFileUri ? symbols.rows : [];

  return (
    <div dir="rtl" lang="ar" className="flex h-screen overflow-hidden bg-gray-900 font-arabic text-gray-300">
      <aside className="flex w-72 shrink-0 flex-col border-l border-gray-800 bg-gray-950">
        <div className="flex items-center justify-between border-b border-gray-800 p-4">
          <div className="flex items-center gap-2">
            <Folder className="h-5 w-5 text-blue-400" />
            <span className="font-bold text-gray-100">مستكشف المشروع</span>
          </div>
          <button
            type="button"
            onClick={() => void fetchFiles(workspaceDir)}
            disabled={!workspaceDir}
            className="rounded p-1 text-gray-400 transition-colors hover:bg-gray-800 hover:text-white disabled:opacity-40"
            title="تحديث الملفات"
            aria-label="تحديث الملفات"
          >
            <RefreshCw className="h-4 w-4" />
          </button>
        </div>

        <button
          type="button"
          onClick={() => void handleOpenProject()}
          disabled={!isDesktopRuntime}
          title={!isDesktopRuntime ? "يتطلب تطبيق Tauri المكتبي" : "فتح مجلد مشروع"}
          className="mx-3 mb-2 mt-3 flex items-center justify-center gap-2 rounded bg-blue-700 px-3 py-2 text-sm text-white transition-colors hover:bg-blue-600 disabled:cursor-not-allowed disabled:opacity-40"
        >
          <FolderOpen className="h-4 w-4" />
          <span>فتح مجلد مشروع</span>
        </button>
        <button
          type="button"
          onClick={() => void handleNewFile()}
          disabled={!workspaceDir}
          className="mx-3 mb-2 flex items-center justify-center gap-2 rounded border border-gray-700 px-3 py-2 text-sm text-gray-300 transition-colors hover:bg-gray-800 disabled:opacity-40"
        >
          <Plus className="h-4 w-4" />
          <span>ملف جديد</span>
        </button>

        <div className="px-3 pb-3 text-[11px] text-gray-500" title={workspaceDir}>
          <div className="mb-1">مساحة العمل</div>
          <div className="break-all font-code" dir="ltr">{workspaceDir ? workspaceDir.replace(/^\\\\\?\\/, "") : "لم يتم اختيار مشروع"}</div>
        </div>

        <div className="ide-scrollbar min-h-0 flex-1 overflow-y-auto border-t border-gray-800 p-2">
          {fileTree.length > 0 ? (
            <FileTree
              nodes={fileTree}
              depth={0}
              expanded={expandedFolders}
              currentFile={currentFile}
              onToggle={toggleFolder}
              onSelect={(path) => void handleFileSelect(path)}
            />
          ) : (
            <div className="mt-4 px-2 text-center text-xs text-gray-500">
              لا توجد ملفات .sha أو .wtd ضمن هذا المشروع
            </div>
          )}
        </div>
        {outlineRows.length > 0 && (
          <div className="border-t border-gray-800">
            <div className="px-3 pb-1 pt-2 text-[11px] font-bold text-gray-400">
              الرموز ({outlineRows.length})
            </div>
            <div className="ide-scrollbar max-h-44 overflow-y-auto px-2 pb-2">
              {outlineRows.map((row, index) => (
                <button
                  key={`${row.line}-${row.character}-${index}`}
                  type="button"
                  onClick={() =>
                    setJumpRequest({
                      line: row.line,
                      character: row.character,
                      nonce: ++jumpNonceRef.current,
                    })
                  }
                  className="flex w-full items-center gap-1 rounded px-1 py-0.5 text-right text-xs text-gray-300 transition-colors hover:bg-gray-800"
                  style={{ paddingRight: `${row.depth * 12 + 4}px` }}
                  title={`${row.kind} — سطر ${row.line}`}
                >
                  <span className="truncate font-code" dir="ltr">{row.name}</span>
                  <span className="mr-auto shrink-0 text-[10px] text-gray-500">{row.kind}</span>
                </button>
              ))}
            </div>
          </div>
        )}
        <div className="border-t border-gray-800 px-3 py-2 text-[11px] text-gray-500">
          {files.length} ملف شاهين
        </div>
      </aside>

      <main className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-12 shrink-0 items-center justify-between border-b border-gray-800 bg-gray-900 px-4">
          <div className="flex min-w-0 items-center gap-4">
            <div className="flex min-w-0 items-center gap-2 text-gray-300">
              <FileCode2 className="h-4 w-4 shrink-0 text-yellow-500" />
              <span className="truncate text-sm font-code" dir="ltr">
                {currentFile ? `${currentFile}${isDirty ? " •" : ""}` : "مثال تجريبي — غير مرتبط بملف"}
              </span>
            </div>
            <button
              type="button"
              onClick={() => void handleSave()}
              disabled={isSaving || !currentFile}
              className="flex items-center gap-1.5 rounded px-2 py-1 text-xs text-gray-400 transition-colors hover:bg-gray-800 hover:text-white disabled:opacity-40"
              title="حفظ (Ctrl+S)"
            >
              <Save className="h-3.5 w-3.5" />
              <span>{isSaving ? "جاري الحفظ..." : "حفظ"}</span>
            </button>
          </div>

          <button
            type="button"
            onClick={() => setArena((previous) => !previous)}
            disabled={isRunning || isBuilding}
            title="المسار الذي يترجم ويشغّل برنامجك: محرك الـarena (--arena) أو مساره القديم"
            className={`rounded border px-2 py-1 text-xs transition-colors disabled:opacity-40 ${
              arena
                ? "border-blue-700 bg-blue-900/40 text-blue-200"
                : "border-gray-700 text-gray-400 hover:bg-gray-800"
            }`}
            dir="ltr"
          >
            {arena ? "arena" : "legacy"}
          </button>
          <button
            type="button"
            onClick={() => void handleBuildCompiler()}
            disabled={isBuilding || isRunning}
            title="بناء المترجم من مصدره؛ يقفل مجلد target أثناء البناء"
            className="flex items-center gap-1.5 rounded border border-gray-700 px-2 py-1 text-xs text-gray-400 transition-colors hover:bg-gray-800 hover:text-white disabled:opacity-40"
          >
            <Hammer className="h-3.5 w-3.5 shrink-0" />
            <span>{isBuilding ? "جاري البناء..." : "بناء المترجم"}</span>
          </button>
          <button
            type="button"
            onClick={() => void handleRun()}
            disabled={isRunning || !currentFile}
            className={`flex items-center gap-2 rounded px-4 py-1.5 text-sm transition-colors ${
              isRunning
                ? "cursor-not-allowed bg-gray-700 text-gray-400"
                : "bg-green-700 text-white hover:bg-green-600 disabled:opacity-40"
            }`}
            title="تشغيل (F5 أو Ctrl+Enter)"
          >
            <Play className="h-4 w-4" />
            <span>{isRunning ? "قيد التشغيل..." : "تشغيل"}</span>
          </button>
        </header>

        <div className="editor-host min-h-0 w-full flex-1">
          <ShahinCodeMirrorEditor
            value={code}
            onChange={(nextCode) => {
              setCode(nextCode);
              setIsDirty(Boolean(currentFile) && nextCode !== savedCode.current);
              const uri = workspaceFileUri(workspaceRef.current, fileRef.current);
              if (uri) lspSessionRef.current?.changeDocument(uri, nextCode);
              if (symbolsTimerRef.current) clearTimeout(symbolsTimerRef.current);
              symbolsTimerRef.current = setTimeout(() => void refreshSymbols(), 800);
            }}
            onCursorChange={setCursor}
            lsp={
              isDesktopRuntime
                ? () => lspBindingRef.current ?? undefined
                : undefined
            }
            lspSession={lspSession}
            jumpRequest={jumpRequest}
          />
        </div>

        <div className="flex h-7 shrink-0 items-center gap-3 border-t border-gray-800 bg-gray-950 px-4 text-[11px]">
          <span className={lspUiText.unavailable ? "text-amber-400" : "text-green-400"}>
            {lspUiText.label}
          </span>
          {lspUi.status === "ready" && (
            <span className="text-gray-500" dir="ltr">
              latency {lspUi.latencyMs}ms
            </span>
          )}
          {lspUiText.unavailable && (
            <span className="text-gray-500">المعجم المحلي فقط</span>
          )}
        </div>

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

          {activePane === "problems" ? (
            <ProblemsPane report={report} onOpenLog={() => setActivePane("compiler")} />
          ) : (
            <pre
              className="ide-scrollbar m-0 flex-1 overflow-auto whitespace-pre-wrap break-words p-4 font-code text-sm text-green-400"
              dir="auto"
            >
              {paneText}
            </pre>
          )}
          <div
            className="shrink-0 truncate border-t border-gray-800 bg-gray-950 px-4 py-1 text-[11px] text-gray-500"
            dir="auto"
            title={output}
          >
            {output}
          </div>
        </section>

        <footer className="flex h-7 shrink-0 items-center justify-between border-t border-gray-800 bg-gray-950 px-3 text-[11px] text-gray-500">
          <span
            dir="ltr"
            title="العمود منطقي حسب ترتيب العناقيد الكتابية في الملف، وليس إحداثيًا بصريًا داخل النص العربي"
          >
            Ln {cursor.line}, Col {cursor.column}
          </span>
          <span>{!currentFile ? "مثال غير مرتبط بملف" : isDirty ? "تعديلات غير محفوظة" : "تم الحفظ"}</span>
          <span dir="ltr">SHAHIN · UTF-8</span>
        </footer>
      </main>

      {isNewFileDialogOpen && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) setIsNewFileDialogOpen(false);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="new-file-dialog-title"
            className="w-full max-w-md rounded-lg border border-gray-700 bg-gray-900 p-5 shadow-2xl"
          >
            <h2 id="new-file-dialog-title" className="mb-4 text-base font-bold text-gray-100">
              إنشاء ملف جديد
            </h2>
            <label htmlFor="new-file-name" className="mb-2 block text-sm text-gray-300">
              اسم الملف
            </label>
            <input
              id="new-file-name"
              autoFocus
              dir="auto"
              value={newFileName}
              onChange={(event) => setNewFileName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void handleCreateFile();
                if (event.key === "Escape") setIsNewFileDialogOpen(false);
              }}
              placeholder="main.sha"
              className="w-full rounded border border-gray-700 bg-gray-950 px-3 py-2 text-sm text-gray-100 outline-none focus:border-blue-500"
            />
            <p className="mt-2 text-xs text-gray-500">
              يجب أن ينتهي الاسم بـ .sha أو .wtd
            </p>
            <div className="mt-5 flex justify-start gap-2">
              <button
                type="button"
                onClick={() => setIsNewFileDialogOpen(false)}
                className="rounded border border-gray-700 px-4 py-2 text-sm text-gray-300 hover:bg-gray-800"
              >
                إلغاء
              </button>
              <button
                type="button"
                onClick={() => void handleCreateFile()}
                disabled={isSaving || !newFileName.trim()}
                className="rounded bg-blue-700 px-4 py-2 text-sm text-white hover:bg-blue-600 disabled:opacity-40"
              >
                إنشاء
              </button>
            </div>
          </div>
        </div>
      )}

      {renamePrompt && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget) answerRename(null);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="rename-dialog-title"
            className="w-full max-w-md rounded-lg border border-gray-700 bg-gray-900 p-5 shadow-2xl"
          >
            <h2 id="rename-dialog-title" className="mb-4 text-base font-bold text-gray-100">
              إعادة تسمية «{renamePrompt.current}»
            </h2>
            <label htmlFor="rename-input" className="mb-2 block text-sm text-gray-300">
              الاسم الجديد
            </label>
            <input
              id="rename-input"
              autoFocus
              dir="ltr"
              value={renameValue}
              onChange={(event) => setRenameValue(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") answerRename(renameValue.trim() || null);
                if (event.key === "Escape") answerRename(null);
              }}
              className="w-full rounded border border-gray-700 bg-gray-950 px-3 py-2 text-left font-code text-sm text-gray-100 outline-none focus:border-blue-500"
            />
            <div className="mt-5 flex justify-start gap-2">
              <button
                type="button"
                onClick={() => answerRename(null)}
                className="rounded border border-gray-700 px-4 py-2 text-sm text-gray-300 hover:bg-gray-800"
              >
                إلغاء
              </button>
              <button
                type="button"
                onClick={() => answerRename(renameValue.trim() || null)}
                disabled={!renameValue.trim()}
                className="rounded bg-blue-700 px-4 py-2 text-sm text-white hover:bg-blue-600 disabled:opacity-40"
              >
                إعادة تسمية
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export default App;
