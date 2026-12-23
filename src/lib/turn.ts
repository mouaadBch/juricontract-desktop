/** Lines appear one after the other, the last one at most this long after the first (milliseconds). */
const LAST_LINE_MS = 500;
const NEXT_LINE_MS = 45;

/** When line `i` of `count` starts to appear, in milliseconds. */
export const turn = (i: number, count: number) => Math.round(i * Math.min(NEXT_LINE_MS, LAST_LINE_MS / count));
