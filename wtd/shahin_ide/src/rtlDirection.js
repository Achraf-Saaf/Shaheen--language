// Resolve the paragraph base direction from its first strong letter.
// Arabic-first source lines are RTL; Latin-first code stays LTR even when an
// Arabic comment or string appears later on the same line.
const rtlStrongLetter = /[\p{Script=Arabic}\p{Script=Hebrew}\p{Script=Syriac}\p{Script=Thaana}\p{Script=Nko}\p{Script=Adlam}]/u;
const strongLetter = /\p{L}/u;

export function lineStartsRtl(line) {
  for (const character of line) {
    // Punctuation, combining marks, and numbers are not strong directional
    // characters; skip them until the first letter determines paragraph base.
    if (!strongLetter.test(character)) continue;
    return rtlStrongLetter.test(character);
  }
  return false;
}

// True when the text contains at least one strong right-to-left letter.
export function hasRtlLetter(text) {
  for (const character of text) {
    if (rtlStrongLetter.test(character)) return true;
  }
  return false;
}
