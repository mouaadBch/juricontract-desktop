import { Check } from "lucide-react";

const STEPS = ["Nettoyage", "Lignes", "Lecture", "Masquage"];

/** The journey of a picture, from the photo given to its masked text. `current` counts from 0. */
export function ReadingSteps({ current }: { current: number }) {
  return (
    <ol className="steps" aria-label="Étapes">
      {STEPS.map((label, i) => (
        <li
          key={label}
          className={i < current ? "is-done" : i === current ? "is-current" : undefined}
          aria-current={i === current ? "step" : undefined}
        >
          {i < current && <Check className="icon" size={16} strokeWidth={3} aria-hidden="true" />}
          {label}
        </li>
      ))}
    </ol>
  );
}
