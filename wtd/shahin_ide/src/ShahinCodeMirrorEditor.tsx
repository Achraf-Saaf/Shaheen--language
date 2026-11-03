import { useEffect, useRef } from "react";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { createShahinExtensions, logicalColumn } from "./shahinCodeMirror";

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
  const createStateRef = useRef<((doc: string) => EditorState) | null>(null);
  const initialValueRef = useRef(value);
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
          column: logicalColumn(line.text, position - line.from),
        });
      }
    });

    const createState = (doc: string) =>
      EditorState.create({
        doc,
        extensions: [...createShahinExtensions(), updateListener],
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

  return <div ref={hostRef} className="shahin-cm-editor h-full w-full" />;
}
