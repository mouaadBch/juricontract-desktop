import { Check, CircleAlert, Pencil, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Doubt } from "../lib/extraction";
import { errorMessage } from "../lib/fileInfo";
import { type Family, familyOf, listHidden, shortName } from "../lib/masking";
import type { Review } from "../lib/review";
import type { Chosen } from "./OpenedContract";

/** How many doubtful words are listed at first: a bad photo can have dozens. */
const FIRST_DOUBTS = 5;

type Props = {
  review: Review;
  pages: string[];
  /** The real value behind each placeholder. */
  values: Record<string, string>;
  /** The doubtful words the user has not checked yet. */
  doubts: Doubt[];
  chosen: Chosen;
  /** Why the contract could not be saved. */
  error: string | null;
  onPlaceholder: (placeholder: string) => void;
  onDoubt: (doubt: Doubt) => void;
  onAccept: (doubt: Doubt) => void;
};

/** Next to the contract: what may be misread, what is hidden, and the end of the review. */
export function ReviewPanel(props: Props) {
  const { review, pages, values, doubts, chosen, error, onPlaceholder, onDoubt, onAccept } = props;
  const { change, unchecked, reviewed } = review;
  const [allDoubts, setAllDoubts] = useState(false);
  /** What the user made readable since the contract was opened, to be able to hide it again. */
  const [visible, setVisible] = useState<{ value: string; family: Family }[]>([]);

  const groups = listHidden(pages);
  const total = groups.reduce((count, { items }) => count + items.length, 0);
  // Hidden again by "Annuler", or by the user in the text.
  const hidden = new Set(Object.values(values).map((value) => value.toLowerCase()));
  const stillVisible = visible.filter(({ value }) => !hidden.has(value.toLowerCase()));

  const placeholder = chosen && "placeholder" in chosen ? chosen.placeholder : null;
  const row = useRef<HTMLLIElement>(null);
  useEffect(() => row.current?.scrollIntoView({ block: "nearest" }), [placeholder]);

  async function showValue(placeholder: string) {
    const value = values[placeholder];
    if ((await change("show", placeholder)) && value)
      setVisible((now) => [...now.filter((v) => v.value !== value), { value, family: familyOf(placeholder) }]);
  }

  const refused = review.error ? errorMessage(review.error) : error;

  return (
    <aside className="side" aria-label="Relecture">
      <div className="side-lists">
        {!reviewed && doubts.length > 0 && (
          <section>
            <h2 className="side-doubts">
              <TriangleAlert className="icon" size={18} aria-hidden="true" />
              Lecture à vérifier
            </h2>
            <p className="side-hint">Comparez ces mots avec l'image : ils ont pu être mal lus.</p>
            <ul>
              {(allDoubts ? doubts : doubts.slice(0, FIRST_DOUBTS)).map((doubt) => (
                <li key={doubt.key} className="doubt">
                  <button
                    type="button"
                    className="row"
                    aria-current={(chosen && "doubt" in chosen && chosen.doubt === doubt.key) || undefined}
                    onClick={() => onDoubt(doubt)}
                  >
                    <span className="row-words">
                      <bdi className="row-name">{doubt.word}</bdi>
                      {/* A short word says nothing on its own. */}
                      {doubt.text !== doubt.word && <bdi className="row-detail">{doubt.text}</bdi>}
                    </span>
                  </button>
                  <button
                    type="button"
                    className="button-icon"
                    onClick={() => onAccept(doubt)}
                    aria-label={`${doubt.word} est correct`}
                    title="C'est correct"
                  >
                    <Check size={20} aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
            {!allDoubts && doubts.length > FIRST_DOUBTS && (
              <button type="button" className="button-secondary side-more" onClick={() => setAllDoubts(true)}>
                Voir les {doubts.length} mots
              </button>
            )}
          </section>
        )}

        <section>
          <h2 role="status">
            {total === 0 ? "Aucune donnée masquée" : `${total} donnée${total > 1 ? "s masquées" : " masquée"}`}
          </h2>
          {/* The model misses some values, so this never says the contract is anonymous. */}
          <p className="side-hint">Une donnée peut avoir échappé : sélectionnez-la dans le texte pour la masquer.</p>
          {groups.map(({ family, name, items }) => (
            <div key={family} className="hidden-group">
              <h3>{name}</h3>
              <ul>
                {items.map(({ placeholder: tag, times }) => (
                  <li key={tag} ref={tag === placeholder ? row : undefined}>
                    <button
                      type="button"
                      className="row"
                      data-tag={tag}
                      aria-expanded={tag === placeholder}
                      onClick={() => onPlaceholder(tag)}
                    >
                      <span className="row-words">
                        <bdi className="row-value">{values[tag] ?? shortName(tag)}</bdi>
                      </span>
                      <span className="row-detail">{times > 1 ? `${times} fois` : ""}</span>
                    </button>
                    {tag === placeholder && (
                      <button type="button" className="button-secondary side-action" onClick={() => showValue(tag)}>
                        Ne plus masquer
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          ))}
          {stillVisible.length > 0 && (
            <div className="hidden-group">
              <h3>visibles dans le texte</h3>
              <ul>
                {stillVisible.map(({ value, family }) => (
                  <li key={value} className="visible-value">
                    <bdi className="row-value">{value}</bdi>
                    <button type="button" className="button-secondary" onClick={() => change("hide", value, family)}>
                      Masquer
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </section>
      </div>

      <div className="side-end">
        {refused && (
          <p className="message-error" role="alert">
            <CircleAlert className="icon" size={18} aria-hidden="true" />
            {refused}
          </p>
        )}
        {reviewed ? (
          <p className="review-state" role="status">
            <Check className="icon" size={20} strokeWidth={3} aria-hidden="true" />
            Texte relu
            <button
              type="button"
              className="button-icon"
              onClick={() => review.setReviewed(false)}
              aria-label="Reprendre la relecture"
              title="Reprendre la relecture"
            >
              <Pencil size={18} aria-hidden="true" />
            </button>
          </p>
        ) : (
          <>
            <p className="side-hint" role="status">
              {unchecked
                ? "Vérification de votre texte…"
                : doubts.length > 1
                  ? `${doubts.length} mots restent à vérifier.`
                  : doubts.length === 1
                    ? "1 mot reste à vérifier."
                    : "Relisez tout le texte une dernière fois."}
            </p>
            <button
              type="button"
              className="button-primary"
              // What was typed last may hold a name: it has to be checked first.
              disabled={unchecked}
              onClick={() => review.setReviewed(true)}
            >
              J'ai tout relu
            </button>
          </>
        )}
      </div>
    </aside>
  );
}
