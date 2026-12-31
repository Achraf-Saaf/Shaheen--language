export type BidiDirection = "rtl" | "ltr" | "auto";
export type BidiRange = { from: number; to: number; dir: BidiDirection };
export function scanBidiLine(
  text: string,
  startsInBlockComment?: boolean,
): { ranges: BidiRange[]; endsInBlockComment: boolean };
export function blockCommentStartStates(lines: Iterable<string>): boolean[];
