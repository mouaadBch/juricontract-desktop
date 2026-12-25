import { EyeOff } from "lucide-react";
import { type KeyboardEvent, type ReactNode, type RefObject, useEffect, useRef, useState } from "react";
import { CHOICES, labelOf, wholeWords } from "../lib/masking";
import type { Review } from "../lib/review";

type Props = {
  /** Around the pages. */
  area: RefObject<HTMLDivElement | null>;
  review: Review;
  /** False while the original is shown: there is nothing to correct on it. */
  active: boolean;
  /** A placeholder was clicked, or opened with the keyboard. */
  onChip: (chip: Element) => void;
  /** The pages, masked ones in a PageEditor. */
  children: ReactNode;
};

/** The words selected, and where the small window about them opens: a button, then the kinds of data. */
type Target = { left: number; top: number; text: string; choosing: boolean };

/** Width of that small window, in pixels: the same as `.review-window` in App.css. */
const WINDOW_WIDTH = 352;

/** Around the masked contract: hides the words selected, and tells which placeholder is clicked. */
export function MaskSelection({ area, review, active, onChip, children }: Props) {
  const { pages, change } = review;
  const [target, setTarget] = useState<Target | null>(null);
  const latest = useRef(onChip);
  latest.current = onChip;

  /** Where to open the window for a place on the screen: under it, inside the page. */
  function under(place: DOMRect) {
    const { left, top, width } = area.current!.getBoundingClientRect();
    return {
      left: Math.max(0, Math.min(place.left - left, width - WINDOW_WIDTH)),
      top: place.bottom - top + 6,
    };
  }

  function openSelection() {
    const selected = selectedWords(area.current);
    setTarget(selected && { ...under(selected.place), text: selected.text, choosing: false });
    return selected !== null;
  }

  useEffect(() => {
    if (!active) return;
    /** A selection can end outside the text, but it starts in it. */
    let started = false;
    function onPointerDown(event: PointerEvent) {
      const at = event.target as Element;
      if (at.closest(".review-window")) return;
      started = area.current?.contains(at) ?? false;
      if (!started) setTarget(null);
    }
    function onPointerUp(event: PointerEvent) {
      const at = event.target as Element;
      if (!started || at.closest(".review-window")) return;
      // The browser updates the selection just after this event.
      setTimeout(() => {
        const chip = at.closest(".hidden-value");
        if (!openSelection() && chip && area.current?.contains(chip)) latest.current(chip);
      });
    }
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("pointerup", onPointerUp);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("pointerup", onPointerUp);
    };
  }, [active, area]);

  // The place it was about may have moved or gone.
  useEffect(() => setTarget(null), [active, pages]);

  useEffect(() => {
    if (!target) return;
    const onEscape = (event: globalThis.KeyboardEvent) => event.key === "Escape" && setTarget(null);
    document.addEventListener("keydown", onEscape);
    return () => document.removeEventListener("keydown", onEscape);
  }, [target]);

  /** Before the editor gets the key. */
  function onKeyDown(event: KeyboardEvent) {
    const chip = (event.target as Element).closest(".hidden-value");
    if (!active || !chip || (event.key !== "Enter" && event.key !== " ")) return;
    event.preventDefault();
    event.stopPropagation();
    onChip(chip);
  }

  return (
    <div
      ref={area}
      className="pages"
      onKeyDownCapture={onKeyDown}
      onKeyUp={(event) => active && event.key === "Shift" && openSelection()}
    >
      {children}

      {active && target && (
        <div
          className={target.choosing ? "review-window card" : "review-window is-small card"}
          role="dialog"
          aria-label="Masquer la sélection"
          style={{ left: target.left, top: target.top }}
        >
          {target.choosing ? (
            <>
              <p className="review-value" dir="auto">
                {target.text}
              </p>
              <p className="review-detail">Masquer partout comme :</p>
              <div className="review-choices">
                {CHOICES.map((family) => (
                  <button
                    key={family}
                    type="button"
                    className="button-secondary"
                    onClick={() => change("hide", target.text, family)}
                  >
                    {labelOf(family)}
                  </button>
                ))}
              </div>
            </>
          ) : (
            <button
              type="button"
              className="button-secondary"
              onClick={() => setTarget({ ...target, choosing: true })}
            >
              <EyeOff size={16} aria-hidden="true" />
              Masquer
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** The whole words and placeholders the user selected in a paragraph of `area`, if any. */
function selectedWords(area: Element | null): { text: string; place: DOMRect } | null {
  const selection = getSelection();
  if (!area || !selection || selection.isCollapsed) return null;
  const range = selection.getRangeAt(0);
  const { startContainer } = range;
  const element = startContainer instanceof Element ? startContainer : startContainer.parentElement;
  const paragraph = element?.closest(".extracted-text p");
  if (!paragraph || !area.contains(paragraph)) return null;

  // The position of the selection in the paragraph, counted in characters. What goes on in the next
  // paragraphs is left out: a triple click also takes the start of the next one.
  const lengthTo = (container: Node, offset: number) => {
    const before = document.createRange();
    before.selectNodeContents(paragraph);
    before.setEnd(container, offset);
    return before.toString().length;
  };
  const words = paragraph.textContent ?? "";
  const start = lengthTo(range.startContainer, range.startOffset);
  const end = paragraph.contains(range.endContainer) ? lengthTo(range.endContainer, range.endOffset) : words.length;
  const text = wholeWords(words, start, end);
  return text ? { text, place: range.getBoundingClientRect() } : null;
}
