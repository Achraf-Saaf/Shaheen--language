// Reads the compiler's own language tables out of the SHAHIN repository and
// returns them as plain data. This is the only place that knows how to find the
// compiler's authority; `gen-lexicon.mjs` turns it into the IDE's lexicon.
//
// Sources (repo-relative):
//   src/lexer.rs                  keywords.insert("<word>", Token::<Kind>)   ← reserved words
//   src/lsp/symbols.rs            PRIMITIVE_TYPES / KEYWORDS (with docs)     ← types the tooling teaches
//   src/semantic/mod.rs           string_to_type arms + the Copy-scalar list ← what the compiler resolves
//   src/builtin_registry.rs       name: "<attr>"                             ← built-in attributes
//   src/stdlib/*.sha              خارجي دالة <name>(                         ← the callable surface
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(here, "../..");

const read = (rel) => fs.readFileSync(path.join(REPO_ROOT, rel), "utf8");

/** Arabic-aware identifier characters, as the lexer treats them. */
const WORD = "\\p{L}[\\p{L}\\p{M}0-9_·\\-]*";

export function lexerKeywords() {
  const src = read("src/lexer.rs");
  const out = [];
  // Two shapes live in the same table:
  //   keywords.insert("داله", Token::Function);
  //   keywords.insert("فارغ_نوع", Token::Type("فراغ".to_string()));   ← alias
  // Missing the second shape silently drops the reserved type names.
  const re = new RegExp(
    `keywords\\.insert\\("([^"]+)",\\s*Token::([A-Za-z0-9_]+)(?:\\("([^"]*)"\\.to_string\\(\\))?\\)`,
    "gu"
  );
  for (const m of src.matchAll(re)) {
    out.push({ word: m[1], token: m[2], alias: m[3] ?? null });
  }
  const total = (src.match(/keywords\.insert/gu) ?? []).length;
  if (out.length !== total) {
    throw new Error(
      `lexer keyword parse is incomplete: matched ${out.length} of ${total} keywords.insert calls`
    );
  }
  return out;
}

function bracketedTable(src, marker) {
  const at = src.indexOf(marker);
  if (at < 0) throw new Error(`table ${marker} not found`);
  const open = src.indexOf("[&", at) >= 0 ? src.indexOf("[&", at) : src.indexOf("[", at);
  const close = src.indexOf("\n];", open);
  if (close < 0) throw new Error(`table ${marker} is unterminated`);
  return src.slice(open, close);
}

export function lspTables() {
  const src = read("src/lsp/symbols.rs");
  const pairs = (marker) =>
    [...bracketedTable(src, marker).matchAll(new RegExp(`\\("((?:[^"\\\\]|\\\\.)+)",\\s*"`, "gu"))].map(
      (m) => m[1]
    );
  return { types: pairs("const PRIMITIVE_TYPES"), keywords: pairs("const KEYWORDS") };
}

/** `"أ" | "ب" =>` arms of the compiler's type-name resolver. */
function arrowArms(src, marker) {
  const at = src.indexOf(marker);
  if (at < 0) throw new Error(`region ${marker} not found`);
  // Bound the scan to the enclosing function: stop at the next `\n    }\n`.
  const end = src.indexOf("\n    }\n", at);
  const body = src.slice(at, end < 0 ? src.length : end);
  const names = new Set();
  for (const m of body.matchAll(/"([^"]+)"\s*(?=\s*\||\s*=>)/gu)) names.add(m[1]);
  return [...names];
}

export function semanticTypeNames() {
  const src = read("src/semantic/mod.rs");
  return {
    // Names `string_to_type` actually resolves to a ShahinType.
    resolved: arrowArms(src, "match &*normalized {"),
    // Names the single ownership rule (`ParamOwnership::from_type_annotation`)
    // treats as Copy scalars. AO-OWNERSHIP-SIGNATURE-AXIS-01 moved this out of
    // `semantic/mod.rs`, so it is read from its current home.
    copyScalars: copyScalarNames(),
  };
}

function copyScalarNames() {
  const src = read("src/ownership.rs");
  const at = src.indexOf("fn from_type_annotation");
  if (at < 0) throw new Error("region fn from_type_annotation not found in src/ownership.rs");
  const open = src.indexOf("matches!(", at);
  const close = src.indexOf("ParamOwnership::Copy", open);
  if (open < 0 || close < 0) throw new Error("Copy-scalar list of from_type_annotation is unreadable");
  const names = new Set();
  for (const m of src.slice(open, close).matchAll(/"([^"]+)"/gu)) names.add(m[1]);
  return [...names];
}

export function registryAttributes() {
  const src = read("src/builtin_registry.rs");
  return [...new Set([...src.matchAll(/name:\s*"([^"]+)"/gu)].map((m) => m[1]))];
}

/**
 * The variant names of the built-in `خيار` / `نتيجة` enums. They are
 * language-defined (`arena_to_mir.rs: builtin_variant_discriminant`), so they
 * are not declared in any `.sha` and the lexer table does not carry them — the
 * editor only sees them if it reads this table.
 */
export function builtinVariantNames() {
  const src = read("src/arena_to_mir.rs");
  const at = src.indexOf("fn builtin_variant_discriminant");
  if (at < 0) throw new Error("region fn builtin_variant_discriminant not found in src/arena_to_mir.rs");
  const end = src.indexOf("\n    }\n", at);
  const body = src.slice(at, end < 0 ? src.length : end);

  const arabicOnly = (literal) => /\p{Script=Arabic}/u.test(literal);
  const quoted = (text) => [...text.matchAll(/"([^"]+)"/gu)].map((m) => m[1]).filter(arabicOnly);

  // The enum names the table recognizes (`خيار`, `نتيجة`).
  const enumArms = [
    ...body.matchAll(/matches!\(\s*e\.as_str\(\),\s*([^)]*)\)/gu),
  ];
  if (enumArms.length === 0) throw new Error("the Option/Result enum-name test is unreadable");
  const enums = [...new Set(enumArms.flatMap((m) => quoted(m[1])))];

  const variants = new Set();
  let cursor = 0;
  for (;;) {
    const open = body.indexOf("match v.as_str() {", cursor);
    if (open < 0) break;
    const fallback = body.indexOf("_ => None", open);
    if (fallback < 0) throw new Error("a variant match has no `_ => None` fallback");
    for (const name of quoted(body.slice(open, fallback))) variants.add(name);
    cursor = fallback;
  }
  if (variants.size === 0) throw new Error("builtin_variant_discriminant parsed to zero variant names");
  return { variants: [...variants], enums };
}

/**
 * The compiler-internal builtin calls (`اضف`, `حجم`, …). These are the names
 * `is_builtin()` answers for, so they are the names the editor must not offer
 * as a user-defined function.
 */
export function registryBuiltins() {
  const src = read("src/builtin_registry.rs");
  const at = src.indexOf("pub fn builtin_ownership_signatures");
  if (at < 0) throw new Error("region pub fn builtin_ownership_signatures not found");
  // Scan to the end of the function, not to the first nested brace.
  const end = src.indexOf("\n}\n", at);
  const body = src.slice(at, end < 0 ? src.length : end);
  const names = [
    ...body.matchAll(new RegExp(`\\(\\s*"([^"]+)",\\s*vec!\\[`, "gu")),
  ].map((m) => m[1]);
  if (names.length === 0) throw new Error("builtin_ownership_signatures() parsed to zero names");
  return [...new Set(names)];
}

export function stdlibExterns() {
  const dir = path.join(REPO_ROOT, "src/stdlib");
  const files = fs
    .readdirSync(dir)
    .filter((f) => f.endsWith(".sha"))
    .sort();
  const names = new Set();
  const re = new RegExp(`خارجي\\s+دالة\\s+(${WORD})`, "gu");
  for (const f of files) {
    for (const m of read(path.join("src/stdlib", f)).matchAll(re)) names.add(m[1]);
  }
  return { names: [...names], files };
}

export function loadAll() {
  const lexer = lexerKeywords();
  const lsp = lspTables();
  const sem = semanticTypeNames();
  const optionResult = builtinVariantNames();
  return {
    lexer,
    lsp,
    sem,
    optionResult,
    attributes: registryAttributes(),
    builtins: registryBuiltins(),
    stdlib: stdlibExterns(),
  };
}

/**
 * The editor must normalize identifiers exactly like `Lexer::normalize_char`,
 * or a word the compiler recognizes is highlighted as a plain identifier.
 * Returns the mapping as `[from, to]` pairs in source order.
 */
export function normalizationPairs() {
  const src = read("src/lexer.rs");
  const at = src.indexOf("fn normalize_char(c: char) -> char");
  if (at < 0) throw new Error("region fn normalize_char not found in src/lexer.rs");
  const end = src.indexOf("\n    }", at);
  const body = src.slice(at, end < 0 ? src.length : end);

  const decode = (literal) => {
    const escape = /^\\u\{([0-9A-Fa-f]+)\}$/u.exec(literal);
    if (escape) return String.fromCharCode(Number.parseInt(escape[1], 16));
    if (literal.length === 1) return literal;
    throw new Error(`unsupported char literal in normalize_char: ${JSON.stringify(literal)}`);
  };

  const pairs = [];
  // `'أ' | 'إ' | 'آ' => 'ا'` — one arm may list several sources.
  for (const m of body.matchAll(/((?:'[^']*'|\\\\u\{[0-9A-Fa-f]+\})(?:\s*\|\s*(?:'[^']*'|\\\\u\{[0-9A-Fa-f]+\}))*)\s*=>\s*('(?:[^']*)'|\\\\u\{[0-9A-Fa-f]+\})/gu)) {
    const to = decode(m[2].slice(1, -1));
    for (const source of m[1].matchAll(/('(?:[^']*)'|\\\\u\{[0-9A-Fa-f]+\})/gu)) {
      const literal = source[1];
      pairs.push([decode(literal.slice(1, -1)), to]);
    }
  }
  if (pairs.length === 0) throw new Error("normalize_char parsed to zero mappings");
  return pairs;
}
