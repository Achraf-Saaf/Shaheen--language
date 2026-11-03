// Identifier normalization — the editor's copy of the compiler's rule.
//
// Source of truth: `normalize_ident()` in the compiler (see
// `src/lsp/symbols.rs`). The compiler normalizes identifiers before matching
// keywords, so "إذا" / "اذا" / "أذا" are the same word. The editor must do the
// same or a valid program gets highlighted as a plain identifier.
//
// The word tables themselves are NOT here: they are generated from the
// compiler's own tables into `shahinLexicon.generated.js`. This file is the
// only hand-written part of the lexicon.

const NORMALIZATION = {
  "\u0623": "\u0627", // أ -> ا
  "\u0625": "\u0627", // إ -> ا
  "\u0622": "\u0627", // آ -> ا
  "\u0629": "\u0647", // ة -> ه
  "\u0649": "\u064A", // ى -> ي
};

// Exported for `scripts/lexicon-drift.test.mjs`, which compares it against the
// arms of `Lexer::normalize_char`. A mapping the editor invents — stripping
// harakat, for instance — is as wrong as a missing one: the compiler keeps
// diacritics in identifiers, so it sees a different word.
export { NORMALIZATION };

export function normalizeArabic(text) {
  let result = "";
  for (const character of text) result += NORMALIZATION[character] ?? character;
  return result;
}
