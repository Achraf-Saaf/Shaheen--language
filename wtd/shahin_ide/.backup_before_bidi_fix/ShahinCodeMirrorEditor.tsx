import { useEffect, useRef } from "react";
import { EditorState, EditorSelection, Transaction } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { createShahinExtensions } from "./shahinCodeMirror";

type CursorPosition = {
  line: number;
  column: number;
};

type ShahinCodeMirrorEditorProps = {
  value: string;
  onChange: (value: string) => void;
  onCursorChange: (cursor: CursorPosition) => void;
};

export function ShahinCodeMirrorEditor({
  value,
  onChange,
  onCursorChange,
}: ShahinCodeMirrorEditorProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  const onCursorChangeRef = useRef(onCursorChange);

  onChangeRef.current = onChange;
  onCursorChangeRef.current = onCursorChange;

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
          column: position - line.from + 1,
        });
      }
    });

    const state = EditorState.create({
      doc: value,
      extensions: [...createShahinExtensions(), updateListener],
    });
    const view = new EditorView({ state, parent: host });
    viewRef.current = view;

    const line = view.state.doc.lineAt(view.state.selection.main.head);
    onCursorChangeRef.current({
      line: line.number,
      column: view.state.selection.main.head - line.from + 1,
    });

    return () => {
      view.destroy();
      viewRef.current = null;
    };
  }, []);

  useEffect(() => {
    const view = viewRef.current;
    if (!view || view.state.doc.toString() === value) return;

    view.dispatch({
      changes: {
        from: 0,
        to: view.state.doc.length,
        insert: value,
      },
      selection: EditorSelection.cursor(0),
      annotations: Transaction.addToHistory.of(false),
    });
  }, [value]);

  return <div ref={hostRef} className="shahin-cm-editor h-full w-full" />;
}
