import assert from "node:assert/strict";
import test from "node:test";
import { lineStartsRtl } from "../src/rtlDirection.js";

const cases = [
  ["دالة foo(قيمة)", true, "Arabic-first Shahin syntax"],
  ["// تعليق عربي foo", true, "Arabic-first comment after neutral punctuation"],
  ["foo() // تعليق عربي", false, "Latin-first code with Arabic trailing comment"],
  ['const value = "مرحبا";', false, "Latin-first code with Arabic string"],
  ["١٢٣ foo()", false, "Arabic-Indic digits are not strong RTL letters"],
  ["، foo()", false, "Arabic punctuation is not a strong RTL letter"],
  ["// ١٢٣ تعليق", true, "Arabic comment after punctuation and digits"],
  ["שלום foo", true, "Hebrew-first line"],
  ["const x = 42;", false, "ASCII-only line"],
  ["", false, "empty line"],
  ["، ؛ ١٢٣", false, "line without strong letters"],
];

for (const [line, expected, description] of cases) {
  test(description, () => {
    assert.equal(lineStartsRtl(line), expected);
  });
}
