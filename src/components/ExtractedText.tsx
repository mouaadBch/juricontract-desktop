import { useEffect, useRef, useState } from "react";
import type { Extraction, PhotoView } from "../lib/extraction";
import { loadPageUrl, type FileInfo } from "../lib/fileInfo";
import { countHidden, cutAtPlaceholders } from "../lib/masking";
import { turn } from "../lib/turn";
import { MaskReview } from "./MaskReview";
import { PhotoAsRead } from "./PhotoAsRead";
import { ReadingSteps } from "./ReadingSteps";

type Props = {
  extraction: Extraction;
  /** The same pages with placeholders, or null until they are ready. */
  masked: string[] | null;
  /** Called with the new pages when the user corrects what is hidden. */
  onMasked: (pages: string[]) => void;
  /** The placeholders are being put in. When this is over and `masked` is null, it failed. */
  masking: boolean;
  /** The files read: for photos, one per page. */
  files: FileInfo[];
};

/**
 * The contract page by page: the masked text once it is ready, or the text as it was read. A photo or
 * a scanned page is shown next to its text, so they can be compared.
 */
export function ExtractedText({ extraction, masked, onMasked, masking, files }: Props) {
  const { pages, direction } = extraction;
  const [wantsOriginal, setWantsOriginal] = useState(false);
  const shown = wantsOriginal ? null : masked;
  const hasPhotos = pages.some((p) => p.photo);
  const small = pages.flatMap((p, i) => (p.tooSmall ? [i + 1] : []));

  // The text appears under the list of files: bring it into view as soon as it is ready.
  const section = useRef<HTMLElement>(null);
  useEffect(() => {
    section.current?.scrollIntoView({ block: "start" });
  }, []);

  const articles = pages.map((page, index) => (
    <article key={index} className={page.photo ? "extracted-page card has-photo" : "extracted-page card"}>
      {pages.length > 1 && <h3 className="extracted-page-title">Page {index + 1}</h3>}
      {page.photo ? (
        <PhotoAndText page={index} photo={page.photo} masked={shown?.[index]} files={files} />
      ) : (
        <PageText text={shown?.[index] ?? page.text} direction={direction} />
      )}
    </article>
  ));

  return (
    <section ref={section} className="extracted" aria-label="Texte du contrat">
      {hasPhotos && <ReadingSteps current={5} share={null} />}
      <div className="extracted-head">
        <p className="live-title">
          {shown ? "Contrat masqué" : "Texte lu"}
          <span className="live-detail">
            {pages.length} {pages.length > 1 ? "pages" : "page"}
            {hasPhotos && !shown && " · passez la souris sur une ligne pour la retrouver sur l'image"}
          </span>
        </p>
        {masked && (
          <div className="switch" role="group" aria-label="Texte affiché">
            <button type="button" aria-pressed={!wantsOriginal} onClick={() => setWantsOriginal(false)}>
              Masqué
            </button>
            <button type="button" aria-pressed={wantsOriginal} onClick={() => setWantsOriginal(true)}>
              Original
            </button>
          </div>
        )}
      </div>

      <div role="status">
        {masked ? (
          <HiddenSummary masked={masked} />
        ) : masking ? (
          <p className="extracted-note">Masquage des données personnelles…</p>
        ) : (
          <p className="message-error">Les données personnelles ne sont pas masquées : ce texte est l'original.</p>
        )}
      </div>
      {pages.some((p) => p.photo && p.text) && (
        <p className="extracted-note">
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

      <MaskReview masked={shown} onMasked={onMasked}>
        {articles}
      </MaskReview>
    </section>
  );
}

/** What was hidden. The model misses some values, so this never says the contract is anonymous. */
function HiddenSummary({ masked }: { masked: string[] }) {
  const { total, labels } = countHidden(masked);
  return (
    <div className="hidden-summary">
      <p>
        <strong>
          {total === 0 ? "Aucune donnée personnelle trouvée" : `${total} donnée${total > 1 ? "s masquées" : " masquée"}`}
        </strong>
      </p>
      {labels.length > 0 && (
        <ul>
          {labels.map((label) => (
            <li key={label}>{label}</li>
          ))}
        </ul>
      )}
      <p className="extracted-note">
        À vérifier : une donnée peut avoir échappé au masquage. Cliquez sur une étiquette pour voir ce qu'elle
        cache, ou sélectionnez du texte pour le masquer.
      </p>
    </div>
  );
}

type PhotoAndTextProps = {
  page: number;
  photo: PhotoView;
  /** The masked text of the page, when it is the one to show. */
  masked: string | undefined;
  files: FileInfo[];
};

/**
 * The picture, next to its masked text or its lines as read: pointing at a line shows it on the
 * picture. They open one after the other, because a short page is read too fast for its lines to be
 * seen on the live screen.
 */
function PhotoAndText({ page, photo, masked, files }: PhotoAndTextProps) {
  const [pointed, setPointed] = useState<number | null>(null);
  const direction = mostlyArabic(photo) ? "rtl" : "ltr";
  return (
    <>
      <PhotoAsRead
        page={page}
        photo={photo}
        loadOriginal={() => loadPageUrl(files, page)}
        pointed={pointed}
        onPoint={setPointed}
      />
      {masked !== undefined || photo.lines.every((line) => line.trust === "unread") ? (
        <PageText text={masked ?? ""} direction={direction} />
      ) : (
        <ul className="read-lines" dir={direction}>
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
      )}
    </>
  );
}

/** A page can be in the other language than the rest of the contract. */
function mostlyArabic(photo: PhotoView): boolean {
  const text = photo.lines.map((l) => l.text).join("");
  const count = (letters: RegExp) => text.match(letters)?.length ?? 0;
  return count(/\p{Script=Arabic}/gu) > count(/\p{Script=Latin}/gu);
}

/**
 * Each paragraph takes its own direction (`dir="auto"`, from its first letter), so Arabic reads right
 * to left and French left to right, even in a contract that mixes both. One without any letter, such
 * as a placeholder alone, keeps the page's.
 */
function PageText({ text, direction }: { text: string; direction: Extraction["direction"] }) {
  const paragraphs = text.split("\n").filter((paragraph) => paragraph.trim());
  if (paragraphs.length === 0) return <p className="extracted-note">Aucun texte trouvé sur cette page.</p>;
  return (
    <div className="extracted-text" dir={direction} lang={direction === "rtl" ? "ar" : "fr"}>
      {paragraphs.map((paragraph, i) => {
        const parts = cutAtPlaceholders(paragraph);
        const hasLetters = parts.some(({ part, label }) => !label && /\p{L}/u.test(part));
        return (
          <p key={i} dir={hasLetters ? "auto" : undefined}>
            {parts.map(({ part, label }, j) =>
              label ? (
                <bdi
                  key={j}
                  dir="ltr"
                  className="hidden-value"
                  role="button"
                  tabIndex={0}
                  title={`Masqué : ${label}`}
                >
                  {part}
                </bdi>
              ) : (
                part
              ),
            )}
          </p>
        );
      })}
    </div>
  );
}
