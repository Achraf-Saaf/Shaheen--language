// P4/S4 — M3 part 1: framework-free LSP session controller.
//
// Frozen contract: docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md §1.1.
// `invoke`/`listen` are injected so the whole controller is node-testable
// without a Tauri runtime; the app passes @tauri-apps/api bindings.

export type LspStatus = "stopped" | "starting" | "ready" | "degraded";

export type InvokeFn = (command: string, args?: Record<string, unknown>) => Promise<unknown>;
export type ListenFn = (
  event: string,
  handler: (payload: unknown) => void,
) => Promise<() => void> | (() => void);

export type LspDiagnostic = {
  range: { start: { line: number; character: number }; end: { line: number; character: number } };
  severity?: number;
  code?: string | number;
  source?: string;
  message: string;
};

export type PublishDiagnosticsParams = {
  uri: string;
  diagnostics: LspDiagnostic[];
};

export type StatusEvent = { state: LspStatus; latency_ms?: number };

export type LspSessionOptions = {
  invoke: InvokeFn;
  listen: ListenFn;
  /** Static dir or lazy resolver — the app resolves the live workspace. */
  workspaceDir: string | (() => string);
  debounceMs?: number;
  /** Max retained log lines (default 200). */
  logLimit?: number;
};

export type LspSession = {
  readonly status: LspStatus;
  readonly lastLatencyMs: number;
  readonly log: readonly string[];
  start(): Promise<unknown>;
  stop(): Promise<void>;
  refreshStatus(): Promise<LspStatus>;
  openDocument(path: string, text: string): Promise<void>;
  /** Debounced — rapid calls coalesce; only the latest text is sent. */
  changeDocument(path: string, text: string): void;
  /** Flush any pending debounced change immediately (e.g. before save). */
  flushChanges(): void;
  closeDocument(path: string): Promise<void>;
  diagnosticsFor(uri: string): readonly LspDiagnostic[];
  /** uri → diagnostics map snapshot for tests/debugging. */
  allDiagnostics(): ReadonlyMap<string, readonly LspDiagnostic[]>;
  /** Fires after each publishDiagnostics store update; returns unsubscribe. */
  onDiagnostics(cb: (uri: string) => void): () => void;
  /** Fires after every status transition; returns unsubscribe. */
  onStatus(cb: (ev: StatusEvent) => void): () => void;
  /** Resolves once the session reports ready; used to gate document
   *  notifications so didOpen cannot race initialize. */
  whenReady(): Promise<void>;
  request<T = unknown>(command: string, args?: Record<string, unknown>): Promise<T>;
  dispose(): void;
};

const DEFAULT_DEBOUNCE_MS = 300;
const DEFAULT_LOG_LIMIT = 200;

export function createLspSession(options: LspSessionOptions): LspSession {
  const { invoke, listen, workspaceDir } = options;
  const debounceMs = options.debounceMs ?? DEFAULT_DEBOUNCE_MS;
  const logLimit = options.logLimit ?? DEFAULT_LOG_LIMIT;

  let status: LspStatus = "stopped";
  let lastLatencyMs = 0;
  const diagnostics = new Map<string, readonly LspDiagnostic[]>();
  const logLines: string[] = [];
  const pendingChanges = new Map<string, { text: string; timer: ReturnType<typeof setTimeout> }>();
  /** Per-URI chain of document notifications (didOpen/didChange/didClose).
   *  `request` awaits the chain for its `args.uri` so a doc-scoped
   *  request can never reach the sidecar ahead of the document ops
   *  already enqueued for that URI (P4/S6B — the in-memory server
   *  rejects documentSymbol on a not-yet-opened document). */
  const docOps = new Map<string, Promise<void>>();
  const diagnosticsListeners = new Set<(uri: string) => void>();
  const statusListeners = new Set<(ev: StatusEvent) => void>();
  let readyWaiters: Array<() => void> = [];
  let disposed = false;
  const unlisten: Array<() => void> = [];

  function emitStatus(ev: StatusEvent) {
    for (const cb of statusListeners) {
      try {
        cb(ev);
      } catch {
        /* listener errors must not break the session */
      }
    }
  }

  function notifyReady() {
    if (status !== "ready") return;
    const waiters = readyWaiters;
    readyWaiters = [];
    for (const w of waiters) w();
  }

  function resolveWorkspaceDir(): string {
    return typeof workspaceDir === "function" ? workspaceDir() : workspaceDir;
  }

  /** Bounded readiness wait — document notifications must never hang
   *  forever when the sidecar is absent (they then fail loudly instead). */
  function awaitReady(): Promise<void> {
    if (status === "ready") return Promise.resolve();
    return Promise.race([
      new Promise<void>((res) => readyWaiters.push(res)),
      new Promise<void>((res) => setTimeout(res, 15000)),
    ]);
  }

  function pushLog(line: string) {
    logLines.push(line);
    if (logLines.length > logLimit) logLines.splice(0, logLines.length - logLimit);
  }

  async function bind() {
    const offDiag = await listen("lsp://diagnostics", (payload) => {
      const params = payload as PublishDiagnosticsParams;
      if (!params || typeof params.uri !== "string") return;
      diagnostics.set(params.uri, params.diagnostics ?? []);
      for (const cb of diagnosticsListeners) {
        try {
          cb(params.uri);
        } catch {
          /* listener errors must not break the session */
        }
      }
    });
    unlisten.push(typeof offDiag === "function" ? offDiag : () => {});

    const offStatus = await listen("lsp://status", (payload) => {
      const ev = payload as StatusEvent;
      if (!ev || typeof ev.state !== "string") return;
      status = ev.state as LspStatus;
      if (typeof ev.latency_ms === "number") lastLatencyMs = ev.latency_ms;
      pushLog(`lsp status: ${status}`);
      emitStatus({ state: status, latency_ms: lastLatencyMs });
      notifyReady();
    });
    unlisten.push(typeof offStatus === "function" ? offStatus : () => {});

    const offLog = await listen("lsp://log", (payload) => {
      const p = payload as { line?: string };
      if (p && typeof p.line === "string") pushLog(p.line);
    });
    unlisten.push(typeof offLog === "function" ? offLog : () => {});
  }

  // Bind eagerly but do not block construction; tests may call bind via
  // start(). Listeners are best-effort: a missing event bus must not
  // crash the editor.
  const bound = bind().catch((e) => {
    pushLog(`lsp listener bind failed: ${String(e)}`);
  });

  function requireReady(): void {
    if (status !== "ready") {
      throw new Error(`lsp session is ${status} — analysis unavailable`);
    }
  }

  /** Serialize document notifications per URI; a failed op must not
   *  block the ops queued behind it. */
  function enqueueDocOp(uri: string, op: () => Promise<unknown>): Promise<void> {
    const prev = docOps.get(uri) ?? Promise.resolve();
    const next = prev.catch(() => {}).then(op).then(() => undefined);
    const tracked = next.catch(() => {});
    docOps.set(uri, tracked);
    void tracked.finally(() => {
      if (docOps.get(uri) === tracked) docOps.delete(uri);
    });
    return next;
  }

  return {
    get status() {
      return status;
    },
    get lastLatencyMs() {
      return lastLatencyMs;
    },
    get log() {
      return logLines;
    },

    async start() {
      await bound;
      const result = await invoke("lsp_start", { workspaceDir: resolveWorkspaceDir() });
      const r = result as { state?: string; latency_ms?: number } | null;
      if (r && typeof r.state === "string") {
        status = r.state as LspStatus;
        emitStatus({ state: status, latency_ms: lastLatencyMs });
        notifyReady();
      }
      return result;
    },

    async stop() {
      for (const pending of pendingChanges.values()) clearTimeout(pending.timer);
      pendingChanges.clear();
      await invoke("lsp_stop");
      status = "stopped";
      emitStatus({ state: status, latency_ms: lastLatencyMs });
    },

    async refreshStatus() {
      await bound;
      const result = (await invoke("lsp_status")) as StatusEvent | null;
      if (result && typeof result.state === "string") {
        status = result.state as LspStatus;
        if (typeof result.latency_ms === "number") lastLatencyMs = result.latency_ms;
        emitStatus({ state: status, latency_ms: lastLatencyMs });
      }
      return status;
    },

    openDocument(path: string, text: string) {
      return enqueueDocOp(path, async () => {
        await bound;
        await awaitReady();
        await invoke("lsp_did_open", { uri: path, text });
      });
    },

    changeDocument(path: string, text: string) {
      const existing = pendingChanges.get(path);
      if (existing) clearTimeout(existing.timer);
      const timer = setTimeout(() => {
        pendingChanges.delete(path);
        if (disposed) return;
        void enqueueDocOp(path, async () => {
          await awaitReady();
          await invoke("lsp_did_change", { uri: path, text });
        }).catch((e) => {
          pushLog(`lsp_did_change failed: ${String(e)}`);
        });
      }, debounceMs);
      pendingChanges.set(path, { text, timer });
    },

    flushChanges() {
      for (const [path, pending] of pendingChanges) {
        clearTimeout(pending.timer);
        pendingChanges.delete(path);
        if (disposed) return;
        void enqueueDocOp(path, async () => {
          await awaitReady();
          await invoke("lsp_did_change", { uri: path, text: pending.text });
        }).catch((e) => {
          pushLog(`lsp_did_change failed: ${String(e)}`);
        });
      }
    },

    closeDocument(path: string) {
      const pending = pendingChanges.get(path);
      if (pending) {
        clearTimeout(pending.timer);
        pendingChanges.delete(path);
      }
      return enqueueDocOp(path, async () => {
        await bound;
        await awaitReady();
        await invoke("lsp_did_close", { uri: path });
      });
    },

    diagnosticsFor(uri: string): readonly LspDiagnostic[] {
      return diagnostics.get(uri) ?? [];
    },

    allDiagnostics() {
      return diagnostics;
    },

    onDiagnostics(cb: (uri: string) => void) {
      diagnosticsListeners.add(cb);
      return () => diagnosticsListeners.delete(cb);
    },

    onStatus(cb: (ev: StatusEvent) => void) {
      statusListeners.add(cb);
      return () => statusListeners.delete(cb);
    },

    whenReady() {
      return awaitReady();
    },

    async request<T = unknown>(command: string, args?: Record<string, unknown>): Promise<T> {
      await bound;
      requireReady();
      const uri = args && typeof args.uri === "string" ? args.uri : undefined;
      const pending = uri ? docOps.get(uri) : undefined;
      if (pending) await pending;
      return (await invoke(command, args)) as T;
    },

    dispose() {
      disposed = true;
      for (const pending of pendingChanges.values()) clearTimeout(pending.timer);
      pendingChanges.clear();
      for (const off of unlisten) {
        try {
          off();
        } catch {
          /* best-effort */
        }
      }
      unlisten.length = 0;
    },
  };
}
