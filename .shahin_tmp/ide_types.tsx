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

const ARENA_TIMEOUT_MS = 195_000;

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

