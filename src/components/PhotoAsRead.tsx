import { type CSSProperties, useState } from "react";
import { loadPhotoAsRead, type PhotoView } from "../lib/extraction";
import { turn } from "../lib/turn";
import { useImageUrl } from "../lib/useImageUrl";

type Props = {
  /** Page number, from 0. */
  page: number;
  photo: PhotoView;
  /** Loads the page as the user gave it, as a URL for an <img>. */
  loadOriginal: () => Promise<string>;
  /** The line under the mouse, here or in the text, by its place in `photo.lines`. */
  pointed: number | null;
  onPoint: (line: number | null) => void;
};

const CLEANING_LABELS: Record<PhotoView["cleaning"], string> = {
  none: "Image nette : lue telle quelle.",
  light: "Image nettoyée avant lecture : ombres atténuées.",
  flatAndLight: "Image nettoyée avant lecture : page mise à plat, ombres atténuées.",
};

/**
 * The picture the OCR really read, with a frame around each line it found: a part of the page with no
 * frame was not read. A slider uncovers the photo the user gave, to compare.
 */
export function PhotoAsRead({ page, photo, loadOriginal, pointed, onPoint }: Props) {
  /** Share of the clean picture shown, in percent; the rest shows the original. */
  const [shown, setShown] = useState(100);
  // The original is only loaded the first time it is asked for.
  const [wanted, setWanted] = useState(false);
  const asRead = useImageUrl(() => loadPhotoAsRead(page), `read-${page}`);
  const original = useImageUrl(wanted ? loadOriginal : null, `original-${page}`);

  const comparing = shown < 100;
  const count = (trust: string) => photo.lines.filter((l) => l.trust === trust).length;

  return (
    <figure className="photo">
      <div className="photo-page" style={{ "--ratio": photo.width / photo.height } as CSSProperties}>
        {asRead.failed || (comparing && original.failed) ? (
          <p className="message-error">Impossible d'afficher cette image.</p>
        ) : (
          <>
            {original.url && <img src={original.url} alt="Image d'origine" />}
            {asRead.url && (
              <img
                src={asRead.url}
                alt="Image lue par l'application"
                // Until the original is there, uncovering it would show nothing.
                style={original.url ? { clipPath: `inset(0 ${100 - shown}% 0 0)` } : undefined}
              />
            )}
            {/* The frames belong to the clean picture: they would be misplaced on the original. */}
            {asRead.url && !comparing && (
              <svg viewBox={`0 0 ${photo.width} ${photo.height}`} aria-hidden="true">
                {photo.lines.map((line, i) => (
                  <polygon
                    key={i}
                    className={`line-${line.trust}${i === pointed ? " is-pointed" : ""}`}
                    style={{ animationDelay: `${turn(i, photo.lines.length)}ms` }}
                    points={line.corners.map((c) => c.join(",")).join(" ")}
                    onMouseEnter={() => onPoint(i)}
                    onMouseLeave={() => onPoint(null)}
                  />
                ))}
              </svg>
            )}
          </>
        )}
      </div>

      {photo.cleaning !== "none" && (
        <label className="photo-compare">
          Avant
          <input
            type="range"
            min={0}
            max={100}
            value={shown}
            aria-label="Comparer l'image d'origine et l'image nettoyée"
            onPointerDown={() => setWanted(true)}
            onChange={(e) => {
              setWanted(true);
              setShown(Number(e.target.value));
            }}
          />
          Après
        </label>
      )}

      <figcaption className="photo-caption">
        {CLEANING_LABELS[photo.cleaning]}
        <span className="photo-legend">
          <Legend trust="good" label={["ligne lue", "lignes lues"]} count={count("good")} />
          <Legend trust="check" label={["ligne à vérifier", "lignes à vérifier"]} count={count("check")} />
          <Legend trust="unread" label={["ligne non lue", "lignes non lues"]} count={count("unread")} />
        </span>
        Une zone sans cadre n'a pas été lue. Même une ligne lue peut contenir une erreur.
      </figcaption>
    </figure>
  );
}

function Legend({ trust, label, count }: { trust: string; label: [string, string]; count: number }) {
  if (count === 0) return null;
  return (
    <span className={`legend legend-${trust}`}>
      {count} {label[count > 1 ? 1 : 0]}
    </span>
  );
}
