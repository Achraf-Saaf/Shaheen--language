import { useState, useEffect } from "react";
import Editor, { useMonaco } from "@monaco-editor/react";
import { registerShahinLanguage } from "./shahinSyntax";
import { Play, Folder, FileCode2, Terminal as TerminalIcon, Save, RefreshCw } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

function App() {
  const [code, setCode] = useState(`// برنامج الترحيب بلغة شاهين
دالة الرئيسي() {
    اطبع("مرحباً بك في بيئة تطوير شاهين!")
    أرجع 0
}`);
  const [output, setOutput] = useState("المخرجات ستظهر هنا...");
  const [files, setFiles] = useState<string[]>([]);
  const [currentFile, setCurrentFile] = useState<string>("الرئيسي.sha");
  const [isSaving, setIsSaving] = useState(false);
  const [isRunning, setIsRunning] = useState(false);
  
  const monaco = useMonaco();

  useEffect(() => {
    if (monaco) {
      registerShahinLanguage();
    }
  }, [monaco]);

  const fetchFiles = async () => {
    try {
      // Load files from the current directory (or a specific projects folder)
      const fileList = await invoke<string[]>("list_files", { dirPath: "." });
      setFiles(fileList);
    } catch (e) {
      console.error(e);
      setOutput(prev => prev + `\\nخطأ في قراءة الملفات: ${e}`);
    }
  };

  useEffect(() => {
    fetchFiles();
  }, []);

  const handleEditorChange = (value: string | undefined) => {
    if (value) setCode(value);
  };

  const handleSave = async () => {
    setIsSaving(true);
    try {
      await invoke("save_file", { path: currentFile, content: code });
      setOutput(prev => prev + `\\nتم حفظ الملف ${currentFile} بنجاح.`);
    } catch (e) {
      setOutput(prev => prev + `\\nفشل الحفظ: ${e}`);
    }
    setIsSaving(false);
  };

  const handleRun = async () => {
    setIsRunning(true);
    setOutput("جاري الترجمة والتشغيل...");
    
    // Auto-save before run
    await handleSave();
    
    try {
      const result = await invoke<string>("run_shahin_code", { filePath: currentFile });
      setOutput(result);
    } catch (e) {
      setOutput(`خطأ أثناء التنفيذ:\\n${e}`);
    }
    setIsRunning(false);
  };

  const handleFileSelect = async (fileName: string) => {
    setCurrentFile(fileName);
    try {
      const content = await invoke<string>("read_file", { path: fileName });
      setCode(content);
      setOutput(`تم فتح الملف ${fileName}`);
    } catch (e) {
      setOutput(`فشل فتح الملف: ${e}`);
    }
  };

  return (
    <div className="flex h-screen bg-gray-900 text-gray-300 font-arabic overflow-hidden">
      {/* Sidebar */}
      <div className="w-64 bg-gray-950 border-l border-gray-800 flex flex-col">
        <div className="p-4 border-b border-gray-800 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Folder className="w-5 h-5 text-blue-400" />
            <span className="font-bold text-gray-100">المشروع</span>
          </div>
          <button onClick={fetchFiles} className="hover:text-white transition-colors" title="تحديث">
            <RefreshCw className="w-4 h-4" />
          </button>
        </div>
        <div className="p-2 flex-1 overflow-y-auto">
          {files.map(file => (
            <div 
              key={file}
              onClick={() => handleFileSelect(file)}
              className={`flex items-center gap-2 p-2 hover:bg-gray-800 rounded cursor-pointer transition-colors ${currentFile === file ? 'bg-gray-800 text-white' : 'text-gray-400'}`}
            >
              <FileCode2 className="w-4 h-4 text-yellow-500" />
              <span className="text-sm font-code">{file}</span>
            </div>
          ))}
          {files.length === 0 && (
            <div className="text-xs text-gray-500 text-center mt-4">لا يوجد ملفات .sha في المجلد الحالي</div>
          )}
        </div>
      </div>

      {/* Main Content */}
      <div className="flex-1 flex flex-col">
        {/* Topbar */}
        <div className="h-12 bg-gray-900 border-b border-gray-800 flex items-center px-4 justify-between">
          <div className="flex items-center gap-4">
            <div className="flex items-center gap-2 text-gray-300">
              <FileCode2 className="w-4 h-4 text-yellow-500" />
              <span className="text-sm font-code">{currentFile}</span>
            </div>
            
            <button 
              onClick={handleSave}
              disabled={isSaving}
              className="flex items-center gap-1.5 text-gray-400 hover:text-white text-xs transition-colors"
            >
              <Save className="w-3.5 h-3.5" />
              <span>{isSaving ? "جاري الحفظ..." : "حفظ"}</span>
            </button>
          </div>
          
          <button 
            onClick={handleRun}
            disabled={isRunning}
            className={`flex items-center gap-2 px-4 py-1.5 rounded text-sm transition-colors ${isRunning ? 'bg-gray-700 text-gray-400 cursor-not-allowed' : 'bg-green-700 hover:bg-green-600 text-white'}`}
          >
            <Play className="w-4 h-4" />
            <span>{isRunning ? "قيد التشغيل..." : "تشغيل"}</span>
          </button>
        </div>

        {/* Editor */}
        <div className="flex-1 w-full" style={{ direction: 'ltr' }}>
          <Editor
            height="100%"
            defaultLanguage="shahin"
            theme="shahin-dark"
            value={code}
            onChange={handleEditorChange}
            options={{
              fontSize: 18,
              fontFamily: '"Fira Code", "JetBrains Mono", monospace, "Tajawal", "Cairo"',
              wordWrap: "on",
              minimap: { enabled: false },
              padding: { top: 16 },
              lineNumbersMinChars: 3,
            }}
          />
        </div>

        {/* Terminal/Output */}
        <div className="h-48 bg-black border-t border-gray-800 flex flex-col">
          <div className="px-4 py-2 bg-gray-950 border-b border-gray-800 flex items-center gap-2 text-sm text-gray-400">
            <TerminalIcon className="w-4 h-4" />
            <span>المخرجات</span>
          </div>
          <div className="p-4 flex-1 overflow-y-auto font-code text-green-400 whitespace-pre-wrap text-sm" style={{ direction: 'rtl' }}>
            {output}
          </div>
        </div>
      </div>
    </div>
  );
}

export default App;
