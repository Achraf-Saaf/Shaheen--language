// Shahin lexicon — the editor's view of the language surface.
//
// Two files back this import and neither is hand-written word list:
//   - `shahinLexiconCore.js`      normalization rule (mirror of normalize_ident)
//   - `shahinLexicon.generated.js` word tables, generated from the compiler by
//                                  `scripts/gen-lexicon.mjs`
//
// `npm test` runs `gen-lexicon.mjs --check`, so a keyword added to the
// compiler shows up as a red test rather than as mis-highlighted source.
export { normalizeArabic } from "./shahinLexiconCore.js";
export {
  LEXICON_COUNTS,
  KEYWORDS,
  TYPES,
  CONSTANTS,
  BUILTINS,
  UNMATCHABLE_ENTRIES,
  classifyWord,
} from "./shahinLexicon.generated.js";
