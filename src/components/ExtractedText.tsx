import type { Extraction } from "../lib/extraction";

type Props = {
  extraction: Extraction;
};

/**
 * The text read from the contract, page by page.
 * Each paragraph takes its own direction (`dir="auto"`, from its first letter), so Arabic reads right
 * to left and French left to right, even in a contract that mixes both.
 */
export function ExtractedText({ extraction }: Props) {
  const { pages, direction } = extraction;
  const read = pages.filter((p) => !p.needsOcr).length;
  const waiting = pages.length - read;

  return (
    <section className="extracted" aria-label="Texte du contrat">
      <p className="extracted-summary">
        {plural(read, "page lue", "pages lues")}
        {waiting > 0 && ` · ${plural(waiting, "page à lire par OCR", "pages à lire par OCR")} (bientôt)`}
      </p>

      <div className="extracted-pages" dir={direction} lang={direction === "rtl" ? "ar" : "fr"}>
        {pages.map((page, index) => (
          <article key={index} className="extracted-page">
            {pages.length > 1 && (
              <h3 className="extracted-page-title" dir="auto">
                Page {index + 1}
              </h3>
            )}
            {page.needsOcr ? (
              <p className="extracted-ocr" dir="auto">
                Page numérisée ou photo : son texte sera lu par OCR.
              </p>
            ) : (
              page.text.split("\n").map((paragraph, i) =>
                paragraph.trim() ? (
                  <p key={i} dir="auto">
                    {paragraph}
                  </p>
                ) : null,
              )
            )}
          </article>
        ))}
      </div>
    </section>
  );
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count > 1 ? many : one}`;
}
