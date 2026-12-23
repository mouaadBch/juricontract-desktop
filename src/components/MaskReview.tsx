import { Check, CircleAlert, Undo2 } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { errorMessage, type SelectionError } from "../lib/fileInfo";
import {
  CHOICES,
  countPlaces,
  hiddenValue,
  hideText,
  labelOf,
  showValue,
  undoCorrection,
  wholeWords,
} from "../lib/masking";

type Props = {
  /** The masked text of each page, or null while the original is shown: there is nothing to correct. */
  masked: string[] | null;
  /** Called with the new pages after each correction. */
  onMasked: (pages: string[]) => void;
  /** The pages, as PageText shows them. */
  children: ReactNode;
};

/** What the user clicked on or selected, and where the small window about it opens. */
type Target = { left: number; top: number } & ({ placeholder: string; value: string } | { text: string });

/** Width of that small window, in pixels: the same as `.review-window` in App.css. */
const WINDOW_WIDTH = 352;

/**
 * Lets the user correct the masked contract: a click on a placeholder tells what it hides and can
 * show it again; words selected in the text can be hidden. Rust makes each change on every page.
 */
export function MaskReview({ masked, onMasked, children }: Props) {
  const active = masked !== null;
  const area = useRef<HTMLDivElement>(null);
  const opened = useRef<HTMLDivElement>(null);
  const [target, setTarget] = useState<Target | null>(null);
  const [corrections, setCorrections] = useState(0);
  const [reviewed, setReviewed] = useState(false);
  const [error, setError] = useState<SelectionError | null>(null);

  /** Where to open the window for a place on the screen: under it, inside the page. */
  function under(place: DOMRect) {
    const { left, top, width } = area.current!.getBoundingClientRect();
    return {
      left: Math.max(0, Math.min(place.left - left, width - WINDOW_WIDTH)),
      top: place.bottom - top + 6,
    };
  }

  async function openPlaceholder(chip: Element) {
    const placeholder = chip.textContent ?? "";
    const place = under(chip.getBoundingClientRect());
    try {
      setTarget({ ...place, placeholder, value: await hiddenValue(placeholder) });
    } catch (refused) {
      setError(refused as SelectionError);
    }
  }

  useEffect(() => {
    if (!active) return;
    function onPointerUp(event: PointerEvent) {
      const at = event.target as Element;
      if (at.closest(".review-window")) return;
      setTarget(null);
      // The browser updates the selection just after this event.
      setTimeout(() => {
        const selected = selectedWords(area.current);
        const chip = at.closest(".hidden-value");
        if (selected) setTarget({ ...under(selected.place), text: selected.text });
        else if (chip && area.current?.contains(chip)) openPlaceholder(chip);
      });
    }
    document.addEventListener("pointerup", onPointerUp);
    return () => {
      document.removeEventListener("pointerup", onPointerUp);
      setTarget(null);
    };
  }, [active]);

  useEffect(() => {
    if (!target) return;
    // The keyboard goes straight to the button. Not for selected words: they would lose their highlight.
    if ("placeholder" in target) opened.current?.focus({ preventScroll: true });
    const onEscape = (event: globalThis.KeyboardEvent) => event.key === "Escape" && setTarget(null);
    document.addEventListener("keydown", onEscape);
    return () => document.removeEventListener("keydown", onEscape);
  }, [target]);

  async function correct(change: () => Promise<string[]>, step: 1 | -1) {
    setTarget(null);
    setError(null);
    try {
      onMasked(await change());
      setCorrections((count) => count + step);
      setReviewed(false);
      getSelection()?.removeAllRanges();
    } catch (refused) {
      setError(refused as SelectionError);
    }
  }

  function onKeyDown(event: KeyboardEvent) {
    const chip = (event.target as Element).closest(".hidden-value");
    if (chip && (event.key === "Enter" || event.key === " ")) {
      event.preventDefault();
      openPlaceholder(chip);
    }
  }

  return (
    <div ref={area} className="review" onKeyDown={onKeyDown}>
      {children}

      {masked && target && (
        <div
          ref={opened}
          tabIndex={-1}
          className="review-window card"
          role="dialog"
          aria-label="Corriger le masquage"
          style={{ left: target.left, top: target.top }}
        >
          {"placeholder" in target ? (
            <>
              <p className="review-value" dir="auto">
                {target.value}
              </p>
              <p className="review-detail">
                {labelOf(target.placeholder)} · {places(countPlaces(masked, target.placeholder))}
              </p>
              <button
                type="button"
                className="button-secondary"
                onClick={() => correct(() => showValue(target.placeholder), 1)}
              >
                Ne plus masquer
              </button>
            </>
          ) : (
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
                    onClick={() => correct(() => hideText(target.text, family), 1)}
                  >
                    {labelOf(family)}
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
      )}

      {active && (
        <div className="review-bar card">
          {error && (
            <p className="message-error" role="alert">
              <CircleAlert className="icon" size={18} aria-hidden="true" />
              {errorMessage(error)}
            </p>
          )}
          <p className="review-state" role="status">
            {reviewed ? (
              <>
                <Check className="icon" size={18} strokeWidth={3} aria-hidden="true" />
                Texte relu
              </>
            ) : corrections > 0 ? (
              `${corrections} correction${corrections > 1 ? "s" : ""}`
            ) : (
              "Relisez le texte jusqu'à la fin"
            )}
          </p>
          {corrections > 0 && (
            <button type="button" className="button-secondary" onClick={() => correct(undoCorrection, -1)}>
              <Undo2 size={16} aria-hidden="true" />
              Annuler la dernière
            </button>
          )}
          {!reviewed && (
            <button type="button" className="button-primary" onClick={() => setReviewed(true)}>
              J'ai tout relu
            </button>
          )}
        </div>
      )}
    </div>
  );
}

const places = (count: number) => (count > 1 ? `${count} fois dans le contrat` : "1 fois dans le contrat");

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
