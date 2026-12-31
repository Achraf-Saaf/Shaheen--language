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
} from "lucide-react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import "./App.css";

const starterCode = `// برنامج الترحيب بلغة شاهين
دالة الرئيسي() {
    اطبع("مرحباً بك في بيئة تطوير شاهين!")
    أرجع 0
}`;

type FileNode = {
  name: string;
  path: string;
  isDirectory: boolean;
  children: FileNode[];
};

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
  const savedCode = useRef(starterCode);
  const codeRef = useRef(starterCode);
  const workspaceRef = useRef("");
  const workspaceEpoch = useRef(0);
  const fileReadSequence = useRef(0);
  const fileListSequence = useRef(0);

  useEffect(() => {
    codeRef.current = code;
  }, [code]);

  const fileTree = useMemo(() => buildFileTree(files), [files]);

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
        await fetchFiles(dirPath);
        if (requestEpoch !== workspaceEpoch.current) return;
        setOutput(`المشروع الحالي: ${dirPath}`);
      } catch (error) {
        if (requestEpoch !== workspaceEpoch.current) return;
        setOutput(`اختر مجلد مشروع للبدء.\n${String(error)}`);
      }
    };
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

  const handleRun = async () => {
    if (!workspaceDir || !currentFile) {
      setOutput("افتح ملف شاهين قبل تشغيله.");
      return;
    }

    setIsRunning(true);
    setOutput("جاري حفظ الملف ثم تشغيل المترجم...");
    try {
      const saved = await handleSave();
      if (!saved) return;

      setOutput("جاري الترجمة والتشغيل...");
      const result = await invoke<string>("run_shahin_code", {
        workspaceDir,
        filePath: currentFile,
      });
      setOutput(result || "اكتمل التشغيل دون مخرجات.");
    } catch (error) {
      setOutput(`خطأ أثناء التنفيذ:\n${String(error)}`);
    } finally {
      setIsRunning(false);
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
  }, [code, currentFile, workspaceDir, isSaving, isRunning]);

  const handleOpenProject = async () => {
    if (!isDesktopRuntime) {
      setOutput("فتح مجلد المشروع يتطلب تشغيل تطبيق Shahin IDE المكتبي عبر Tauri.");
      return;
    }
    if (isSaving) {
      setOutput("انتظر اكتمال الحفظ قبل تغيير المشروع.");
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
      await fetchFiles(selected);
    } catch (error) {
      setOutput(`تعذر فتح مجلد المشروع:\n${String(error)}`);
    }
  };

  const handleFileSelect = async (fileName: string) => {
    if (isSaving) {
      setOutput("انتظر اكتمال الحفظ قبل فتح ملف آخر.");
      return;
    }
    if (!workspaceDir || fileName === currentFile) return;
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
    } catch (error) {
      if (requestId !== fileReadSequence.current || selectedWorkspace !== workspaceRef.current) return;
      setOutput(`فشل فتح الملف:\n${String(error)}`);
    }
  };

  const handleNewFile = async () => {
    if (isSaving || !workspaceDir) return;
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
    if (isSaving || !workspaceDir) return;
    const fileName = newFileName.trim();
    if (!/^[^\\/:*?"<>|]+\.(sha|wtd)$/i.test(fileName)) {
      setOutput("اسم الملف غير صالح. استخدم اسمًا ينتهي بـ .sha أو .wtd دون مسارات.");
      return;
    }
    if (files.some((file) => file.toLocaleLowerCase() === fileName.toLocaleLowerCase())) {
      setOutput("يوجد ملف بهذا الاسم بالفعل.");
      return;
    }

    try {
      await invoke("save_file", { workspaceDir, path: fileName, content: "" });
      setFiles((current) => [...current, fileName].sort((a, b) => a.localeCompare(b)));
      setCurrentFile(fileName);
      savedCode.current = "";
      setCode("");
      setIsDirty(false);
      setCursor({ line: 1, column: 1 });
      setIsNewFileDialogOpen(false);
      setOutput(`تم إنشاء الملف: ${fileName}`);
    } catch (error) {
      setOutput(`تعذر إنشاء الملف:\n${String(error)}`);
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
          <div className="break-all font-code" dir="ltr">{workspaceDir || "لم يتم اختيار مشروع"}</div>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto border-t border-gray-800 p-2">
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
            }}
            onCursorChange={setCursor}
          />
        </div>

        <section className="flex h-48 shrink-0 flex-col border-t border-gray-800 bg-black">
          <div className="flex items-center gap-2 border-b border-gray-800 bg-gray-950 px-4 py-2 text-sm text-gray-400">
            <TerminalIcon className="h-4 w-4" />
            <span>المخرجات</span>
          </div>
          <pre className="m-0 flex-1 overflow-auto whitespace-pre-wrap break-words p-4 font-code text-sm text-green-400" dir="auto">
            {output}
          </pre>
        </section>

        <footer className="flex h-7 shrink-0 items-center justify-between border-t border-gray-800 bg-gray-950 px-3 text-[11px] text-gray-500">
          <span
            dir="ltr"
            title="العمود هنا منطقي حسب ترتيب المحارف في الملف، وليس إحداثيًّا بصريًّا داخل النص العربي"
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
    </div>
  );
}

export default App;
