// Bidi isolation planner for Shahin source lines.
//
// Design: every code line has a fixed LTR base direction (code structure,
// brackets and operators read left to right). Only the spans that really
// are right-to-left text are wrapped in Unicode isolates:
//
//   * a run of consecutive Arabic words ("دالة الرئيسي") -> one RTL isolate,
//     so the phrase keeps its natural word order;
//   * mixed-script words that start with a Latin letter -> LTR isolate;
//   * Arabic-Indic digit numbers -> LTR isolate (otherwise "٥ + ٣" would
//     display as "٣ + ٥" because digits behave like RTL for neutrals);
//   * the BODY of a // comment, a /* */ comment or a "string" -> auto
//     direction isolate. The delimiters stay LTR outside the isolate.
//
// Plain Latin words, ASCII numbers, operators and brackets need no wrapping:
// in an LTR paragraph they already resolve correctly, and fewer isolates
// means fewer DOM nodes and fewer places for the caret to jump.

import { hasRtlLetter, lineStartsRtl } from "./rtlDirection.js";

const tokenPattern = /\/\*|\/\/|"|[\u0660-\u0669]+(?:[.\u066B][\u0660-\u0669]+)?|[\p{L}\p{M}\p{N}_]+/gu;
const onlyBlanks = /^[ \t]+$/;
const arabicIndicNumber = /^[\u0660-\u0669]/;

/**
 * @param {string} text one source line (no line break)
 * @param {boolean} startsInBlockComment true when the previous line left a
 *   /* comment open
 * @returns {{ranges: {from: number, to: number, dir: "rtl"|"ltr"|"auto"}[], endsInBlockComment: boolean}}
 */
export function scanBidiLine(text, startsInBlockComment = false) {
  const ranges = [];
  let inBlockComment = startsInBlockComment;
  let index = 0;
  let openRtlRun = null;

  const push = (from, to, dir) => {
    if (to > from) ranges.push({ from, to, dir });
  };

  while (true) {
    if (inBlockComment) {
      const close = text.indexOf("*/", index);
      const bodyEnd = close < 0 ? text.length : close;
      push(index, bodyEnd, "auto");
      openRtlRun = null;
      if (close < 0) return { ranges, endsInBlockComment: true };
      index = close + 2;
      inBlockComment = false;
      continue;
    }

    tokenPattern.lastIndex = index;
    const match = tokenPattern.exec(text);
    if (!match) break;

    const token = match[0];
    const start = match.index;
    const end = start + token.length;

    if (token === "/*") {
      inBlockComment = true;
      index = end;
      openRtlRun = null;
      continue;
    }

    if (token === "//") {
      push(end, text.length, "auto");
      return { ranges, endsInBlockComment: false };
    }

    if (token === '"') {
      let close = end;
      while (close < text.length && text[close] !== '"') {
        close += text[close] === "\\" ? 2 : 1;
      }
      const bodyEnd = Math.min(close, text.length);
      push(end, bodyEnd, "auto");
      index = Math.min(close + 1, text.length);
      openRtlRun = null;
      continue;
    }

    index = end;

    if (arabicIndicNumber.test(token)) {
      push(start, end, "ltr");
      openRtlRun = null;
      continue;
    }

    if (!hasRtlLetter(token)) continue;

    if (lineStartsRtl(token)) {
      if (openRtlRun && onlyBlanks.test(text.slice(openRtlRun.to, start))) {
        openRtlRun.to = end;
      } else {
        openRtlRun = { from: start, to: end, dir: "rtl" };
        ranges.push(openRtlRun);
      }
    } else {
      push(start, end, "ltr");
      openRtlRun = null;
    }
  }

  return { ranges, endsInBlockComment: false };
}

/**
 * For every line, whether it starts inside a /* comment.
 * @param {Iterable<string>} lines
 * @returns {boolean[]}
 */
export function blockCommentStartStates(lines) {
  const states = [];
  let open = false;
  for (const line of lines) {
    states.push(open);
    open = scanBidiLine(line, open).endsInBlockComment;
  }
  return states;
}
