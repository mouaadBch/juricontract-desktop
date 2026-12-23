import { useEffect, useRef, useState } from "react";
import type { ExtractedPage, Extraction, PhotoView } from "../lib/extraction";
import { loadPageUrl, type FileInfo } from "../lib/fileInfo";
import { turn } from "../lib/turn";
import { PhotoAsRead } from "./PhotoAsRead";
import { ReadingSteps } from "./ReadingSteps";

type Props = {
  extraction: Extraction;
  /** The files read: for photos, one per page. */
  files: FileInfo[];
};

/**
 * The text read from the contract, page by page. A photo or a scanned page is shown next to its text,
 * so they can be compared. Each paragraph takes its own direction (`dir="auto"`, from its first letter), so Arabic
 * reads right to left and French left to right, even in a contract that mixes both.
 */
export function ExtractedText({ extraction, files }: Props) {
  const { pages, direction } = extraction;
  const hasPhotos = pages.some((p) => p.photo);
  const small = pages.flatMap((p, i) => (p.tooSmall ? [i + 1] : []));

  // The text appears under the list of files: bring it into view as soon as it is ready.
  const section = useRef<HTMLElement>(null);
  useEffect(() => {
    section.current?.scrollIntoView({ block: "start" });
  }, []);

  return (
    <section ref={section} className="extracted" aria-label="Texte du contrat">
      {hasPhotos && <ReadingSteps current={5} share={null} />}
      <p className="live-title">
        Texte prêt
        <span className="live-detail">
          {pages.length} {pages.length > 1 ? "pages lues" : "page lue"}
          {hasPhotos && " · passez la souris sur une ligne pour la retrouver sur l'image"}
        </span>
      </p>
      {pages.some((p) => p.photo && p.text) && (
        <p className="extracted-ocr">
          Texte lu sur image : vérifiez les noms et les numéros, des erreurs de lecture sont possibles.
        </p>
      )}
      {small.length > 0 && (
        <p className="message-error" role="status">
          {pages.length === 1
            ? "Image trop petite pour une lecture fiable."
            : `${small.length > 1 ? "Images trop petites" : "Image trop petite"} pour une lecture fiable : ${small.length > 1 ? "pages" : "page"} ${small.join(", ")}.`}{" "}
          Utilisez si possible une photo plus nette ou un scan.
        </p>
      )}

      {pages.map((page, index) => (
        <article key={index} className={page.photo ? "extracted-page card has-photo" : "extracted-page card"}>
          {pages.length > 1 && <h3 className="extracted-page-title">Page {index + 1}</h3>}
          {page.photo ? (
            <PhotoAndLines page={index} photo={page.photo} files={files} />
          ) : (
            <StoredText page={page} direction={direction} />
          )}
        </article>
      ))}
    </section>
  );
}

type PhotoAndLinesProps = {
  page: number;
  photo: PhotoView;
  files: FileInfo[];
};

/**
 * The picture and its lines of text: pointing at one shows the other. They open one after the other,
 * because a short page is read too fast for its lines to be seen on the live screen.
 */
function PhotoAndLines({ page, photo, files }: PhotoAndLinesProps) {
  const [pointed, setPointed] = useState<number | null>(null);
  return (
    <>
      <PhotoAsRead
        page={page}
        photo={photo}
        loadOriginal={() => loadPageUrl(files, page)}
        pointed={pointed}
        onPoint={setPointed}
      />
      {photo.lines.every((line) => line.trust === "unread") && NO_TEXT}
      <ul className="read-lines" dir={mostlyArabic(photo) ? "rtl" : "ltr"}>
        {photo.lines.map((line, i) =>
          line.trust === "unread" ? null : (
            <li
              key={i}
              className={`is-${line.trust}${i === pointed ? " is-pointed" : ""}`}
              style={{ animationDelay: `${turn(i, photo.lines.length)}ms` }}
              onMouseEnter={() => setPointed(i)}
              onMouseLeave={() => setPointed(null)}
            >
              <span dir="auto">{line.text}</span>
              {line.trust === "check" && <span className="visually-hidden"> (à vérifier)</span>}
            </li>
          ),
        )}
      </ul>
    </>
  );
}

/** A page can be in the other language than the rest of the contract. */
function mostlyArabic(photo: PhotoView): boolean {
  const text = photo.lines.map((l) => l.text).join("");
  const count = (letters: RegExp) => text.match(letters)?.length ?? 0;
  return count(/\p{Script=Arabic}/gu) > count(/\p{Script=Latin}/gu);
}

const NO_TEXT = <p className="extracted-ocr">Aucun texte trouvé sur cette page.</p>;

function StoredText({ page, direction }: { page: ExtractedPage; direction: Extraction["direction"] }) {
  if (!page.text) return NO_TEXT;
  return (
    <div className="extracted-text" dir={direction} lang={direction === "rtl" ? "ar" : "fr"}>
      {page.text.split("\n").map((paragraph, i) =>
        paragraph.trim() ? (
          <p key={i} dir="auto">
            {paragraph}
          </p>
        ) : null,
      )}
    </div>
  );
}
