import type { Doubt } from "./extraction";

/** Lower case and without accents, one letter for one letter, so that places in the text stay the same. */
export const plain = (text: string) =>
  Array.from({ length: text.length }, (_, i) => text[i].normalize("NFD")[0].toLowerCase()).join("");

/** Every place of some words in the contract shown in `area`. `wanted` is already `plain`. */
export function findAll(area: Element, wanted: string): Range[] {
  const found: Range[] = [];
  const walker = document.createTreeWalker(area, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const node = walker.currentNode;
    // A placeholder shows its label, not this text.
    if (!node.parentElement?.closest(".extracted-text") || node.parentElement.closest(".hidden-value")) continue;
    const text = plain(node.textContent ?? "");
    for (let at = text.indexOf(wanted); at >= 0; at = text.indexOf(wanted, at + wanted.length)) {
      const range = document.createRange();
      range.setStart(node, at);
      range.setEnd(node, at + wanted.length);
      found.push(range);
    }
  }
  return found;
}

export const show = (place?: Range) => place?.startContainer.parentElement?.scrollIntoView({ block: "center" });

/** The letter or digit just before or after a place in a text, if there is one. */
const touches = (text: string, at: number) => /[\p{L}\p{M}\p{N}]/u.test(text[at] ?? "");

/**
 * Where a doubtful word is in the text of its page: next to the words of its line if possible. Not found
 * when it was corrected or hidden: better nothing than the same letters somewhere else.
 */
export function placeOf(page: Element, { word, text }: Doubt): Range | undefined {
  const wanted = plain(word);
  const line = plain(text);
  const at = line.indexOf(wanted);
  const before = at > 0 ? (line.slice(0, at).match(/\S+\s+$/)?.[0] ?? "") : "";
  const after = at >= 0 ? (line.slice(at + wanted.length).match(/^\s+\S+/)?.[0] ?? "") : "";
  for (const [left, right] of [
    [before, after],
    [before, ""],
    ["", after],
    ["", ""],
  ]) {
    // "à" alone is all over a page.
    if (!left && !right && wanted.length < 3) continue;
    const found = findAll(page, left + wanted + right).find(({ startContainer, startOffset, endOffset }) => {
      const text = startContainer.textContent ?? "";
      return !touches(text, startOffset - 1) && !touches(text, endOffset);
    });
    if (!found) continue;
    const range = document.createRange();
    range.setStart(found.startContainer, found.startOffset + left.length);
    range.setEnd(found.startContainer, found.startOffset + left.length + wanted.length);
    return range;
  }
}
