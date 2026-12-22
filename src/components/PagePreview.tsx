import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, type SelectionError } from "../lib/fileInfo";

/** What the preview shows: a number of pages, each loaded on demand as an image URL. */
export type PreviewSource = {
  pageCount: number;
  startPage: number;
  /** Title for a page (the file name, or the photo's name for photographed pages). */
  title: (index: number) => string;
  /** Returns an object URL for the page; the preview revokes it when it closes. */
  loadPage: (index: number) => Promise<string>;
  /** Shown as a secondary button when set (PDF: open in the default reader). */
  openExternal?: () => void;
};

type Props = {
  source: PreviewSource;
  onClose: () => void;
};

/**
 * Full-window preview with previous/next arrows.
 * Keys: ← and → change page, Escape closes. A click outside the page closes too.
 * Pages already seen are kept until the preview closes, so going back is instant.
 */
export function PagePreview({ source, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const cache = useRef(new Map<number, string>());
  const [index, setIndex] = useState(source.startPage);
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState<SelectionError | null>(null);

  const open = useRef(true);

  useEffect(() => {
    dialog.current?.showModal();
    open.current = true;
    const urls = cache.current;
    return () => {
      open.current = false;
      urls.forEach((u) => URL.revokeObjectURL(u));
      urls.clear();
    };
  }, []);

  useEffect(() => {
    let current = true;
    const cached = cache.current.get(index);
    setError(null);
    setUrl(cached ?? null);
    if (cached) return;
    source
      .loadPage(index)
      .then((loaded) => {
        // A page that arrives after the preview closed is freed at once.
        if (!open.current) return URL.revokeObjectURL(loaded);
        cache.current.set(index, loaded);
        if (current) setUrl(loaded);
      })
      .catch((e) => current && setError(e as SelectionError));
    return () => {
      current = false;
    };
  }, [index, source]);

  const go = useCallback(
    (step: number) => setIndex((i) => Math.min(Math.max(i + step, 0), source.pageCount - 1)),
    [source.pageCount],
  );

  const many = source.pageCount > 1;

  return (
    <dialog
      ref={dialog}
      className="preview"
      aria-label={source.title(index)}
      onClose={onClose}
      onClick={(event) => {
        if (event.target === dialog.current) dialog.current?.close();
      }}
      onKeyDown={(event) => {
        if (event.key === "ArrowLeft") go(-1);
        if (event.key === "ArrowRight") go(1);
      }}
    >
      <div className="preview-bar">
        <p className="preview-title" dir="auto">
          {source.title(index)}
        </p>
        {source.openExternal && (
          <button type="button" className="button-secondary" onClick={source.openExternal}>
            Ouvrir dans l'application par défaut
          </button>
        )}
        <button type="button" className="button-icon" onClick={() => dialog.current?.close()} aria-label="Fermer">
          ✕
        </button>
      </div>

      <div className="preview-body">
        {many && (
          <button
            type="button"
            className="preview-arrow"
            onClick={() => go(-1)}
            disabled={index === 0}
            aria-label="Page précédente"
          >
            ‹
          </button>
        )}
        <div className="preview-page">
          {error ? (
            <p className="message-error" role="alert" dir="auto">
              {errorMessage(error)}
            </p>
          ) : url ? (
            <img src={url} alt={source.title(index)} className="preview-image" />
          ) : (
            <p className="preview-loading">Chargement…</p>
          )}
        </div>
        {many && (
          <button
            type="button"
            className="preview-arrow"
            onClick={() => go(1)}
            disabled={index === source.pageCount - 1}
            aria-label="Page suivante"
          >
            ›
          </button>
        )}
      </div>

      {many && (
        <p className="preview-counter">
          Page {index + 1} / {source.pageCount}
        </p>
      )}
    </dialog>
  );
}
