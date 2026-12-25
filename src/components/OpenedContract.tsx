import { ArrowLeft, CircleAlert, Pencil, Redo2, Save, Undo2 } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Client } from "../lib/clients";
import { addContract, type Contract, type Saved, updateContract } from "../lib/contracts";
import { type Doubt, doubtsOf, type Extraction, lineOf } from "../lib/extraction";
import type { FileInfo, SelectionError } from "../lib/fileInfo";
import { placeOf, show } from "../lib/findText";
import { hiddenValues, useReview } from "../lib/review";
import { type StoreErrorCode, storeErrorMessage } from "../lib/store";
import { ContractPages, type Line } from "./ContractPages";
import { FileTools } from "./FileTools";
import { ReviewPanel } from "./ReviewPanel";
import { SaveContractDialog } from "./SaveContractDialog";
import { SearchBox } from "./SearchBox";

type Props = {
  /** False while another screen is in its place. */
  shown: boolean;
  extraction: Extraction;
  /** The pages with placeholders, or null when masking failed. */
  masked: string[] | null;
  files: FileInfo[];
  /** What is saved of this contract, or null when it never was. */
  saved: Saved | null;
  /** The client this contract was started for. */
  forClient: Pick<Client, "id" | "name"> | null;
  /** What went wrong, if something did. */
  notice: ReactNode;
  onFiles: (files: FileInfo[]) => void;
  onError: (error: SelectionError) => void;
  onSaved: (saved: Saved) => void;
  /** Told each time: closing the contract now would lose, or not, work of the user. */
  onUnsaved: (unsaved: boolean) => void;
  onBack: () => void;
};

/** What the user looks at: a placeholder or a doubtful word, shown in the text and on the picture. */
export type Chosen = { placeholder: string } | { doubt: string } | null;

/** The contract that was read or opened: its text to correct, with what is hidden in it beside. */
export function OpenedContract(props: Props) {
  const { extraction, masked, files, saved, forClient, notice, onFiles, onError, onSaved, onUnsaved, onBack } = props;
  const review = useReview(masked, saved?.contract.reviewed);
  const { pages, unchecked, reviewed, change } = review;
  const [checked, setChecked] = useState<string[]>(saved?.checked ?? []);
  const [naming, setNaming] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<StoreErrorCode | null>(null);
  const [wantsOriginal, setWantsOriginal] = useState(false);
  const [chosen, setChosen] = useState<Chosen>(null);
  const [line, setLine] = useState<Line | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const desk = useRef<HTMLElement>(null);
  const scrolled = useRef(0);
  // A part that is hidden forgets how far down it was.
  useLayoutEffect(() => {
    if (props.shown) desk.current?.scrollTo(0, scrolled.current);
  }, [props.shown]);
  const isMasked = pages !== null && !wantsOriginal;

  const hasPhotos = extraction.pages.some((page) => page.photo);
  const hasPictures = hasPhotos || files[0].kind === "pdf";
  // The text of a digital PDF is exact: there is nothing to compare unless the user wants to.
  const [picture, setPicture] = useState(hasPhotos);

  // ---- Saving ----

  // A contract that was only read can be read again: nothing is lost until the user corrects it.
  const changed = saved
    ? unchecked ||
      reviewed !== saved.contract.reviewed ||
      checked.length !== saved.checked.length ||
      !!pages?.some((page, i) => page !== saved.pages[i])
    : unchecked || reviewed || review.canUndo || checked.length > 0;
  useEffect(() => onUnsaved(changed), [changed, onUnsaved]);

  /** What the save button must send: the latest, not what was on screen when it was clicked. */
  const latest = useRef({ reviewed, checked });
  latest.current = { reviewed, checked };

  const shown = useRef(false);
  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);

  const save = useCallback(
    async (details: Pick<Contract, "title" | "clientId">) => {
      // What was typed last is checked and masked first. Refused: the panel says why.
      if (!(await review.settle())) throw "notMasked" satisfies StoreErrorCode;
      const all = { ...details, ...latest.current };
      const now = saved ? await updateContract(saved.contract.id, all) : await addContract(all, files, extraction);
      // The user may have gone on to another contract meanwhile.
      if (shown.current) onSaved(now);
    },
    [review.settle, saved, files, extraction, onSaved],
  );

  async function saveAgain({ title, clientId }: Contract) {
    setSaving(true);
    setError(null);
    try {
      await save({ title, clientId });
    } catch (refused) {
      setError(refused as StoreErrorCode);
    } finally {
      setSaving(false);
    }
  }

  // ---- What is hidden, and what may be misread ----

  const [values, setValues] = useState<Record<string, string>>({});
  useEffect(() => {
    // While something typed is being checked, Rust still has the text before it.
    if (!pages || unchecked) return;
    let current = true;
    hiddenValues()
      .then((found) => current && setValues(found))
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [pages, unchecked]);

  const doubts = useMemo(() => doubtsOf(extraction), [extraction]);
  const toCheck = doubts.filter(({ key }) => !checked.includes(key));

  /** Which of its places was shown last, so that the next click goes to the next one. */
  const seen = useRef({ placeholder: "", at: 0 });

  /** The line of a page's picture where a hidden value was read. */
  function lineFor(placeholder: string, page: number): Line | null {
    const photo = extraction.pages[page]?.photo;
    const value = values[placeholder];
    const line = photo && value ? lineOf(photo, value) : null;
    return line === null ? null : { page, line };
  }

  /** From the list: goes to its place in the text, or to the next one if it was already there. */
  function choosePlaceholder(placeholder: string) {
    setWantsOriginal(false);
    // The masked text may only be there after this.
    requestAnimationFrame(() => {
      const chips = [...(area.current?.querySelectorAll(".ProseMirror .hidden-value") ?? [])];
      const places = chips.filter((chip) => chip.textContent === placeholder);
      if (places.length === 0) return;
      const again = seen.current.placeholder === placeholder;
      const at = again ? (seen.current.at + 1) % places.length : 0;
      seen.current = { placeholder, at };
      places[at].scrollIntoView({ block: "center" });
      setChosen({ placeholder });
      setLine(lineFor(placeholder, pageOf(places[at])));
    });
  }

  /** From the text: opens it in the list. */
  const chooseInText = (chip: Element) => {
    const placeholder = chip.textContent ?? "";
    seen.current = { placeholder, at: 0 };
    setChosen({ placeholder });
    setLine(lineFor(placeholder, pageOf(chip)));
  };

  function chooseDoubt(doubt: Doubt) {
    setChosen({ doubt: doubt.key });
    setLine(doubt);
    const page = area.current?.querySelector(`[data-page="${doubt.page}"]`);
    if (!page) return;
    const place = placeOf(page, doubt);
    if (place) show(place);
    else page.scrollIntoView({ block: "start" });
  }

  /** The user found the word right: on to the next one. */
  function accept(doubt: Doubt) {
    setChecked((now) => [...now, doubt.key]);
    const next = toCheck[toCheck.indexOf(doubt) + 1];
    if (next) return chooseDoubt(next);
    setChosen(null);
    setLine(null);
  }

  // The doubtful words are underlined by the browser, so the text itself is not touched.
  const waiting = reviewed ? "" : toCheck.map(({ key }) => key).join();
  useEffect(() => {
    if (!("highlights" in CSS)) return;
    const places = (which: Doubt[]) =>
      which.flatMap((doubt) => {
        const page = area.current?.querySelector(`[data-page="${doubt.page}"]`);
        return (page && placeOf(page, doubt)) || [];
      });
    CSS.highlights.set("doubt", new Highlight(...places(reviewed ? [] : toCheck)));
    const now = chosen && "doubt" in chosen ? doubts.filter(({ key }) => key === chosen.doubt) : [];
    CSS.highlights.set("doubt-current", new Highlight(...places(now)));
    return () => {
      CSS.highlights.delete("doubt");
      CSS.highlights.delete("doubt-current");
    };
    // `waiting` stands for `toCheck`, which is a new list at each render.
  }, [pages, waiting, isMasked, chosen, doubts]);

  /** Before the editor gets the key. */
  function onKeyDown(event: KeyboardEvent) {
    const key = event.key.toLowerCase();
    if (!isMasked || (event.target as Element).closest("input, dialog")) return;
    if ((event.ctrlKey || event.metaKey) && (key === "z" || key === "y")) {
      event.preventDefault();
      event.stopPropagation();
      change(key === "y" || event.shiftKey ? "redo" : "undo");
    }
  }

  const title = saved?.contract.title ?? files[0].name.replace(/\.[^.]+$/, "");
  const back = saved ? "Retour au client" : "Retour à l'accueil";
  const small = extraction.pages.flatMap((p, i) => (p.tooSmall ? [i + 1] : []));

  return (
    <div className="opened" onKeyDownCapture={onKeyDown}>
      <header className="bar">
        <button type="button" className="button-icon" onClick={onBack} aria-label={back} title={back}>
          <ArrowLeft size={20} aria-hidden="true" />
        </button>
        <div className="bar-title">
          <h1>
            <bdi>{title}</bdi>
          </h1>
          <p>{saved ? <bdi>{saved.contract.clientName}</bdi> : "Pas encore enregistré"}</p>
        </div>
        {saved && (
          <button
            type="button"
            className="button-icon"
            onClick={() => setNaming(true)}
            aria-label="Titre et client"
            title="Titre et client"
          >
            <Pencil size={18} aria-hidden="true" />
          </button>
        )}
        <SearchBox area={area} pages={pages} original={!isMasked} />
        <button
          type="button"
          className="button-icon"
          onClick={() => change("undo")}
          disabled={!isMasked || (!review.canUndo && !unchecked)}
          aria-label="Annuler"
          title="Annuler (Ctrl+Z)"
        >
          <Undo2 size={18} aria-hidden="true" />
        </button>
        <button
          type="button"
          className="button-icon"
          onClick={() => change("redo")}
          disabled={!isMasked || !review.canRedo || unchecked}
          aria-label="Rétablir"
          title="Rétablir (Ctrl+Maj+Z)"
        >
          <Redo2 size={18} aria-hidden="true" />
        </button>
        {pages && (
          <div className="switch" role="group" aria-label="Texte affiché">
            <button type="button" aria-pressed={!wantsOriginal} onClick={() => setWantsOriginal(false)}>
              Masqué
            </button>
            <button type="button" aria-pressed={wantsOriginal} onClick={() => setWantsOriginal(true)}>
              Original
            </button>
          </div>
        )}
        <button
          type="button"
          className="button-secondary save"
          disabled={!pages || saving || (saved !== null && !changed)}
          onClick={() => (saved ? saveAgain(saved.contract) : setNaming(true))}
        >
          <Save className="icon" size={16} aria-hidden="true" />
          {saved && !changed ? "Enregistré" : "Enregistrer"}
        </button>
      </header>

      <div className="opened-body">
        <main
          ref={desk}
          className="desk"
          onScroll={(event) => {
            if (props.shown) scrolled.current = event.currentTarget.scrollTop;
          }}
        >
          <FileTools
            files={files}
            saved={saved !== null}
            picture={hasPictures ? picture : null}
            onPicture={setPicture}
            onFiles={onFiles}
            onError={onError}
          />
          {notice}
          {!pages && (
            <p className="message-error" role="alert">
              <CircleAlert className="icon" size={18} aria-hidden="true" />
              Les données personnelles ne sont pas masquées : ce texte est l'original.
            </p>
          )}
          {small.length > 0 && (
            <p className="message-warning">
              <CircleAlert className="icon" size={18} aria-hidden="true" />
              {small.length > 1 ? "Pages" : "Page"} {small.join(", ")} : image trop petite pour une lecture fiable.
              Utilisez si possible une photo plus nette ou un scan.
            </p>
          )}
          <ContractPages
            area={area}
            extraction={extraction}
            review={review}
            masked={isMasked}
            files={files}
            picture={picture && hasPictures}
            line={line}
            onChip={chooseInText}
          />
        </main>
        {pages && (
          <ReviewPanel
            review={review}
            pages={pages}
            values={values}
            doubts={toCheck}
            chosen={chosen}
            error={error && storeErrorMessage(error)}
            onPlaceholder={choosePlaceholder}
            onDoubt={chooseDoubt}
            onAccept={accept}
          />
        )}
      </div>

      {/* The label is made by the editor: it can only be marked from outside. */}
      {chosen && "placeholder" in chosen && (
        <style>{`.hidden-value[data-tag="${CSS.escape(chosen.placeholder)}"]::before { outline: 2px solid var(--primary); outline-offset: 2px; }`}</style>
      )}

      {naming && (
        <SaveContractDialog
          title={title}
          client={saved ? { id: saved.contract.clientId, name: saved.contract.clientName } : forClient}
          onSave={async (title, clientId) => {
            await save({ title, clientId });
            setNaming(false);
          }}
          onClose={() => setNaming(false)}
        />
      )}
    </div>
  );
}

const pageOf = (element: Element) => Number(element.closest<HTMLElement>("[data-page]")?.dataset.page ?? 0);
