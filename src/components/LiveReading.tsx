import { Check, ShieldCheck } from "lucide-react";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { loadPhotoAsRead, type LivePage } from "../lib/extraction";
import { loadPageUrl, type FileInfo } from "../lib/fileInfo";
import { turn } from "../lib/turn";
import { useImageUrl } from "../lib/useImageUrl";
import { ReadingSteps } from "./ReadingSteps";

type Props = {
  files: FileInfo[];
  /** Null until the first message, and for stored text (DOCX, digital PDF), which sends none. */
  live: LivePage | null;
};

/** How long the original is presented, then covered by the clean picture, and the frames appear (milliseconds). */
const ORIGINAL_MS = 700;
const REVEAL_MS = 800;
const FRAMES_MS = 600;
/** The show is shorter from the second page on. */
const NEXT_PAGES = 0.4;
/** Width of a page in the strip of pages, in pixels, drawn at twice its size for sharp screens. */
const THUMB_WIDTH = 88;

const PRIVATE_NOTE = (
  <p className="live-private">
    <ShieldCheck className="icon" size={16} aria-hidden="true" />
    Tout se passe sur cet ordinateur, sans internet.
  </p>
);

/**
 * Shows the user what happens to their picture while it is read. Each stage starts when Rust has
 * really done the work, and the animations never hold the reading back: it goes on behind them.
 */
export function LiveReading({ files, live }: Props) {
  const [thumbs, setThumbs] = useState<Record<number, string>>({});
  const [firstPage, setFirstPage] = useState<number | null>(null);
  if (live && firstPage === null) setFirstPage(live.page);

  const section = useRef<HTMLElement>(null);
  const started = live !== null;
  useEffect(() => {
    if (started) section.current?.scrollIntoView({ block: "start" });
  }, [started]);

  if (!live) {
    return (
      <section className="live is-simple card" role="status">
        <p className="live-title">Lecture du document…</p>
        <progress className="live-bar" aria-label="Lecture du document" />
        {PRIVATE_NOTE}
      </section>
    );
  }

  const { page, pages } = live;
  return (
    <section ref={section} className={pages > 1 ? "live has-pages" : "live"} aria-label="Lecture en cours">
      {pages > 1 && <PageStrip page={page} pages={pages} thumbs={thumbs} />}
      <PageShow
        key={page}
        files={files}
        live={live}
        pace={page === (firstPage ?? page) ? 1 : NEXT_PAGES}
        onPicture={(picture) => setThumbs((now) => ({ ...now, [page]: thumbnail(picture) }))}
      />
      {PRIVATE_NOTE}
    </section>
  );
}

type PageShowProps = {
  files: FileInfo[];
  live: LivePage;
  /** 1 for the full show, less for a shorter one. */
  pace: number;
  /** Called with the clean picture once it is on screen. */
  onPicture: (picture: HTMLImageElement) => void;
};

function PageShow({ files, live, pace, onPicture }: PageShowProps) {
  const { page, picture, lines, done, total } = live;
  const original = useImageUrl(() => loadPageUrl(files, page), `original-${page}`);
  const clean = useImageUrl(picture ? () => loadPhotoAsRead(page) : null, `clean-${page}`);
  const [originalRatio, setOriginalRatio] = useState<number | null>(null);
  const [cleanShown, setCleanShown] = useState(false);

  const presented = useAfter(originalRatio !== null, ORIGINAL_MS * pace);
  // A clear scan is read as it is: there is no "before and after" to show.
  const wipes = picture !== null && picture.cleaning !== "none";
  const revealed = useAfter(cleanShown, wipes ? REVEAL_MS * pace : 0);
  const framed = useAfter(revealed && lines !== null, FRAMES_MS * pace);
  const stage = framed ? 3 : revealed ? 2 : presented || cleanShown ? 1 : 0;

  const read = lines?.filter((l) => l.text !== null).length ?? 0;
  const [title, detail] = [
    ["Votre image", files[page]?.name ?? files[0].name],
    ["Nettoyage de l'image", wipes ? "ombres atténuées, page remise à plat" : "à la recherche d'ombres et de plis"],
    ["Recherche des lignes", lines ? `${lines.length} trouvées` : "où se trouve le texte sur la page"],
    ["Lecture du texte", `${read} lignes sur ${lines?.length ?? 0}, en arabe et en français`],
  ][stage];

  const ratio = picture ? picture.width / picture.height : (originalRatio ?? 1 / Math.SQRT2);

  return (
    <>
      <ReadingSteps current={stage} share={stage === 3 && total > 0 ? done / total : null} />
      <p className="live-title">
        <span role="status">{title}</span>
        <span className="live-detail" dir="auto">
          {detail}
        </span>
      </p>
      <div className={stage === 3 ? "live-work is-open" : "live-work"}>
        <div className="live-page" style={{ "--ratio": ratio, "--reveal": `${REVEAL_MS * pace}ms` } as CSSProperties}>
          {original.url && (
            <img
              src={original.url}
              alt="Image d'origine"
              onLoad={(e) => setOriginalRatio(e.currentTarget.naturalWidth / e.currentTarget.naturalHeight)}
            />
          )}
          {!cleanShown && <span className="live-light" />}
          {clean.url && (
            <img
              src={clean.url}
              alt="Image nettoyée"
              className={wipes ? (cleanShown ? "live-clean is-wiping" : "live-clean") : undefined}
              onLoad={(e) => {
                setCleanShown(true);
                onPicture(e.currentTarget);
              }}
            />
          )}
          {cleanShown && wipes && !revealed && <span className="live-edge" />}
          {revealed && picture && lines && (
            <svg viewBox={`0 0 ${picture.width} ${picture.height}`} aria-hidden="true">
              {lines.map((line, i) => (
                <polygon
                  key={i}
                  className={line.text === null ? "live-frame" : "live-frame is-read"}
                  style={{ animationDelay: `${turn(i, lines.length) * pace}ms` }}
                  points={line.corners.map((c) => c.join(",")).join(" ")}
                />
              ))}
            </svg>
          )}
        </div>
        <LiveText lines={stage === 3 ? lines : null} />
      </div>
    </>
  );
}

/** The lines already read, following the last one as they arrive. */
function LiveText({ lines }: { lines: LivePage["lines"] }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [lines]);
  return (
    <div className="live-text">
      <div ref={box} className="card">
        {lines?.map((line, i) =>
          line.text ? (
            <p key={i} dir="auto">
              {line.text}
            </p>
          ) : null,
        )}
      </div>
    </div>
  );
}

/** Every page of the contract: those done with their picture, the one being read, and the next ones. */
function PageStrip({ page, pages, thumbs }: { page: number; pages: number; thumbs: Record<number, string> }) {
  const current = useRef<HTMLLIElement>(null);
  useEffect(() => {
    current.current?.scrollIntoView({ block: "nearest", inline: "center" });
  }, [page]);
  return (
    <div className="pages">
      <p className="pages-count" role="status">
        Page {page + 1} sur {pages}
      </p>
      <ol>
        {Array.from({ length: pages }, (_, i) => (
          <li
            key={i}
            ref={i === page ? current : undefined}
            className={i < page ? "is-done" : i === page ? "is-current" : undefined}
            aria-label={`Page ${i + 1}${i < page ? ", lue" : i === page ? ", en cours" : ""}`}
          >
            {thumbs[i] && <img src={thumbs[i]} alt="" />}
            <span>{i < page ? <Check size={14} strokeWidth={3} aria-hidden="true" /> : i + 1}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}

/** Becomes true `delay` milliseconds after `ready` does, at once when the user wants no animations. */
function useAfter(ready: boolean, delay: number): boolean {
  const [passed, setPassed] = useState(false);
  useEffect(() => {
    if (!ready) return;
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const timer = setTimeout(() => setPassed(true), calm ? 0 : delay);
    return () => clearTimeout(timer);
  }, [ready, delay]);
  return passed;
}

/** A small copy, so that a long contract doesn't keep all its full-size pictures in memory. */
function thumbnail(picture: HTMLImageElement): string {
  const canvas = document.createElement("canvas");
  canvas.width = THUMB_WIDTH;
  canvas.height = Math.round((THUMB_WIDTH * picture.naturalHeight) / picture.naturalWidth);
  canvas.getContext("2d")?.drawImage(picture, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", 0.8);
}
