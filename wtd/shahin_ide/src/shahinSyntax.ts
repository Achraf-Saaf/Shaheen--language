import * as monaco from 'monaco-editor/esm/vs/editor/editor.api';

export function registerShahinLanguage() {
  monaco.languages.register({ id: 'shahin' });

  monaco.languages.setMonarchTokensProvider('shahin', {
    tokenizer: {
      root: [
        // Keywords
        [/\\b(دالة|الرئيسي|أرجع|متغير|ثابت|اذا|إلا|بينما|طالما|لكل|في|استورد|هيكل|نوع)\\b/, 'keyword'],
        
        // Types
        [/\\b(عدد|نص|حرف|منطقي|مصفوفة|فارغ)\\b/, 'type.identifier'],
        
        // Built-in Functions
        [/\\b(اطبع|اطبع_رقم|اطبع_عدد|اطبع_نص|اقرأ|اقرأ_رقم)\\b/, 'support.function'],
        
        // Booleans
        [/\\b(صحيح|خطا|لا_شيء)\\b/, 'constant.language'],

        // Strings
        [/"([^"\\\\]|\\\\.)*"/, 'string'],
        [/'([^'\\\\]|\\\\.)*'/, 'string'],

        // Numbers
        [/\\b\\d+\\b/, 'number'],
        
        // Comments
        [/\\/\\/.*/, 'comment'],
        
        // Operators
        [/[\\+\\-\\*\\/=%!<>]+/, 'operator'],
      ]
    }
  });

  // Language Configuration (Brackets, etc.)
  monaco.languages.setLanguageConfiguration('shahin', {
    comments: {
      lineComment: '//',
    },
    brackets: [
      ['{', '}'],
      ['[', ']'],
      ['(', ')']
    ],
    autoClosingPairs: [
      { open: '{', close: '}' },
      { open: '[', close: ']' },
      { open: '(', close: ')' },
      { open: '"', close: '"' },
      { open: "'", close: "'" },
    ]
  });

  // Define a custom theme to make Arabic keywords look distinct
  monaco.editor.defineTheme('shahin-dark', {
    base: 'vs-dark',
    inherit: true,
    rules: [
      { token: 'keyword', foreground: 'c586c0', fontStyle: 'bold' },
      { token: 'type.identifier', foreground: '4ec9b0' },
      { token: 'support.function', foreground: 'dcdcaa' },
      { token: 'string', foreground: 'ce9178' },
      { token: 'number', foreground: 'b5cea8' },
      { token: 'comment', foreground: '6a9955', fontStyle: 'italic' },
      { token: 'operator', foreground: 'd4d4d4' }
    ],
    colors: {
      'editor.background': '#0f172a', // Tailwind gray-900
    }
  });

  // Register snippets and auto-complete
  monaco.languages.registerCompletionItemProvider('shahin', {
    provideCompletionItems: (model, position) => {
      const suggestions = [
        {
          label: 'دالة',
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: 'دالة ${1:اسم_الدالة}() {\\n    ${2:// الكود هنا}\\n}',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          documentation: 'إنشاء دالة جديدة'
        },
        {
          label: 'الرئيسي',
          kind: monaco.languages.CompletionItemKind.Snippet,
          insertText: 'دالة الرئيسي() {\\n    ${1}\\n    أرجع 0\\n}',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          documentation: 'الدالة الرئيسية للبرنامج'
        },
        {
          label: 'اطبع',
          kind: monaco.languages.CompletionItemKind.Function,
          insertText: 'اطبع("${1}")',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          documentation: 'طباعة نص'
        },
        {
          label: 'اذا',
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: 'اذا (${1:شرط}) {\\n    ${2}\\n}',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          documentation: 'جملة شرطية'
        },
        {
          label: 'بينما',
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: 'بينما (${1:شرط}) {\\n    ${2}\\n}',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          documentation: 'حلقة تكرار بينما'
        }
      ];
      return { suggestions: suggestions };
    }
  });
}
