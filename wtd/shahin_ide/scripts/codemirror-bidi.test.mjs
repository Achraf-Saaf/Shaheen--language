import assert from "node:assert/strict";
import { after, test } from "node:test";
import { JSDOM } from "jsdom";

const dom = new JSDOM("<!doctype html><html><body><div id='host'></div></body></html>", { pretendToBeVisual: true });
const win = dom.window;
for (const key of ["window", "document", "navigator", "Window", "HTMLElement", "Element", "Node", "MutationObserver", "DOMParser", "Range", "Selection"]) {
  if (win[key] !== undefined) Object.defineProperty(globalThis, key, { value: win[key], configurable: true, writable: true });
}
globalThis.getComputedStyle = win.getComputedStyle.bind(win);
globalThis.requestAnimationFrame = win.requestAnimationFrame.bind(win);
globalThis.cancelAnimationFrame = win.cancelAnimationFrame.bind(win);
globalThis.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
globalThis.IntersectionObserver = class { observe() {} unobserve() {} disconnect() {} };
if (!win.Range.prototype.getClientRects) win.Range.prototype.getClientRects = () => [];
if (!win.Range.prototype.getBoundingClientRect) {
  win.Range.prototype.getBoundingClientRect = () => new win.DOMRect(0, 0, 0, 0);
}

const { EditorState, EditorSelection } = await import("@codemirror/state");
const { undo } = await import("@codemirror/commands");
const { insertBracket, startCompletion, currentCompletions } = await import("@codemirror/autocomplete");
const { EditorView, Direction } = await import("@codemirror/view");
const { createShahinExtensions, logicalColumn } = await import("../src/shahinCodeMirror.ts");
const { classifyWord, normalizeArabic } = await import("../src/shahinLexicon.js");

const text = [
  "دالة foo<ت: قابل_للتحويل>(قيمة: ت) كـ نص {",
  "foo() // تعليق عربي",
  'const value = "مرحبا";',
  "// تعليق عربي foo",
  "const x = 42;"
].join("\n");

const host = document.getElementById("host");
host.style.width = "1000px";
host.style.height = "600px";
const view = new EditorView({
  state: EditorState.create({ doc: text, extensions: createShahinExtensions() }),
  parent: host
});

test("every code line has an LTR base direction, whatever its first letter is", () => {
  for (let number = 1; number <= view.state.doc.lines; number++) {
    assert.equal(
      view.textDirectionAt(view.state.doc.line(number).from),
      Direction.LTR,
      "line " + number + " must be LTR",
    );
  }
});

test("Arabic text inside an LTR line is laid out as isolated RTL spans", () => {
  const spans = view.bidiSpans(view.state.doc.line(1));
  assert.ok(spans.length > 2, "expected multiple bidi spans");
  assert.ok(spans.some(span => span.level === 0), "expected LTR code spans");
  assert.ok(spans.some(span => span.level === 1), "expected an RTL span for the Arabic words");
});

test("visual cursor movement traverses the mixed line in both directions", () => {
  const line = view.state.doc.line(1);
  const walk = (start, forward) => {
    let cursor = start;
    const positions = [{ head: cursor.head, assoc: cursor.assoc }];
    for (let i = 0; i < line.length + 6; i++) {
      const next = view.moveByChar(cursor, forward);
      if (next.head < line.from || next.head > line.to) break;
      if (next.head === cursor.head && next.assoc === cursor.assoc) break;
      positions.push({ head: next.head, assoc: next.assoc });
      cursor = next;
    }
    return positions;
  };
  const fromVisualStart = walk(view.visualLineSide(line, false), true);
  const fromVisualEnd = walk(view.visualLineSide(line, true), false);
  assert.ok(fromVisualStart.length > line.length * 0.8);
  assert.ok(fromVisualEnd.length > line.length * 0.8);
  assert.notEqual(fromVisualStart[1].head, fromVisualStart[0].head);
});

test("line direction does not flip when the first strong letter changes", () => {
  const line = view.state.doc.line(1);
  view.dispatch({ changes: { from: line.from, to: line.from + 4, insert: "foo" } });
  assert.equal(view.textDirectionAt(view.state.doc.line(1).from), Direction.LTR);
  view.dispatch({ changes: { from: 0, to: 3, insert: "دالة" } });
  assert.equal(view.textDirectionAt(view.state.doc.line(1).from), Direction.LTR);
});

test("Arabic diacritics, combining marks, and emoji are never split by cursor movement", () => {
  const original = view.state.doc.toString();
  const sample = "مُتَغَيِّر e\u0301 😀";
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: sample } });
  const line = view.state.doc.line(1);
  const boundaries = new Set([0]);
  for (const segment of new Intl.Segmenter("ar", { granularity: "grapheme" }).segment(sample)) {
    boundaries.add(segment.index + segment.segment.length);
  }
  for (let position = 0; position <= line.length; position++) {
    for (const forward of [true, false]) {
      const next = view.moveByChar(EditorSelection.cursor(position), forward);
      assert.ok(
        boundaries.has(next.head - line.from),
        "cursor landed inside a grapheme cluster at " + next.head,
      );
    }
  }
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: original } });
});

test("status column counts grapheme clusters, not UTF-16 code units", () => {
  assert.equal(logicalColumn("مُ", 2), 2, "Arabic base letter plus haraka is one column");
  assert.equal(logicalColumn("e\u0301", 2), 2, "combining accent is part of one column");
  assert.equal(logicalColumn("😀", 2), 2, "a surrogate-pair emoji is one column");
  assert.equal(logicalColumn("a😀b", 3), 3, "mixed text counts visible graphemes");
  assert.equal(logicalColumn("abc", 99), 4, "offset is clamped to the line end");
});

test("Unicode insertion and undo preserve the complete source", () => {
  const original = view.state.doc.toString();
  const position = view.state.doc.line(1).from + view.state.doc.line(1).text.indexOf("foo") + 1;
  view.dispatch({ selection: EditorSelection.cursor(position) });
  view.dispatch({ changes: { from: position, to: position, insert: "ش" } });
  assert.ok(view.state.doc.toString().includes("fشoo"));
  assert.ok(undo(view), "undo command should handle the inserted character");
  assert.equal(view.state.doc.toString(), original);
});

test("Enter uses Shahin brace indentation", () => {
  const source = "دالة اختبار() {";
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: source } });
  view.dispatch({ selection: EditorSelection.cursor(source.length) });
  view.focus();
  view.contentDOM.dispatchEvent(new win.KeyboardEvent("keydown", {
    key: "Enter",
    code: "Enter",
    keyCode: 13,
    which: 13,
    bubbles: true,
    cancelable: true,
  }));
  assert.equal(view.state.doc.toString(), source + "\n    ");
});

test("opening parentheses auto-close without moving the source text", () => {
  const source = "دالة اختبار";
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: source } });
  view.dispatch({ selection: EditorSelection.cursor(source.length) });
  const transaction = insertBracket(view.state, "(");
  assert.ok(transaction);
  view.dispatch(transaction);
  assert.equal(view.state.doc.toString(), source + "()");
  assert.equal(view.state.selection.main.head, source.length + 1);
});

test("single quotes are not auto-closed (Shahin strings use double quotes only)", () => {
  const source = "اطبع";
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: source } });
  view.dispatch({ selection: EditorSelection.cursor(source.length) });
  assert.equal(insertBracket(view.state, "'"), null);
});

test("Arabic completion matches a partial Shahin keyword", async () => {
  const source = "دال";
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: source } });
  view.dispatch({ selection: EditorSelection.cursor(source.length) });
  assert.equal(startCompletion(view), true);
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.ok(currentCompletions(view.state).some((option) => option.label === "دالة"));
});

test("completion ignores hamza differences like the compiler does", async () => {
  const source = "إذ";
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: source } });
  view.dispatch({ selection: EditorSelection.cursor(source.length) });
  assert.equal(startCompletion(view), true);
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.ok(currentCompletions(view.state).some((option) => option.label === "اذا"));
});

test("lexicon normalizes spellings the way the compiler does", () => {
  assert.equal(normalizeArabic("إذا أرجع آخر مدرسة على"), "اذا ارجع اخر مدرسه علي");
  assert.equal(classifyWord("إذا"), "keyword");
  assert.equal(classifyWord("اذا"), "keyword");
  assert.equal(classifyWord("أرجع"), "keyword");
  assert.equal(classifyWord("ارجع"), "keyword");
  assert.equal(classifyWord("دالة"), "keyword");
  assert.equal(classifyWord("داله"), "keyword");
  assert.equal(classifyWord("صحيح"), "constant");
  assert.equal(classifyWord("خطأ"), "constant");
  assert.equal(classifyWord("عدد"), "typeName");
  assert.equal(classifyWord("اطبع_رقم"), "builtin");
  assert.equal(classifyWord("الرئيسي"), null);
  assert.equal(classifyWord("متغير_خاص"), null);
});

test("source text remains unchanged by bidi decorations", () => {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
  assert.equal(view.state.doc.toString(), text);
});

test("multi-line block comments do not break the editor state", () => {
  const source = "/* تعليق\nمتعدد الأسطر */\nمتغير س = ١";
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: source } });
  assert.equal(view.state.doc.toString(), source);
  for (let number = 1; number <= view.state.doc.lines; number++) {
    assert.equal(view.textDirectionAt(view.state.doc.line(number).from), Direction.LTR);
  }
});

after(() => {
  view.destroy();
  dom.window.close();
});
