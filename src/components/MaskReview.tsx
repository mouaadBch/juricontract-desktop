import { Check, CircleAlert, EyeOff, Redo2, Undo2 } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { errorMessage, type SelectionError } from "../lib/fileInfo";
import { CHOICES, countPlaces, labelOf, wholeWords } from "../lib/masking";
import { hiddenValue, type Review } from "../lib/review";
import { SearchBox } from "./SearchBox";

type Props = {
  review: Review;
  /** False while the original is shown: there is nothing to correct on it. */
  active: boolean;
  /** The pages, masked ones in a PageEditor. */
  children: ReactNode;
};

/** What the user clicked on or selected, and where the small window about it opens. */
type Target = { left: number; top: number } & (
  | { placeholder: string; value: string }
  /** First a single button, then the kinds of data to choose from. */
  | { text: string; choosing: boolean }
);

/** Width of that small window, in pixels: the same as `.review-window` in App.css. */
const WINDOW_WIDTH = 352;

/**
 * The tools around the masked contract: undo, search, hide the words selected, and a small window
 * that tells what a placeholder hides and can show it again.
 */
export function MaskReview({ review, active, children }: Props) {
  const { pages, change, unchecked, reviewed } = review;
  const area = useRef<HTMLDivElement>(null);
  const opened = useRef<HTMLDivElement>(null);
  const [target, setTarget] = useState<Target | null>(null);
  const [refused, setRefused] = useState<SelectionError | null>(null);
  const error = review.error ?? refused;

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
    setRefused(null);
    try {
      setTarget({ ...place, placeholder, value: await hiddenValue(placeholder) });
    } catch (error) {
      setRefused(error as SelectionError);
    }
  }

  function openSelection() {
    const selected = selectedWords(area.current);
    setTarget(selected && { ...under(selected.place), text: selected.text, choosing: false });
    return selected !== null;
  }

  useEffect(() => {
    if (!active) return;
    function onPointerUp(event: PointerEvent) {
      const at = event.target as Element;
      if (at.closest(".review-window, .review-bar")) return;
      // The browser updates the selection just after this event.
      setTimeout(() => {
        const chip = at.closest(".hidden-value");
        if (!openSelection() && chip && area.current?.contains(chip)) openPlaceholder(chip);
      });
    }
    document.addEventListener("pointerup", onPointerUp);
    return () => document.removeEventListener("pointerup", onPointerUp);
  }, [active]);

  // The place it was about may have moved or gone.
  useEffect(() => setTarget(null), [active, pages]);

  useEffect(() => {
    if (!target) return;
    // The keyboard goes straight to the button. Not for selected words: they would lose their highlight.
    if ("placeholder" in target) opened.current?.focus({ preventScroll: true });
    const onEscape = (event: globalThis.KeyboardEvent) => event.key === "Escape" && setTarget(null);
    document.addEventListener("keydown", onEscape);
    return () => document.removeEventListener("keydown", onEscape);
  }, [target]);

  /** Before the editor gets the key. */
  function onKeyDown(event: KeyboardEvent) {
    const at = event.target as Element;
    if (!active || at.closest("input")) return;
    const chip = at.closest(".hidden-value");
    const key = event.key.toLowerCase();
    const handled = () => {
      event.preventDefault();
      event.stopPropagation();
    };
    if (chip && (key === "enter" || key === " ")) {
      handled();
      openPlaceholder(chip);
    } else if ((event.ctrlKey || event.metaKey) && (key === "z" || key === "y")) {
      handled();
      change(key === "y" || event.shiftKey ? "redo" : "undo");
    }
  }

  return (
    <div
      ref={area}
      className="review"
      onKeyDownCapture={onKeyDown}
      onKeyUp={(event) => active && event.key === "Shift" && openSelection()}
    >
      {active && pages && (
        <div className="review-bar card" role="toolbar" aria-label="Correction du texte masqué">
          <button
            type="button"
            className="button-icon"
            onClick={() => change("undo")}
            disabled={!review.canUndo && !unchecked}
            aria-label="Annuler"
            title="Annuler (Ctrl+Z)"
          >
            <Undo2 size={18} aria-hidden="true" />
          </button>
          <button
            type="button"
            className="button-icon"
            onClick={() => change("redo")}
            disabled={!review.canRedo || unchecked}
            aria-label="Rétablir"
            title="Rétablir (Ctrl+Maj+Z)"
          >
            <Redo2 size={18} aria-hidden="true" />
          </button>
          <button
            type="button"
            className="button-secondary"
            disabled={!target || !("text" in target)}
            onClick={() => setTarget((now) => now && "text" in now ? { ...now, choosing: true } : now)}
            title="Sélectionnez d'abord du texte"
          >
            <EyeOff size={16} aria-hidden="true" />
            Masquer
          </button>
          <SearchBox area={area} pages={pages} />
          <p className="review-state" role="status">
            {unchecked ? (
              "Vérification…"
            ) : reviewed ? (
              <>
                <Check className="icon" size={18} strokeWidth={3} aria-hidden="true" />
                Texte relu
              </>
            ) : null}
          </p>
          {!reviewed && (
            <button
              type="button"
              className="button-primary"
              // What was typed last may hold a name: it has to be checked first.
              disabled={unchecked}
              onClick={() => review.setReviewed(true)}
            >
              J'ai tout relu
            </button>
          )}
          {error && (
            <p className="message-error" role="alert">
              <CircleAlert className="icon" size={18} aria-hidden="true" />
              {errorMessage(error)}
            </p>
          )}
        </div>
      )}

      {children}

      {active && pages && target && (
        <div
          ref={opened}
          tabIndex={-1}
          className={"text" in target && !target.choosing ? "review-window is-small card" : "review-window card"}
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
                {labelOf(target.placeholder)} · {countPlaces(pages, target.placeholder)} fois dans le contrat
              </p>
              <button
                type="button"
                className="button-secondary"
                onClick={() => change("show", target.placeholder)}
              >
                Ne plus masquer
              </button>
            </>
          ) : target.choosing ? (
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
