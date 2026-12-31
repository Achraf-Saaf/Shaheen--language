// Types for the lexicon barrel. The word tables themselves live in
// `shahinLexicon.generated.js`, which `scripts/gen-lexicon.mjs` writes from the
// compiler's own authority; `npm run test:lexicon` fails when it goes stale.
export function normalizeArabic(text: string): string;
export const LEXICON_COUNTS: {
  readonly keywords: number;
  readonly types: number;
  readonly constants: number;
  readonly builtins: number;
  readonly lexerKeywords: number;
  readonly stdlibExterns: number;
  readonly typeAndConstant: number;
  readonly typeAndKeyword: number;
  readonly unmatchable: number;
};
export const KEYWORDS: ReadonlySet<string>;
export const TYPES: ReadonlySet<string>;
export const CONSTANTS: ReadonlySet<string>;
export const BUILTINS: ReadonlySet<string>;
/** Authority entries that are not a single word, so the tokenizer cannot reach them. */
export const UNMATCHABLE_ENTRIES: readonly string[];
export function classifyWord(word: string): "keyword" | "typeName" | "constant" | "builtin" | null;
