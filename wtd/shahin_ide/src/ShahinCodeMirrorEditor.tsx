import { useEffect, useRef } from "react";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { createShahinExtensions, logicalColumn } from "./shahinCodeMirror";
import { refreshLspLint, type LspBinding, type LspBindingSource } from "./shahinLsp.ts";
import type { LspSession } from "./lspSession";

type CursorPosition = {
  line: number;
  column: number;
};

type ShahinCodeMirrorEditorProps = {
  value: string;
  onChange: (value: string) => void;
  onCursorChange: (cursor: CursorPosition) => void;
  /** P4/S4: optional live LSP binding (session + uri resolver), or a
   *  lazy resolver for it — the session arrives after mount. */
  lsp?: LspBinding | LspBindingSource;
  /** The live session object once created; drives the diagnostics
   *  repaint subscription. */
  lspSession?: LspSession | null;
  /** Cross-file navigation target: select `line`/`character` (1-based
   *  line, UTF-16 char offset) whenever `nonce` changes. */
  jumpRequest?: { line: number; character: number; nonce: number } | null;
};

export function ShahinCodeMirrorEditor({
  value,
  onChange,
  onCursorChange,
  lsp,
  lspSession,
  jumpRequest,
}: ShahinCodeMirrorEditorProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const createStateRef = useRef<((doc: string) => EditorState) | null>(null);
  const initialValueRef = useRef(value);
  const onChangeRef = useRef(onChange);
  const onCursorChangeRef = useRef(onCursorChange);
  const lspRef = useRef(lsp);

  onChangeRef.current = onChange;
  onCursorChangeRef.current = onCursorChange;
  lspRef.current = lsp;

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    const updateListener = EditorView.updateListener.of((update) => {
      if (update.docChanged) {
        onChangeRef.current(update.state.doc.toString());
      }
      if (update.docChanged || update.selectionSet) {
        const position = update.state.selection.main.head;
        const line = update.state.doc.lineAt(position);
        onCursorChangeRef.current({
          line: line.number,
          column: logicalColumn(line.text, position - line.from),
        });
      }
    });

    const createState = (doc: string) =>
      EditorState.create({
        doc,
        extensions: [...createShahinExtensions({ lsp: lspRef.current }), updateListener],
      });
    createStateRef.current = createState;

    const view = new EditorView({ state: createState(initialValueRef.current), parent: host });
    viewRef.current = view;

    const line = view.state.doc.lineAt(view.state.selection.main.head);
    onCursorChangeRef.current({
      line: line.number,
      column: logicalColumn(line.text, view.state.selection.main.head - line.from),
    });

    return () => {
      view.destroy();
      viewRef.current = null;
      createStateRef.current = null;
    };
  }, []);

  // New publishDiagnostics must repaint the gutter without an edit.
  // Runs when the session object appears (created asynchronously).
  useEffect(() => {
    const view = viewRef.current;
    if (!view || !lspSession) return;
    return lspSession.onDiagnostics(() => refreshLspLint(view));
  }, [lspSession]);

  useEffect(() => {
    const view = viewRef.current;
    const createState = createStateRef.current;
    if (!view || !createState || view.state.doc.toString() === value) return;

    // The text was replaced from outside (another file was opened). A fresh
    // state drops the undo history, so Ctrl+Z can never replay edits from the
    // previous file onto this one, and it resets selection and scroll.
    view.setState(createState(value));
    view.scrollDOM.scrollTop = 0;
    view.scrollDOM.scrollLeft = 0;
    onCursorChangeRef.current({ line: 1, column: 1 });
  }, [value]);

  // Cross-file go-to-definition / outline click: select the target
  // position. Runs after the value-sync effect so it lands on the
  // freshly created state when a file switch and a jump coincide.
  const jumpNonce = jumpRequest?.nonce ?? 0;
  useEffect(() => {
    const req = jumpRequest;
    const view = viewRef.current;
    if (!req || req.nonce !== jumpNonce || !view) return;
    const line = view.state.doc.line(Math.min(Math.max(req.line, 1), view.state.doc.lines));
    const pos = Math.min(line.from + Math.max(req.character, 0), line.to);
    view.dispatch({ selection: { anchor: pos }, scrollIntoView: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [jumpNonce]);

  return <div ref={hostRef} className="shahin-cm-editor h-full w-full" />;
}
