import { useEffect, useRef } from "react";
import type { ExtractedPage, Extraction } from "../lib/extraction";
import type { FileInfo } from "../lib/fileInfo";
import { PhotoAsRead } from "./PhotoAsRead";

type Props = {
  extraction: Extraction;
  /** The files read: for photos, one per page. */
  files: FileInfo[];
};

/**
 * The text read from the contract, page by page. A photo is shown next to its text, so they can be
 * compared. Each paragraph takes its own direction (`dir="auto"`, from its first letter), so Arabic
 * reads right to left and French left to right, even in a contract that mixes both.
 */
export function ExtractedText({ extraction, files }: Props) {
  const { pages, direction } = extraction;
  const read = pages.filter((p) => !p.needsOcr).length;
  const waiting = pages.length - read;
  const small = pages.flatMap((p, i) => (p.tooSmall ? [i + 1] : []));

  // The text appears under the list of files: bring it into view as soon as it is ready.
  const section = useRef<HTMLElement>(null);
  useEffect(() => {
    section.current?.scrollIntoView({ block: "start" });
  }, []);

  return (
    <section ref={section} className="extracted" aria-label="Texte du contrat">
      <p className="extracted-summary">
        {plural(read, "page lue", "pages lues")}
        {waiting > 0 && ` · ${plural(waiting, "page à lire par OCR", "pages à lire par OCR")} (bientôt)`}
      </p>
      {pages.some((p) => p.photo && p.text) && (
        <p className="extracted-ocr">
          Texte lu sur photo : vérifiez les noms et les numéros, des erreurs de lecture sont possibles.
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
        <article key={index} className={page.photo ? "extracted-page has-photo" : "extracted-page"}>
          {pages.length > 1 && <h3 className="extracted-page-title">Page {index + 1}</h3>}
          {page.photo && files[index] && <PhotoAsRead file={files[index]} page={index} photo={page.photo} />}
          <PageText page={page} direction={direction} />
        </article>
      ))}
    </section>
  );
}

function PageText({ page, direction }: { page: ExtractedPage; direction: Extraction["direction"] }) {
  if (page.needsOcr) return <p className="extracted-ocr">Page numérisée : son texte sera lu par OCR.</p>;
  if (!page.text) return <p className="extracted-ocr">Aucun texte trouvé sur cette page.</p>;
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

function plural(count: number, one: string, many: string): string {
  return `${count} ${count > 1 ? many : one}`;
}
