import assert from "node:assert/strict";
import test from "node:test";
import { blockCommentStartStates, scanBidiLine } from "../src/bidiRanges.js";

const spans = (text, inBlock = false) =>
  scanBidiLine(text, inBlock).ranges.map(({ from, to, dir }) => [text.slice(from, to), dir]);

test("consecutive Arabic words form ONE rtl run (keeps phrase word order)", () => {
  assert.deepEqual(spans("دالة الرئيسي() {"), [["دالة الرئيسي", "rtl"]]);
});

test("string body is isolated, quotes stay outside", () => {
  assert.deepEqual(spans('اطبع("مرحبا بك")'), [
    ["اطبع", "rtl"],
    ["مرحبا بك", "auto"],
  ]);
});

test("line comment body is isolated, // stays outside", () => {
  assert.deepEqual(spans("foo() // تعليق عربي"), [[" تعليق عربي", "auto"]]);
  assert.deepEqual(spans("// تعليق عربي foo"), [[" تعليق عربي foo", "auto"]]);
});

test("Arabic-Indic numbers are LTR isolates so operands keep their order", () => {
  assert.deepEqual(spans("متغير س = ٥ + ٣"), [
    ["متغير س", "rtl"],
    ["٥", "ltr"],
    ["٣", "ltr"],
  ]);
  assert.deepEqual(spans("٣٫١٤"), [["٣٫١٤", "ltr"]]);
});

test("Latin-first mixed word is an LTR isolate, not an RTL run", () => {
  assert.deepEqual(spans("foo_قيمة(x)"), [["foo_قيمة", "ltr"]]);
});

test("pure Latin / ASCII code needs no isolates at all", () => {
  assert.deepEqual(spans("const x = 42; foo(bar)"), []);
  assert.deepEqual(spans(""), []);
});

test("punctuation between Arabic words breaks the run (code order stays logical)", () => {
  assert.deepEqual(spans("س، ص"), [
    ["س", "rtl"],
    ["ص", "rtl"],
  ]);
  assert.deepEqual(spans("جمع(س, ص)"), [
    ["جمع", "rtl"],
    ["س", "rtl"],
    ["ص", "rtl"],
  ]);
});

test("escaped quote does not end the string early", () => {
  const text = 'اطبع("a\\"ب")';
  assert.deepEqual(spans(text), [
    ["اطبع", "rtl"],
    ['a\\"ب', "auto"],
  ]);
});

test("unclosed string isolates its body to the end of the line", () => {
  assert.deepEqual(spans('"مرحبا'), [["مرحبا", "auto"]]);
});

test("block comments carry state across lines", () => {
  const first = scanBidiLine("/* تعليق", false);
  assert.equal(first.endsInBlockComment, true);
  assert.deepEqual(spans("/* تعليق"), [[" تعليق", "auto"]]);

  const second = scanBidiLine(" متابعة */ س", true);
  assert.equal(second.endsInBlockComment, false);
  assert.deepEqual(spans(" متابعة */ س", true), [
    [" متابعة ", "auto"],
    ["س", "rtl"],
  ]);

  assert.deepEqual(spans("", true), []);
  assert.equal(scanBidiLine("", true).endsInBlockComment, true);
});

test("blockCommentStartStates tracks open comments line by line", () => {
  assert.deepEqual(blockCommentStartStates(["/*", "x", "*/", "y"]), [false, true, true, false]);
  assert.deepEqual(blockCommentStartStates(["a /* b */ c", "d"]), [false, false]);
});

test("a comment marker inside a string is not a comment", () => {
  assert.deepEqual(spans('اطبع("// ليس تعليقا")'), [
    ["اطبع", "rtl"],
    ["// ليس تعليقا", "auto"],
  ]);
});

test("ranges never overlap and are sorted", () => {
  const sample = 'دالة جمع(س, ص) { ارجع س + ٥ } // نهاية "نص" هنا\n';
  const { ranges } = scanBidiLine(sample.trimEnd());
  for (let i = 1; i < ranges.length; i++) {
    assert.ok(ranges[i].from >= ranges[i - 1].to, "overlap at range " + i);
  }
});
