const STEPS = ["Votre image", "Nettoyage", "Lignes", "Lecture", "Résultat"];

type Props = {
  /** The step under way, from 0; `STEPS.length` or more once all is done. */
  current: number;
  /** How far the current step is, from 0 to 1, or null when that can't be known. */
  share: number | null;
};

/** The journey of a picture, from the photo given to its text. */
export function ReadingSteps({ current, share }: Props) {
  return (
    <ol className="steps">
      {STEPS.map((label, i) => {
        const state = i < current ? "done" : i === current ? "current" : "waiting";
        const unknown = state === "current" && share === null;
        return (
          <li key={label} className={`step is-${state}`} aria-current={state === "current" ? "step" : undefined}>
            <span className={unknown ? "step-bar is-unknown" : "step-bar"}>
              <span style={{ width: state === "done" ? "100%" : state === "current" ? `${100 * (share ?? 1)}%` : 0 }} />
            </span>
            {label}
          </li>
        );
      })}
    </ol>
  );
}
