// Generates `src/shahinLexicon.generated.js` from the compiler's own tables.
//
// The editor used to carry a hand-written mirror of the language surface. A
// mirror drifts silently: the compiler added a keyword and the editor kept
// highlighting it as a plain identifier, so a valid program looked wrong. This
// script makes the generated file the only copy the editor reads, and
// `--check` turns "the compiler changed" into a red test instead of a bug.
//
//   node scripts/gen-lexicon.mjs           # write the file
//   node scripts/gen-lexicon.mjs --check   # fail if it is stale (npm test)
//
// Fail closed: an authority that cannot be parsed throws. An empty lexicon
// would look like "this word is not a keyword", which is the silent failure
// this whole file exists to prevent.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { REPO_ROOT, loadAll } from "./lexicon-sources.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const OUT_REL = "src/shahinLexicon.generated.js";
const OUT_PATH = path.join(here, "..", OUT_REL);

const isArabic = (word) => /\p{Script=Arabic}/u.test(word);

/** Reserved words that name a value rather than a statement. */
const VALUE_TOKEN_KINDS = new Set(["True", "False", "None", "Null"]);

export function build() {
  const sources = loadAll();

  const keywords = new Set();
  const types = new Set();
  const constants = new Set();
  const builtins = new Set();

  for (const entry of sources.lexer) {
    if (VALUE_TOKEN_KINDS.has(entry.token)) constants.add(entry.word);
    else if (entry.token === "Type") {
      types.add(entry.word);
      // `فارغ_نوع` is an alias for `فراغ`; both are legal source text.
      if (entry.alias) types.add(entry.alias);
    } else keywords.add(entry.word);
  }

  for (const word of sources.lsp.keywords) keywords.add(word);
  for (const word of sources.lsp.types) types.add(word);

  // The legacy analyzer resolves these to a ShahinType. A name it resolves is a
  // type name in the language, whether or not the lexer table lists it.
  for (const word of sources.sem.resolved) if (isArabic(word)) types.add(word);

  for (const name of sources.attributes) keywords.add(name);

  // `بعض` / `لا_شي` / `نجاح` / `فشل` are language-defined variants of the
  // built-in `خيار` / `نتيجة`, so no `.sha` declares them and the lexer table
  // does not carry them either. Without this authority the editor treats a
  // valid `لا_شي` as a plain identifier.
  for (const name of sources.optionResult.variants) constants.add(name);
  for (const name of sources.optionResult.enums) types.add(name);

  for (const name of sources.builtins) builtins.add(name);
  for (const name of sources.stdlib.names) builtins.add(name);

  // `PRIMITIVE_TYPES` documents `عدد عشري` as one type written with a space.
  // The tokenizer classifies one word at a time, so such an entry can never
  // match; keeping it would be a table that silently does nothing. It is
  // reported instead of hidden, and the rest are kept as they are.
  const unmatchable = [
    ...new Set(
      [...keywords, ...types, ...constants, ...builtins].filter((word) => /\s/u.test(word))
    ),
  ].sort();
  for (const set of [keywords, types, constants, builtins]) {
    for (const word of set) if (/\s/u.test(word)) set.delete(word);
  }

  // The categories are not disjoint, and that is the language, not a parse
  // error: `صحيح` is a boolean literal and also the name of the boolean type,
  // and `فارغ` is both. `classifyWord` therefore has a documented precedence —
  // constant, then type, then keyword, then builtin — which is what decides the
  // colour, not the table a word happens to also appear in.
  const typeAndConstant = [...types].filter((w) => constants.has(w)).sort();
  const typeAndKeyword = [...types].filter((w) => keywords.has(w)).sort();

  return {
    keywords,
    types,
    constants,
    builtins,
    typeAndConstant,
    typeAndKeyword,
    unmatchable,
    sources,
  };
}

const sortedArabicFirst = (set) =>
  [...set].sort((a, b) => a.localeCompare(b, "ar") || (isArabic(b) === isArabic(a) ? 0 : isArabic(a) ? -1 : 1));

const listLiteral = (words) => {
  if (words.length === 0) throw new Error("refusing to emit an empty lexicon table");
  const lines = [];
  let line = "";
  for (const word of words) {
    const item = JSON.stringify(word);
    if (line.length + item.length + 1 > 78) {
      lines.push(line);
      line = `  ${item},`;
    } else line = line ? `${line} ${item},` : `  ${item},`;
  }
  if (line) lines.push(line);
  return lines.join("\n");
};

export function render(model) {
  const counts = {
    keywords: model.keywords.size,
    types: model.types.size,
    constants: model.constants.size,
    builtins: model.builtins.size,
    lexerKeywords: model.sources.lexer.length,
    stdlibExterns: model.sources.stdlib.names.length,
    // Overlap is expected (see `build`); recording it makes a change visible
    // instead of hidden when the tables grow.
    typeAndConstant: model.typeAndConstant.length,
    typeAndKeyword: model.typeAndKeyword.length,
    unmatchable: model.unmatchable.length,
  };
  return `// GENERATED — DO NOT EDIT.
//
// Produced by \`scripts/gen-lexicon.mjs\` from the compiler's own authority:
${Object.entries({
    "src/lexer.rs": `${counts.lexerKeywords} keywords.insert() calls`,
    "src/lsp/symbols.rs": `${model.sources.lsp.keywords.length} KEYWORDS / ${model.sources.lsp.types.length} PRIMITIVE_TYPES`,
    "src/semantic/mod.rs": `${model.sources.sem.resolved.length} names string_to_type resolves`,
    "src/ownership.rs": `${model.sources.sem.copyScalars.length} Copy scalars in ParamOwnership::from_type_annotation`,
    "src/arena_to_mir.rs": `${model.sources.optionResult.variants.length} built-in Option/Result variant names`,
    "src/builtin_registry.rs": `${model.sources.attributes.length} trait names / ${model.sources.builtins.length} builtin signatures`,
    "src/stdlib/*.sha": `${counts.stdlibExterns} خارجي دالة names across ${model.sources.stdlib.files.length} files`,
  })
    .map(([file, note]) => `//   ${file} — ${note}`)
    .join("\n")}
//
// Change the language by changing the compiler. To refresh the editor run:
//   node scripts/gen-lexicon.mjs
// \`npm test\` fails when this file no longer matches those tables.

import { normalizeArabic } from "./shahinLexiconCore.js";

export const LEXICON_COUNTS = ${JSON.stringify(counts, null, 2)};

const KEYWORDS_DATA = [
${listLiteral(sortedArabicFirst(model.keywords))}
];

const TYPES_DATA = [
${listLiteral(sortedArabicFirst(model.types))}
];

const CONSTANTS_DATA = [
${listLiteral(sortedArabicFirst(model.constants))}
];

const BUILTINS_DATA = [
${listLiteral(sortedArabicFirst(model.builtins))}
];

export const RAW_KEYWORDS = KEYWORDS_DATA;
export const RAW_TYPES = TYPES_DATA;
export const RAW_CONSTANTS = CONSTANTS_DATA;
export const RAW_BUILTINS = BUILTINS_DATA;

// Authority entries the tokenizer cannot reach because they are not a single
// word. Recorded, not dropped in silence.
export const UNMATCHABLE_ENTRIES = [
${model.unmatchable.length > 0 ? listLiteral(model.unmatchable) : "  // none"}
];

// Each set is normalized the way \`normalize_ident()\` normalizes in the
// compiler, so a word read from a buffer is compared in the same space.
export const KEYWORDS = new Set(KEYWORDS_DATA.map(normalizeArabic));
export const TYPES = new Set(TYPES_DATA.map(normalizeArabic));
export const CONSTANTS = new Set(CONSTANTS_DATA.map(normalizeArabic));
export const BUILTINS = new Set(BUILTINS_DATA.map(normalizeArabic));

export function classifyWord(word) {
  const normalized = normalizeArabic(word);
  if (CONSTANTS.has(normalized)) return "constant";
  if (TYPES.has(normalized)) return "typeName";
  if (KEYWORDS.has(normalized)) return "keyword";
  if (BUILTINS.has(normalized)) return "builtin";
  return null;
}
`;
}

function main() {
  const check = process.argv.includes("--check");
  const model = build();
  const text = render(model);
  if (check) {
    const current = fs.existsSync(OUT_PATH) ? fs.readFileSync(OUT_PATH, "utf8") : "";
    if (current !== text) {
      console.error(
        `stale lexicon: ${path.relative(REPO_ROOT, OUT_PATH)} no longer matches the compiler tables.\n` +
          "run `node scripts/gen-lexicon.mjs` and commit the result."
      );
      process.exit(1);
    }
    console.log(
      `lexicon is current — ${model.keywords.size} keywords, ${model.types.size} types, ` +
        `${model.constants.size} constants, ${model.builtins.size} builtins`
    );
    return;
  }
  fs.writeFileSync(OUT_PATH, text, "utf8");
  console.log(
    `wrote ${path.relative(REPO_ROOT, OUT_PATH)}: ${model.keywords.size} keywords, ` +
      `${model.types.size} types, ${model.constants.size} constants, ${model.builtins.size} builtins`
  );
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
