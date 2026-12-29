import {
  StreamLanguage,
  syntaxHighlighting,
  HighlightStyle,
  indentOnInput,
  indentUnit,
  bracketMatching,
} from "@codemirror/language";
import type { StringStream } from "@codemirror/language";
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionKeymap,
  snippetCompletion,
} from "@codemirror/autocomplete";
import type { Completion, CompletionContext } from "@codemirror/autocomplete";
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
import type { DecorationSet, ViewUpdate } from "@codemirror/view";
import type { Text } from "@codemirror/state";
import { blockCommentStartStates, scanBidiLine } from "./bidiRanges.js";
import { BUILTINS, classifyWord, normalizeArabic } from "./shahinLexicon.js";
import {
  lspBindingFacet,
  lspCompletionSource,
  lspFindReferences,
  lspGotoDefinition,
  lspHoverSource,
  lspLintExtensions,
  lspRenameSymbol,
  type LspBinding,
  type LspBindingSource,
} from "./shahinLsp.ts";

// CodeMirror offsets are UTF-16; the status bar should count user-perceived
// characters (grapheme clusters), especially Arabic combining marks and emoji.
type GraphemeSegmenterLike = { segment(input: string): Iterable<unknown> };
const SegmenterConstructor = (Intl as unknown as {
  Segmenter?: new (locales?: string | string[], options?: { granularity: "grapheme" }) => GraphemeSegmenterLike;
}).Segmenter;
const graphemeSegmenter = SegmenterConstructor
  ? new SegmenterConstructor(undefined, { granularity: "grapheme" })
  : null;

export function logicalColumn(lineText: string, utf16Offset: number): number {
  const offset = Math.max(0, Math.min(utf16Offset, lineText.length));
  const prefix = lineText.slice(0, offset);
  return graphemeSegmenter
    ? Array.from(graphemeSegmenter.segment(prefix)).length + 1
    : Array.from(prefix).length + 1;
}

// ---------------------------------------------------------------------------
// Language (tokenizer). Mirrors the compiler lexer: // and /* */ comments,
// strings only with ", identifiers with Unicode letters/marks/digits.
// ---------------------------------------------------------------------------

type ShahinState = { indent: number; block: boolean };

function readBlockComment(stream: StringStream, state: ShahinState) {
  if (stream.match(/.*?\*\//u)) state.block = false;
  else stream.skipToEnd();
  return "comment";
}

const shahinLanguage = StreamLanguage.define<ShahinState>({
  startState: () => ({ indent: 0, block: false }),
  copyState: (state) => ({ indent: state.indent, block: state.block }),
  token(stream, state) {
    if (state.block) return readBlockComment(stream, state);
    if (stream.eatSpace()) return null;

    if (stream.match("/*")) {
      state.block = true;
      return readBlockComment(stream, state);
    }
    if (stream.match("//")) {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.match(/"(?:[^"\\]|\\.)*"?/u)) return "string";
    // The compiler rejects single quotes; flag them instead of faking a string.
    if (stream.eat("'")) return "invalid";

    if (stream.match(/[0-9\u0660-\u0669]+(?:[.\u066B][0-9\u0660-\u0669]+)?/u)) return "number";

    const word = stream.match(/[\p{L}_][\p{L}\p{M}\p{N}_]*/u) as RegExpMatchArray | null;
    if (word) {
      const kind = classifyWord(word[0]);
      if (kind) return kind;
      if (stream.match(/\s*\(/u, false)) return "function";
      return "identifier";
    }

    if (stream.match(/[-+*/%=!<>|&^~?]+/u)) return "operator";

    if (stream.eat("{")) {
      state.indent++;
      return "punctuation";
    }
    if (stream.eat("}")) {
      state.indent = Math.max(0, state.indent - 1);
      return "punctuation";
    }
    if (stream.match(/[()[\].,;:\u060C\u061B\u061F]/u)) return "punctuation";

    stream.next();
    return null;
  },
  indent(state, textAfter) {
    const closing = /^\s*\}/u.test(textAfter);
    return Math.max(0, state.indent - (closing ? 1 : 0)) * 4;
  },
  languageData: {
    commentTokens: { line: "//", block: { open: "/*", close: "*/" } },
    closeBrackets: { brackets: ["(", "[", "{", '"'] },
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
    invalid: tags.invalid,
  },
});

// ---------------------------------------------------------------------------
// Completion. Matching ignores hamza / taa marbuta / alef maksura differences,
// exactly like the compiler's identifier normalization.
// ---------------------------------------------------------------------------

const snippets = (items: Array<[string, string, string, string]>): Completion[] =>
  items.map(([label, template, type, detail]) => snippetCompletion(template, { label, type, detail }));

const plain = (labels: string[], type: string, detail: string): Completion[] =>
  labels.map((label) => ({ label, type, detail }));

const completionOptions: Completion[] = [
  ...snippets([
    ["دالة", "دالة ${1:اسم}(${2}) {\n    ${3}\n}", "keyword", "تعريف دالة"],
    ["الرئيسي", "الرئيسي() {\n    ${1}\n    ارجع 0\n}", "function", "الدالة الرئيسية"],
    ["متغير", "متغير ${1:اسم} = ${2}", "keyword", "تعريف متغير"],
    ["ثابت", "ثابت ${1:اسم} = ${2}", "keyword", "تعريف ثابت"],
    ["ارجع", "ارجع ${1}", "keyword", "إرجاع قيمة"],
    ["اذا", "اذا ${1:شرط} {\n    ${2}\n}", "keyword", "شرط"],
    ["والا", "والا {\n    ${1}\n}", "keyword", "الفرع البديل"],
    ["بينما", "بينما ${1:شرط} {\n    ${2}\n}", "keyword", "حلقة شرطية"],
    ["طالما", "طالما ${1:شرط} {\n    ${2}\n}", "keyword", "حلقة شرطية"],
    ["لكل", "لكل ${1:عنصر} في ${2:مجموعة} {\n    ${3}\n}", "keyword", "حلقة لكل"],
    ["كرر", "كرر ${1:العدد} {\n    ${2}\n}", "keyword", "حلقة تكرار"],
    ["هيكل", "هيكل ${1:اسم} {\n    ${2}\n}", "keyword", "تعريف هيكل"],
    ["طابق", "طابق ${1:القيمة} {\n    ${2}\n}", "keyword", "مطابقة الأنماط"],
    ["اطبع", 'اطبع("${1}")', "function", "طباعة"],
    ["استورد", 'استورد "${1}"', "keyword", "استيراد وحدة"],
  ]),
  ...plain(
    ["نوع", "صنف", "صفه", "تنفيذ", "اختر", "حالة", "افتراضي", "جرب", "التقط", "رم", "خارجي", "عام",
      "اكسر", "اكمل", "ليس", "و", "او", "من", "الي", "ك", "تزامني", "انتظر", "ادخل"],
    "keyword",
    "كلمة مفتاحية",
  ),
  ...plain(["صحيح", "خطا"], "constant", "قيمة منطقية"),
  ...plain(["عدد", "عدد32", "عدد64", "عشري", "منطقي", "نص", "حرف", "بايت", "فارغ", "مصفوفة"], "type", "نوع"),
  ...[...BUILTINS].map((label): Completion => ({ label, type: "function", detail: "دالة مدمجة" })),
];

const normalizedLabels = new Map(completionOptions.map((option) => [option, normalizeArabic(option.label)]));

function completeShahin(context: CompletionContext) {
  const word = context.matchBefore(/[\p{L}\p{M}\p{N}_]*/u);
  if (!word || (word.from === word.to && !context.explicit)) return null;
  const typed = normalizeArabic(word.text);
  const options = completionOptions.filter((option) => normalizedLabels.get(option)!.startsWith(typed));
  return options.length ? { from: word.from, options, filter: false } : null;
}

// ---------------------------------------------------------------------------
// Bidi. Base direction of every line is LTR; only real RTL spans are isolated.
// The same ranges feed both the DOM (isolate marks) and CodeMirror's own bidi
// engine (bidiIsolatedRanges), so cursor movement follows what is drawn.
// ---------------------------------------------------------------------------

const computeBlockStates = (doc: Text) => blockCommentStartStates(doc.iterLines());

const isolateDirection = { rtl: Direction.RTL, ltr: Direction.LTR, auto: null } as const;

const bidiIsolation = ViewPlugin.fromClass(
  class {
    blockStates: boolean[];
    decorations: DecorationSet = Decoration.none;

    constructor(view: EditorView) {
      this.blockStates = computeBlockStates(view.state.doc);
      this.rebuild(view);
    }

    update(update: ViewUpdate) {
      if (update.docChanged) this.blockStates = computeBlockStates(update.state.doc);
      if (update.docChanged || update.viewportChanged) this.rebuild(update.view);
    }

    private rebuild(view: EditorView) {
      const doc = view.state.doc;
      const marks = [];
      const visited = new Set<number>();

      for (const visible of view.visibleRanges) {
        const first = doc.lineAt(visible.from).number;
        const last = doc.lineAt(visible.to).number;
        for (let number = first; number <= last; number++) {
          if (visited.has(number)) continue;
          visited.add(number);
          const line = doc.line(number);
          const { ranges } = scanBidiLine(line.text, this.blockStates[number - 1] ?? false);
          for (const range of ranges) {
            marks.push(
              Decoration.mark({
                class: "cm-shahin-bidi",
                attributes: { dir: range.dir },
                bidiIsolate: isolateDirection[range.dir],
              }).range(line.from + range.from, line.from + range.to),
            );
          }
        }
      }
      this.decorations = Decoration.set(marks, true);
    }
  },
);

const isolateRanges = (view: EditorView) => view.plugin(bidiIsolation)?.decorations ?? Decoration.none;

// ---------------------------------------------------------------------------
// Look and feel
// ---------------------------------------------------------------------------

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
  { tag: tags.invalid, color: "#f87171", textDecoration: "underline wavy" },
]);

const codeFont = '"Cascadia Code", "JetBrains Mono", "Noto Sans Arabic", "Segoe UI", Tahoma, monospace';

const shahinTheme = EditorView.theme({
  "&": {
    height: "100%",
    direction: "ltr",
    color: "#cbd5e1",
    backgroundColor: "#0f172a",
    fontSize: "17px",
  },
  ".cm-scroller": {
    fontFamily: codeFont,
    lineHeight: "28px",
    overflow: "auto",
    direction: "ltr",
  },
  ".cm-content": {
    padding: "16px 0 12px",
    caretColor: "#f8fafc",
    direction: "ltr",
    // Letter spacing would break Arabic letter joining.
    letterSpacing: "normal",
  },
  ".cm-line": { padding: "0 8px" },
  ".cm-gutters": {
    backgroundColor: "#0f172a",
    color: "#64748b",
    border: "none",
    direction: "ltr",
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
  ".cm-shahin-bidi": { unicodeBidi: "isolate" },
}, { dark: true });

export function createShahinExtensions(
  options?: { lsp?: LspBinding | LspBindingSource },
) {
  const lspOption = options?.lsp;
  // The session arrives asynchronously; normalize to a lazy resolver so
  // extensions built at mount see the live binding once it exists.
  const getBinding: LspBindingSource | undefined =
    lspOption == null
      ? undefined
      : typeof lspOption === "function"
        ? lspOption
        : () => lspOption;
  // M3.2: while the LSP session is ready the server is the completion
  // authority; the local lexicon answers only when it is not (fallback).
  const gatedCompleteShahin = (context: CompletionContext) =>
    getBinding?.()?.session.status === "ready" ? null : completeShahin(context);
  return [
    shahinLanguage,
    syntaxHighlighting(shahinHighlight),
    shahinTheme,
    bidiIsolation,
    EditorView.outerDecorations.of(isolateRanges),
    EditorView.bidiIsolatedRanges.of(isolateRanges),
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
    ...(getBinding
      ? [
          lspBindingFacet.of(getBinding),
          ...lspLintExtensions(getBinding),
        ]
      : []),
    autocompletion({
      override: [
        ...(getBinding ? [lspCompletionSource(getBinding)] : []),
        gatedCompleteShahin,
      ],
      activateOnTyping: true,
    }),
    ...(getBinding ? [lspHoverSource(getBinding)] : []),
    keymap.of([
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...historyKeymap,
      ...completionKeymap,
      indentWithTab,
      // M3.4: navigation keys exist only when an LSP binding is wired;
      // the commands themselves re-check readiness per invocation.
      ...(getBinding
        ? [
            { key: "F12", run: lspGotoDefinition },
            { key: "Shift-F12", run: lspFindReferences },
            { key: "F2", run: lspRenameSymbol },
          ]
        : []),
    ]),
    EditorView.contentAttributes.of({
      spellcheck: "false",
      autocorrect: "off",
      autocapitalize: "off",
      "aria-label": "Shahin source editor",
    }),
  ];
}
