import type * as MonacoModule from "monaco-editor";

// Unicode letters/marks/numbers support Arabic, Latin, mixed-script names and
// Arabic diacritics without accidentally treating Arabic punctuation as part
// of an identifier (the broad U+0600-U+06FF block contains both).
const identifier = "[\\p{L}_]";
const identifierTail = "[\\p{L}\\p{M}\\p{N}_]*";
const identifierBoundary = "[\\p{L}\\p{M}\\p{N}_]";

const wholeWord = (word: string) =>
  new RegExp("(?<!" + identifierBoundary + ")(" + word + ")(?!" + identifierBoundary + ")", "u");

export function registerShahinLanguage(monaco: typeof MonacoModule) {
  const isRegistered = monaco.languages
    .getLanguages()
    .some((language) => language.id === "shahin");

  if (!isRegistered) {
    monaco.languages.register({ id: "shahin" });

    monaco.languages.setMonarchTokensProvider("shahin", {
      tokenizer: {
        root: [
          [/\/\/.*$/, "comment"],
          [/"([^"\\]|\\.)*"/, "string"],
          [/'([^'\\]|\\.)*'/, "string"],

          [wholeWord("دالة|الرئيسي|أرجع|متغير|ثابت|اذا|إلا|بينما|طالما|لكل|في|استورد|هيكل|نوع"), "keyword"],
          [wholeWord("عدد|نص|حرف|منطقي|مصفوفة|فارغ"), "type.identifier"],
          [wholeWord("اطبع|اطبع_رقم|اطبع_عدد|اطبع_نص|اقرأ|اقرأ_رقم"), "support.function"],
          [wholeWord("صحيح|خطا|لا_شيء"), "constant.language"],

          // Arabic, Latin, and mixed-script identifiers share one identifier grammar.
          [new RegExp(identifier + identifierTail + "(?=\\s*\\()", "u"), "entity.name.function"],
          [new RegExp(identifier + identifierTail, "u"), "identifier"],

          [/[0-9٠-٩۰-۹]+(?:[.٫][0-9٠-٩۰-۹]+)?/, "number"],
          [/[-+*/%=!<>|&^~]+/, "operator"],
          [/[[\]{}(),.;:،؛؟﴿﴾]/, "delimiter"],
        ],
      },
    });
  }

  // Reapply language rules after initialization and hot reload.
  // Monaco retains registered language IDs across React Fast Refresh.
  monaco.languages.setLanguageConfiguration("shahin", {
      comments: { lineComment: "//" },
      wordPattern: /[\p{L}\p{M}\p{N}_]+/gu,
      brackets: [["{", "}"], ["[", "]"], ["(", ")"]],
      autoClosingPairs: [
        { open: "{", close: "}" },
        { open: "[", close: "]" },
        { open: "(", close: ")" },
        { open: '"', close: '"' },
        { open: "'", close: "'" },
      ],
      surroundingPairs: [
        { open: "{", close: "}" },
        { open: "[", close: "]" },
        { open: "(", close: ")" },
        { open: '"', close: '"' },
        { open: "'", close: "'" },
      ],
      indentationRules: {
        increaseIndentPattern: /^.*\{\s*(?:\/\/.*)?$/,
        decreaseIndentPattern: /^\s*\}/,
      },
      onEnterRules: [
        {
          beforeText: /^.*\{\s*$/,
          afterText: /^\s*\}/,
          action: { indentAction: monaco.languages.IndentAction.IndentOutdent },
        },
        {
          beforeText: /^.*\{\s*$/,
          action: { indentAction: monaco.languages.IndentAction.Indent },
        },
        {
          beforeText: /^\s*\}/,
          action: { indentAction: monaco.languages.IndentAction.Outdent },
        },
      ],
    });

  if (!isRegistered) {
    monaco.languages.registerCompletionItemProvider("shahin", {
      provideCompletionItems: (model, position) => {
        const word = model.getWordUntilPosition(position);
        const range = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: word.startColumn,
          endColumn: word.endColumn,
        };

        const suggestions = [
          {
            label: "دالة",
            kind: monaco.languages.CompletionItemKind.Keyword,
            insertText: "دالة " + "$" + "{1:اسم_الدالة}" + "() {\n    " + "$" + "{2:// الكود هنا}" + "\n}",
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            documentation: "إنشاء دالة جديدة؛ اسم الدالة يمكن أن يكون عربيًا أو إنجليزيًا",
          },
          {
            label: "الرئيسي",
            kind: monaco.languages.CompletionItemKind.Snippet,
            insertText: "دالة الرئيسي() {\n    " + "$" + "{1}" + "\n    أرجع 0\n}",
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            documentation: "الدالة الرئيسية للبرنامج",
          },
          {
            label: "اطبع",
            kind: monaco.languages.CompletionItemKind.Function,
            insertText: 'اطبع("' + "$" + "{1}" + '")',
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            documentation: "طباعة نص",
          },
          {
            label: "اذا",
            kind: monaco.languages.CompletionItemKind.Keyword,
            insertText: "اذا (" + "$" + "{1:شرط}" + ") {\n    " + "$" + "{2}" + "\n}",
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            documentation: "جملة شرطية",
          },
          {
            label: "بينما",
            kind: monaco.languages.CompletionItemKind.Keyword,
            insertText: "بينما (" + "$" + "{1:شرط}" + ") {\n    " + "$" + "{2}" + "\n}",
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            documentation: "حلقة تكرار بينما",
          },
        ];

        return { suggestions: suggestions.map((item) => ({ ...item, range })) };
      },
    });
  }

  monaco.editor.defineTheme("shahin-dark", {
    base: "vs-dark",
    inherit: true,
    rules: [
      { token: "keyword", foreground: "c586c0", fontStyle: "bold" },
      { token: "type.identifier", foreground: "4ec9b0" },
      { token: "support.function", foreground: "dcdcaa" },
      { token: "entity.name.function", foreground: "dcdcaa" },
      { token: "identifier", foreground: "9cdcfe" },
      { token: "string", foreground: "ce9178" },
      { token: "number", foreground: "b5cea8" },
      { token: "comment", foreground: "6a9955", fontStyle: "italic" },
      { token: "operator", foreground: "d4d4d4" },
      { token: "delimiter", foreground: "d4d4d4" },
    ],
    colors: {
      "editor.background": "#0f172a",
      "editorLineNumber.foreground": "#64748b",
      "editorLineNumber.activeForeground": "#cbd5e1",
      "editorCursor.foreground": "#f8fafc",
      "editor.selectionBackground": "#264f78",
      "editor.inactiveSelectionBackground": "#334155",
    },
  });
}
