import { type RefObject, useEffect, useRef, useState } from "react";
import type { Extraction, PhotoView } from "../lib/extraction";
import { loadPageUrl, type FileInfo } from "../lib/fileInfo";
import type { Review } from "../lib/review";
import { turn } from "../lib/turn";
import { useImageUrl } from "../lib/useImageUrl";
import { MaskSelection } from "./MaskSelection";
import { PageEditor } from "./PageEditor";
import { PhotoAsRead } from "./PhotoAsRead";

/** A line of the picture of a page, both counted from 0. */
export type Line = { page: number; line: number };

type Props = {
  area: RefObject<HTMLDivElement | null>;
  extraction: Extraction;
  review: Review;
  /** The masked text, to edit. If not, the text as it was read. */
  masked: boolean;
  files: FileInfo[];
  /** The picture of each page is shown next to its text. */
  picture: boolean;
  /** The line to point at. */
  line: Line | null;
  /** A placeholder was clicked. */
  onChip: (chip: Element) => void;
};

/** The contract, page after page: each one a sheet of paper, with its picture beside. */
export function ContractPages({ area, extraction, review, masked, files, picture, line, onChip }: Props) {
  const { pages, direction } = extraction;
  /** The line under the mouse, in a picture or in the text as it was read. */
  const [pointed, setPointed] = useState<Line | null>(null);
  const shown = masked ? review.pages : null;

  return (
    <MaskSelection area={area} review={review} active={shown !== null} onChip={onChip}>
      {pages.map(({ photo, text }, page) => {
        const now = pointed ?? line;
        const here = now?.page === page ? now.line : null;
        const point = (line: number | null) => setPointed(line === null ? null : { page, line });
        const side = photo ? (mostlyArabic(photo) ? "rtl" : "ltr") : direction;
        return (
          <article key={page} data-page={page} className={picture ? "page has-picture" : "page"}>
            {picture &&
              (photo ? (
                <PhotoAsRead
                  page={page}
                  photo={photo}
                  loadOriginal={() => loadPageUrl(files, page)}
                  pointed={here}
                  onPoint={point}
                />
              ) : files[0].kind === "pdf" ? (
                <OriginalPage files={files} page={page} />
              ) : null)}
            <div className="sheet">
              {shown ? (
                <PageEditor page={page} text={shown[page]} direction={side} onEdit={review.edit} />
              ) : photo?.lines.some(({ trust }) => trust !== "unread") ? (
                <ReadLines photo={photo} direction={side} pointed={here} onPoint={point} />
              ) : (
                <PageText text={photo ? "" : text} direction={side} />
              )}
              {pages.length > 1 && (
                <p className="sheet-number">
                  Page {page + 1} sur {pages.length}
                </p>
              )}
            </div>
          </article>
        );
      })}
    </MaskSelection>
  );
}

/** A page of a digital PDF. Drawn when it comes into view: a contract can have a lot of them. */
function OriginalPage({ files, page }: { files: FileInfo[]; page: number }) {
  const figure = useRef<HTMLElement>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => entry.isIntersecting && setSeen(true));
    if (figure.current) observer.observe(figure.current);
    return () => observer.disconnect();
  }, []);
  const { url, failed } = useImageUrl(seen ? () => loadPageUrl(files, page) : null, `page-${page}`);
  return (
    <figure ref={figure} className="photo">
      {failed ? (
        <p className="message-error">Impossible d'afficher cette page.</p>
      ) : url ? (
        <img className="photo-plain" src={url} alt={`Page ${page + 1} du fichier d'origine`} />
      ) : (
        <div className="photo-plain is-empty" />
      )}
    </figure>
  );
}

type ReadLinesProps = {
  photo: PhotoView;
  direction: "rtl" | "ltr";
  pointed: number | null;
  onPoint: (line: number | null) => void;
};

/** The lines as they were read: pointing at one shows it on the picture. */
function ReadLines({ photo, direction, pointed, onPoint }: ReadLinesProps) {
  return (
    <ul className="read-lines extracted-text" dir={direction}>
      {photo.lines.map((line, i) =>
        line.trust === "unread" ? null : (
          <li
            key={i}
            className={`is-${line.trust}${i === pointed ? " is-pointed" : ""}`}
            style={{ animationDelay: `${turn(i, photo.lines.length)}ms` }}
            onMouseEnter={() => onPoint(i)}
            onMouseLeave={() => onPoint(null)}
          >
            <span dir="auto">{line.text}</span>
            {line.trust === "check" && <span className="visually-hidden"> (à vérifier)</span>}
          </li>
        ),
      )}
    </ul>
  );
}

/** A page can be in the other language than the rest of the contract. */
function mostlyArabic(photo: PhotoView): boolean {
  const text = photo.lines.map((l) => l.text).join("");
  const count = (letters: RegExp) => text.match(letters)?.length ?? 0;
  return count(/\p{Script=Arabic}/gu) > count(/\p{Script=Latin}/gu);
}

/** The text as it was read. Each paragraph takes its own direction, as in PageEditor. */
function PageText({ text, direction }: { text: string; direction: Extraction["direction"] }) {
  const paragraphs = text.split("\n").filter((paragraph) => paragraph.trim());
  if (paragraphs.length === 0) return <p className="quiet">Aucun texte trouvé sur cette page.</p>;
  return (
    <div className="extracted-text" dir={direction} lang={direction === "rtl" ? "ar" : "fr"}>
      {paragraphs.map((paragraph, i) => (
        <p key={i} dir={/\p{L}/u.test(paragraph) ? "auto" : undefined}>
          {paragraph}
        </p>
      ))}
    </div>
  );
}
