import { useCallback, useEffect, useRef, useState } from "react";
import { callRust, type SelectionError } from "./fileInfo";
import type { Family } from "./masking";

/** Mirrors `Review` in src-tauri/src/review.rs. */
type Changed = { pages: string[]; canUndo: boolean; canRedo: boolean };

/** The real value behind each placeholder of the contract. */
export const hiddenValues = () => callRust<Record<string, string>>("hidden_values", {});

const COMMANDS = {
  /** Makes the value behind a placeholder readable everywhere. */
  show: (placeholder: string) => callRust<Changed>("show_value", { placeholder }),
  /** Hides words of the masked text everywhere. They can contain placeholders. */
  hide: (text: string, family: Family) => callRust<Changed>("hide_text", { text, family }),
  undo: () => callRust<Changed>("undo_change", {}),
  redo: () => callRust<Changed>("redo_change", {}),
};

/** What the user typed is checked after a pause this long (milliseconds). Each pause is also one step to undo. */
const PAUSE_MS = 600;

export type Review = ReturnType<typeof useReview>;

/**
 * The masked contract while the user corrects it. Rust holds the real one and its history: this keeps
 * the text on screen, sends what is typed to be checked, and takes back the pages with it hidden.
 * `alreadyReviewed`: a saved contract that the user had found right.
 */
export function useReview(masked: string[] | null, alreadyReviewed = false) {
  const [pages, setPages] = useState<string[] | null>(null);
  const [history, setHistory] = useState({ canUndo: false, canRedo: false });
  /** Something typed was not checked for personal data yet. */
  const [unchecked, setUnchecked] = useState(false);
  const [reviewed, setReviewed] = useState(alreadyReviewed);
  const [error, setError] = useState<SelectionError | null>(null);

  /** The text on screen right now, and whether Rust already has it. */
  const now = useRef<{ pages: string[]; sent: boolean }>({ pages: [], sent: true });
  const pause = useRef<number>(undefined);
  /** One command at a time, in order: each one starts from the result of the one before. */
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  /** Another contract may be in Rust by now: what still waits here is not for it. */
  const gone = useRef(false);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
    };
  }, []);

  if (masked && !pages) setPages(masked);
  useEffect(() => {
    if (masked) now.current = { pages: masked, sent: true };
    return () => clearTimeout(pause.current);
  }, [masked]);

  const take = useCallback((changed: Changed) => {
    now.current = { pages: changed.pages, sent: true };
    setPages(changed.pages);
    setHistory(changed);
    setUnchecked(false);
  }, []);

  const send = useCallback(async () => {
    const typed = now.current;
    if (typed.sent) return;
    const changed = await callRust<Changed>("edit_text", { pages: typed.pages });
    // More was typed meanwhile: it is sent at the next pause, and this answer is out of date.
    if (now.current === typed) take(changed);
  }, [take]);

  const inTurn = useCallback((work: () => Promise<void>) => {
    const done = queue.current.then(async () => {
      if (gone.current) return false;
      setError(null);
      try {
        await work();
        return true;
      } catch (refused) {
        setError(refused as SelectionError);
        return false;
      }
    });
    queue.current = done;
    return done;
  }, []);

  /** Called at each key typed in a page. */
  const edit = useCallback(
    (page: number, text: string) => {
      const pages = now.current.pages.map((before, i) => (i === page ? text : before));
      now.current = { pages, sent: false };
      setPages(pages);
      setUnchecked(true);
      setReviewed(false);
      clearTimeout(pause.current);
      pause.current = window.setTimeout(() => inTurn(send), PAUSE_MS);
    },
    [inTurn, send],
  );

  const change = useCallback(
    <K extends keyof typeof COMMANDS>(command: K, ...args: Parameters<(typeof COMMANDS)[K]>) => {
      clearTimeout(pause.current);
      return inTurn(async () => {
        await send();
        const run = COMMANDS[command] as (...args: unknown[]) => Promise<Changed>;
        take(await run(...args));
        setReviewed(false);
      });
    },
    [inTurn, send, take],
  );

  /** Waits until Rust has everything on screen. False when something was refused: `error` says why. */
  const settle = useCallback(() => {
    clearTimeout(pause.current);
    return inTurn(send);
  }, [inTurn, send]);

  return { settle, pages, ...history, unchecked, reviewed, setReviewed, error, edit, change };
}
