import { useEffect, useState } from "react";
import { loadPhotoAsRead, type PhotoView } from "../lib/extraction";

type Props = {
  /** Page number, from 0. */
  page: number;
  photo: PhotoView;
  /** Loads the page as the user gave it, as a URL for an <img>. */
  loadOriginal: () => Promise<string>;
};

const CLEANING_LABELS: Record<PhotoView["cleaning"], string> = {
  none: "Image nette : lue telle quelle.",
  light: "Image nettoyée avant lecture : ombres atténuées.",
  flatAndLight: "Image nettoyée avant lecture : page mise à plat, ombres atténuées.",
};

/**
 * The picture the OCR really read, with a frame around each line it found: a part of the page with no
 * frame was not read. The user can compare with the photo or the page they gave.
 */
export function PhotoAsRead({ page, photo, loadOriginal }: Props) {
  const [showOriginal, setShowOriginal] = useState(false);
  const [showFrames, setShowFrames] = useState(true);
  const asRead = useImageUrl(() => loadPhotoAsRead(page), `read-${page}`);
  // The original is only loaded the first time it is asked for.
  const [wanted, setWanted] = useState(false);
  const original = useImageUrl(wanted ? loadOriginal : null, `original-${page}`);

  const shown = showOriginal ? original : asRead;
  const count = (trust: string) => photo.lines.filter((l) => l.trust === trust).length;

  return (
    <figure className="photo">
      <div className="photo-bar">
        <div className="photo-tabs" role="group" aria-label="Image affichée">
          <button type="button" aria-pressed={!showOriginal} onClick={() => setShowOriginal(false)}>
            Image lue
          </button>
          <button
            type="button"
            aria-pressed={showOriginal}
            onClick={() => {
              setWanted(true);
              setShowOriginal(true);
            }}
          >
            Image d'origine
          </button>
        </div>
        {!showOriginal && (
          <label className="photo-frames">
            <input type="checkbox" checked={showFrames} onChange={(e) => setShowFrames(e.target.checked)} />
            Lignes lues
          </label>
        )}
      </div>

      <div className="photo-page">
        {shown.failed ? (
          <p className="message-error">Impossible d'afficher cette image.</p>
        ) : shown.url ? (
          <>
            <img src={shown.url} alt={showOriginal ? "Image d'origine" : "Image lue par l'application"} />
            {!showOriginal && showFrames && (
              <svg viewBox={`0 0 ${photo.width} ${photo.height}`} aria-hidden="true">
                {photo.lines.map((line, i) => (
                  <polygon key={i} className={`line-${line.trust}`} points={line.corners.map((c) => c.join(",")).join(" ")}>
                    <title>{line.text || "Rien n'a pu être lu ici"}</title>
                  </polygon>
                ))}
              </svg>
            )}
          </>
        ) : (
          <p className="preview-loading">Chargement…</p>
        )}
      </div>

      <figcaption className="photo-caption">
        {CLEANING_LABELS[photo.cleaning]}
        {!showOriginal && showFrames && (
          <>
            <span className="photo-legend">
              <Legend trust="good" label="lues" count={count("good")} />
              <Legend trust="check" label="à vérifier" count={count("check")} />
              <Legend trust="unread" label="non lues" count={count("unread")} />
            </span>
            Une zone sans cadre n'a pas été lue. Survolez un cadre pour voir le texte lu.
          </>
        )}
      </figcaption>
    </figure>
  );
}

function Legend({ trust, label, count }: { trust: string; label: string; count: number }) {
  if (count === 0) return null;
  return (
    <span className={`legend legend-${trust}`}>
      {count} {label}
    </span>
  );
}

/** Loads an image when `load` is set, and frees it when the component goes away or `key` changes. */
function useImageUrl(load: (() => Promise<string>) | null, key: string) {
  const [state, setState] = useState<{ url: string | null; failed: boolean }>({ url: null, failed: false });
  const wanted = load !== null;

  useEffect(() => {
    if (!load) return;
    let mounted = true;
    let loaded: string | null = null;
    load()
      .then((url) => {
        if (!mounted) return URL.revokeObjectURL(url);
        loaded = url;
        setState({ url, failed: false });
      })
      .catch(() => mounted && setState({ url: null, failed: true }));
    return () => {
      mounted = false;
      if (loaded) URL.revokeObjectURL(loaded);
      setState({ url: null, failed: false });
    };
    // `load` is a new function at each render; `key` says when the image really changes.
  }, [key, wanted]);

  return state;
}
