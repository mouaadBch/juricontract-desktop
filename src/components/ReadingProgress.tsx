import type { Progress } from "../lib/extraction";
import type { FileInfo } from "../lib/fileInfo";

type Props = {
  files: FileInfo[];
  /** Null until the first message, and for stored text (DOCX, digital PDF), which sends none. */
  progress: Progress | null;
};

const STEPS = [
  { step: "prepare", label: "Préparation de l'image", hint: "ombres et plis atténués, page mise à plat" },
  { step: "find", label: "Recherche des lignes de texte", hint: "" },
  { step: "read", label: "Lecture du texte", hint: "en arabe et en français" },
] as const;

const PRIVATE_NOTE = <p className="reading-private">Tout se passe sur cet ordinateur, sans internet.</p>;

/** Share of a photo's time already spent, measured on real photos: reading takes about half of it. */
function pageShare(progress: Progress): number {
  if (progress.step === "prepare") return 0.05;
  if (progress.step === "find") return 0.4;
  return 0.5 + 0.5 * (progress.total ? progress.done / progress.total : 1);
}

/** What is happening while the contract is read, step by step. */
export function ReadingProgress({ files, progress }: Props) {
  if (!progress) {
    return (
      <section className="reading" role="status">
        <p className="reading-title">Lecture du document…</p>
        <progress className="reading-bar" aria-label="Lecture du document" />
        {PRIVATE_NOTE}
      </section>
    );
  }

  const { page, pages } = progress;
  const current = STEPS.findIndex((s) => s.step === progress.step);
  const share = (page + pageShare(progress)) / pages;

  return (
    <section className="reading" aria-label="Lecture en cours">
      <p className="reading-title" role="status">
        {pages > 1 ? `Page ${page + 1} sur ${pages}` : "Lecture de l'image"}
        <span className="reading-file" dir="auto">
          {(files[page] ?? files[0]).name}
        </span>
      </p>
      <progress className="reading-bar" value={share} max={1} aria-label="Avancement" />
      <ol className="reading-steps">
        {STEPS.map(({ step, label, hint }, i) => {
          const state = i < current ? "done" : i === current ? "current" : "waiting";
          return (
            <li key={step} className={`reading-step is-${state}`} aria-current={state === "current" ? "step" : undefined}>
              <span className="reading-mark" aria-hidden="true">
                {state === "done" ? "✓" : i + 1}
              </span>
              <span>
                {label}
                {hint && <span className="reading-hint"> · {hint}</span>}
              </span>
              {state === "current" && progress.step === "read" && progress.total > 0 && (
                <span className="reading-count">{Math.round((100 * progress.done) / progress.total)} %</span>
              )}
            </li>
          );
        })}
      </ol>
      {PRIVATE_NOTE}
    </section>
  );
}
