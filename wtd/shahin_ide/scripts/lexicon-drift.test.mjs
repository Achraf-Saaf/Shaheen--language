// Fails when the editor's lexicon no longer matches the compiler's tables.
//
// Two independent checks, because they answer different questions:
//   1. `gen-lexicon.mjs --check` — is `src/shahinLexicon.generated.js` the file
//      the compiler's current tables would produce right now?
//   2. coverage — does every word the compiler reserves actually classify as
//      something in the editor? Check 1 alone would pass on a generated file
//      whose tables were built from an empty authority.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  KEYWORDS,
  CONSTANTS,
  BUILTINS,
  UNMATCHABLE_ENTRIES,
  classifyWord,
  normalizeArabic,
} from "../src/shahinLexicon.js";
import { NORMALIZATION } from "../src/shahinLexiconCore.js";
import { loadAll, normalizationPairs } from "./lexicon-sources.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));

test("the generated lexicon matches the compiler tables", () => {
  const result = spawnSync(process.execPath, [path.join(here, "gen-lexicon.mjs"), "--check"], {
    encoding: "utf8",
  });
  assert.equal(
    result.status,
    0,
    `gen-lexicon --check failed:\n${result.stderr || result.stdout}`
  );
});

test("every reserved word of the compiler classifies in the editor", () => {
  const sources = loadAll();
  // A multi-word authority entry (`عدد عشري`) is documentation, not a token:
  // the tokenizer classifies one word at a time. Those are excluded here and
  // recorded in `UNMATCHABLE_ENTRIES` instead of being dropped in silence.
  const unmatchable = new Set(UNMATCHABLE_ENTRIES);
  const missing = [];
  for (const entry of sources.lexer) {
    if (!classifyWord(entry.word)) missing.push(`${entry.word} (Token::${entry.token})`);
    if (entry.alias && !classifyWord(entry.alias)) missing.push(`${entry.alias} (alias target)`);
  }
  for (const word of [...sources.lsp.keywords, ...sources.lsp.types]) {
    if (!unmatchable.has(word) && !classifyWord(word)) missing.push(`${word} (lsp/symbols.rs)`);
  }
  for (const name of sources.attributes) {
    if (!classifyWord(name)) missing.push(`${name} (builtin_registry trait)`);
  }
  for (const name of sources.builtins) {
    if (!classifyWord(name)) missing.push(`${name} (builtin_registry)`);
  }
  assert.deepEqual(missing, [], `${missing.length} compiler word(s) are unknown to the editor`);
});

test("the stdlib callable surface is offered as builtins", () => {
  const sources = loadAll();
  const missing = sources.stdlib.names.filter((name) => !BUILTINS.has(normalizeArabic(name)));
  assert.deepEqual(missing, [], `stdlib externs missing from completions: ${missing.join(", ")}`);
});

test("normalization keeps the Arabic spelling variants in one place", () => {
  // The compiler normalizes before matching; the editor must agree or a valid
  // program is highlighted as an identifier.
  assert.equal(normalizeArabic("دالة"), "داله");
  assert.equal(normalizeArabic("أضف"), "اضف");
  assert.equal(classifyWord("إذا"), "keyword");
  assert.equal(classifyWord("أذا"), "keyword");
  assert.equal(classifyWord("اذا"), "keyword");
  assert.ok(KEYWORDS.has(normalizeArabic("استورد")));
  assert.ok(CONSTANTS.has(normalizeArabic("خطأ")));
});

test("the editor normalizes exactly the characters the lexer normalizes", () => {
  // Both directions. A missing mapping means the editor cannot see a word the
  // compiler accepts; an extra one — stripping harakat is the tempting case —
  // means the editor merges two identifiers the compiler keeps apart.
  const compilerPairs = normalizationPairs();
  const editorPairs = Object.entries(NORMALIZATION);
  const key = ([from, to]) => `${from.codePointAt(0).toString(16)}->${to.codePointAt(0).toString(16)}`;
  const fromCompiler = new Set(compilerPairs.map(key));
  const fromEditor = new Set(editorPairs.map(([from, to]) => key([from, to])));
  const missing = [...fromCompiler].filter((p) => !fromEditor.has(p));
  const extra = [...fromEditor].filter((p) => !fromCompiler.has(p));
  assert.deepEqual(
    { missing, extra },
    { missing: [], extra: [] },
    `normalize_char drift (${missing.length} missing, ${extra.length} invented)`
  );

  // Haraka (U+064B..U+065F) is identifier-continuation in the lexer and is not
  // stripped by normalize_char, so the editor must leave it alone too.
  assert.equal(normalizeArabic("مؤشَّرة"), "مؤشَّره", "diacritics must survive normalization");
});

test("classifyWord precedence is constant, type, keyword, builtin", () => {
  // `صحيح` is a value and the name of the boolean type; `فارغ` likewise. The
  // order is what makes that deterministic instead of table-dependent.
  assert.equal(classifyWord("صحيح"), "constant");
  assert.equal(classifyWord("فارغ"), "constant");
  assert.equal(classifyWord("منطقي"), "typeName");
  assert.equal(classifyWord("استورد"), "keyword");
  assert.equal(classifyWord("حجم"), "builtin");
  assert.equal(classifyWord("متغير_غير_معروف"), null);
});
