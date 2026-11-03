import {
  StreamLanguage,
  syntaxHighlighting,
  HighlightStyle,
  indentOnInput,
  indentUnit,
  bracketMatching,
} from "@codemirror/language";
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionKeymap,
} from "@codemirror/autocomplete";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from "@codemirror/commands";
import { tags } from "@lezer/highlight";
import {
  Decoration,
  Direction,
  EditorView,
  ViewPlugin,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  drawSelection,
} from "@codemirror/view";
import type { ViewUpdate } from "@codemirror/view";
import type { CompletionContext } from "@codemirror/autocomplete";
import { lineStartsRtl } from "./rtlDirection.js";

const shahinLanguage = StreamLanguage.define({
  startState: () => ({ indent: 0 }),
  copyState: (state) => ({ indent: state.indent }),
  token(stream, state) {
    if (stream.eatSpace()) return null;
    if (stream.match(/\/\/.*/u)) return "comment";
    if (stream.match(/"(?:[^"\\]|\\.)*"/u)) return "string";
    if (stream.match(/'(?:[^'\\]|\\.)*'/u)) return "string";

    if (stream.match(/(?:دالة|الرئيسي|أرجع|متغير|ثابت|اذا|إلا|بينما|طالما|لكل|في|استورد|هيكل|نوع)(?![\p{L}\p{M}\p{N}_])/u)) {
      return "keyword";
    }
    if (stream.match(/(?:عدد|نص|حرف|منطقي|مصفوفة|فارغ)(?![\p{L}\p{M}\p{N}_])/u)) {
      return "typeName";
    }
    if (stream.match(/(?:اطبع_رقم|اطبع_عدد|اطبع_نص|اطبع|اقرأ_رقم|اقرأ)(?![\p{L}\p{M}\p{N}_])/u)) {
      return "builtin";
    }
    if (stream.match(/(?:صحيح|خطا|لا_شيء)(?![\p{L}\p{M}\p{N}_])/u)) {
      return "constant";
    }
    if (stream.match(/[\p{L}_][\p{L}\p{M}\p{N}_]*(?=\s*\()/u)) {
      return "function";
    }
    if (stream.match(/[0-9٠-٩۰-۹]+(?:[.٫][0-9٠-٩۰-۹]+)?/u)) return "number";
    if (stream.match(/[-+*/%=!<>|&^~]+/u)) return "operator";

    if (stream.eat("{")) {
      state.indent++;
      return "punctuation";
    }
    if (stream.eat("}")) {
      state.indent = Math.max(0, state.indent - 1);
      return "punctuation";
    }
    if (stream.match(/[()[\]{}.,;:،؛؟]/u)) return "punctuation";
    if (stream.match(/[\p{L}_][\p{L}\p{M}\p{N}_]*/u)) return "identifier";

    stream.next();
    return null;
  },
  indent(state, textAfter) {
    const closing = /^\s*\}/u.test(textAfter);
    return Math.max(0, state.indent - (closing ? 1 : 0)) * 4;
  },
  languageData: {
    commentTokens: { line: "//" },
    closeBrackets: { brackets: ["(", "[", "{", '"', "'"] },
  },
  tokenTable: {
    keyword: tags.keyword,
    typeName: tags.typeName,
    builtin: tags.function(tags.variableName),
    function: tags.function(tags.variableName),
    constant: tags.bool,
    identifier: tags.variableName,
    string: tags.string,
    number: tags.number,
    comment: tags.comment,
    operator: tags.operator,
    punctuation: tags.punctuation,
  },
});

const completionOptions = [
  { label: "دالة", type: "keyword", detail: "تعريف دالة" },
  { label: "الرئيسي", type: "function", detail: "الدالة الرئيسية", apply: "الرئيسي() {\n    \n    أرجع 0\n}" },
  { label: "متغير", type: "keyword", detail: "تعريف متغير" },
  { label: "ثابت", type: "keyword", detail: "تعريف ثابت" },
  { label: "أرجع", type: "keyword", detail: "إرجاع قيمة" },
  { label: "اذا", type: "keyword", detail: "شرط" },
  { label: "بينما", type: "keyword", detail: "حلقة تكرار" },
  { label: "اطبع", type: "function", detail: "طباعة نص", apply: 'اطبع("")' },
  { label: "عدد", type: "type", detail: "نوع عددي" },
  { label: "نص", type: "type", detail: "نوع نصي" },
];

function completeShahin(context: CompletionContext) {
  const word = context.matchBefore(/[\p{L}\p{M}\p{N}_]*/u);
  if (!word || (word.from === word.to && !context.explicit)) return null;
  return { from: word.from, options: completionOptions };
}

const bidiTokenPattern = /\/\/.*|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[0-9٠-٩۰-۹]+|[\p{L}\p{M}_][\p{L}\p{M}\p{N}_]*|[^\s]/gu;

const bidiDecorations = ViewPlugin.fromClass(class {
  lineDecorations = Decoration.none;
  isolateDecorations = Decoration.none;

  constructor(view: EditorView) {
    this.rebuild(view);
  }

  update(update: ViewUpdate) {
    if (update.docChanged || update.viewportChanged) {
      this.rebuild(update.view);
    }
  }

  private rebuild(view: EditorView) {
    const lineRanges = [];
    const isolateRanges = [];
    const visitedLines = new Set<number>();
    const doc = view.state.doc;

    for (const visible of view.visibleRanges) {
      const firstLine = doc.lineAt(visible.from).number;
      const lastLine = doc.lineAt(visible.to).number;

      for (let lineNumber = firstLine; lineNumber <= lastLine; lineNumber++) {
        if (visitedLines.has(lineNumber)) continue;
        visitedLines.add(lineNumber);

        const line = doc.line(lineNumber);
        const rtl = lineStartsRtl(line.text);
        const lineDirection = rtl ? "rtl" : "ltr";
        lineRanges.push(
          Decoration.line({
            attributes: { dir: lineDirection, style: "direction:" + lineDirection },
          }).range(line.from),
        );

        for (const match of line.text.matchAll(bidiTokenPattern)) {
          const token = match[0];
          const isAuto = token.startsWith("//") || token.startsWith('"') || token.startsWith("'");
          const isWord = /^[\p{L}\p{M}_]/u.test(token);
          const direction = isAuto
            ? null
            : isWord && lineStartsRtl(token)
              ? Direction.RTL
              : Direction.LTR;
          const dir = direction === null ? "auto" : direction === Direction.RTL ? "rtl" : "ltr";
          const style = direction === null
            ? "unicode-bidi:isolate"
            : "unicode-bidi:isolate;direction:" + dir;
          isolateRanges.push(
            Decoration.mark({
              class: "cm-shahin-bidi-isolate",
              attributes: { dir, style },
              bidiIsolate: direction,
            }).range(line.from + match.index, line.from + match.index + token.length),
          );
        }
      }
    }

    this.lineDecorations = Decoration.set(lineRanges, true);
    this.isolateDecorations = Decoration.set(isolateRanges, true);
  }
});

const shahinHighlight = HighlightStyle.define([
  { tag: tags.keyword, color: "#c586c0", fontWeight: "bold" },
  { tag: tags.typeName, color: "#4ec9b0" },
  { tag: tags.function(tags.variableName), color: "#dcdcaa" },
  { tag: tags.variableName, color: "#9cdcfe" },
  { tag: tags.string, color: "#ce9178" },
  { tag: tags.number, color: "#b5cea8" },
  { tag: tags.bool, color: "#569cd6" },
  { tag: tags.comment, color: "#6a9955", fontStyle: "italic" },
  { tag: tags.operator, color: "#d4d4d4" },
  { tag: tags.punctuation, color: "#d4d4d4" },
]);

const shahinTheme = EditorView.theme({
  "&": {
    height: "100%",
    color: "#cbd5e1",
    backgroundColor: "#0f172a",
    fontSize: "17px",
  },
  ".cm-scroller": {
    fontFamily: '"Cascadia Code", "JetBrains Mono", "Noto Sans Arabic", "Segoe UI", monospace',
    lineHeight: "28px",
    overflow: "auto",
  },
  ".cm-content": {
    padding: "16px 0 12px",
    caretColor: "#f8fafc",
    whiteSpace: "pre",
  },
  ".cm-line": { padding: "0 8px" },
  ".cm-gutters": {
    backgroundColor: "#0f172a",
    color: "#64748b",
    border: "none",
  },
  ".cm-activeLine": { backgroundColor: "#172338" },
  ".cm-activeLineGutter": { backgroundColor: "#172338" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "#f8fafc" },
  ".cm-selectionBackground, ::selection": { backgroundColor: "#264f78" },
  ".cm-matchingBracket": {
    backgroundColor: "#334155",
    outline: "1px solid #64748b",
  },
  ".cm-tooltip": {
    backgroundColor: "#111827",
    border: "1px solid #334155",
    color: "#e5e7eb",
  },
  ".cm-tooltip-autocomplete > ul > li[aria-selected]": {
    backgroundColor: "#1d4ed8",
  },
  ".cm-shahin-bidi-isolate": { unicodeBidi: "isolate" },
}, { dark: true });

export function createShahinExtensions() {
  return [
    shahinLanguage,
    syntaxHighlighting(shahinHighlight),
    shahinTheme,
    bidiDecorations,
    EditorView.perLineTextDirection.of(true),
    EditorView.decorations.of((view) => view.plugin(bidiDecorations)?.lineDecorations ?? Decoration.none),
    EditorView.outerDecorations.of((view) => view.plugin(bidiDecorations)?.isolateDecorations ?? Decoration.none),
    EditorView.bidiIsolatedRanges.of((view) => view.plugin(bidiDecorations)?.isolateDecorations ?? Decoration.none),
    lineNumbers(),
    highlightActiveLineGutter(),
    highlightActiveLine(),
    drawSelection(),
    history(),
    bracketMatching(),
    closeBrackets(),
    indentOnInput(),
    indentUnit.of("    "),
    EditorView.lineWrapping,
    autocompletion({ override: [completeShahin], activateOnTyping: true }),
    keymap.of([
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...historyKeymap,
      ...completionKeymap,
      indentWithTab,
    ]),
    EditorView.contentAttributes.of({
      spellcheck: "false",
      autocorrect: "off",
      autocapitalize: "off",
      "aria-label": "Shahin source editor",
    }),
  ];
}
