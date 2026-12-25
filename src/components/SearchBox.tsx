import { ChevronDown, ChevronUp, Search } from "lucide-react";
import { type RefObject, useEffect, useRef, useState } from "react";
import { findAll, plain, show } from "../lib/findText";

type Props = {
  area: RefObject<HTMLElement | null>;
  /** The text searched: a new one makes the places found out of date. */
  pages: string[] | null;
  /** The text as it was read is shown, not the masked one. */
  original: boolean;
};

/** Finds words in the contract. The browser colors them, so the text itself is not touched. */
export function SearchBox({ area, pages, original }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [wanted, setWanted] = useState("");
  const [found, setFound] = useState<Range[]>([]);
  const [current, setCurrent] = useState(0);

  const searched = useRef("");
  useEffect(() => {
    const words = plain(wanted.trim());
    const places = words && area.current ? findAll(area.current, words) : [];
    setFound(places);
    // Other words: from the first place again. The same ones in a text that changed: stay there.
    if (words !== searched.current) {
      searched.current = words;
      setCurrent(0);
      show(places[0]);
    }
  }, [area, wanted, pages, original]);

  const place = found[Math.min(current, found.length - 1)];
  useEffect(() => {
    if (!("highlights" in CSS)) return;
    CSS.highlights.set("found", new Highlight(...found));
    CSS.highlights.set("found-current", new Highlight(...(place ? [place] : [])));
    return () => {
      CSS.highlights.delete("found");
      CSS.highlights.delete("found-current");
    };
  }, [found, place]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      // Another screen is shown.
      if (!input.current?.offsetParent) return;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        input.current.select();
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, []);

  function go(step: number) {
    if (found.length === 0) return;
    const next = (current + step + found.length) % found.length;
    setCurrent(next);
    show(found[next]);
  }

  return (
    <div className="search" role="search">
      <Search className="icon" size={16} aria-hidden="true" />
      <input
        ref={input}
        type="text"
        dir="auto"
        placeholder="Rechercher"
        aria-label="Rechercher dans le contrat"
        value={wanted}
        onChange={(e) => setWanted(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") go(e.shiftKey ? -1 : 1);
          if (e.key === "Escape") setWanted("");
        }}
      />
      {wanted.trim() && (
        <>
          <span className="search-count" role="status">
            {found.length === 0 ? "0" : `${Math.min(current, found.length - 1) + 1}/${found.length}`}
          </span>
          <button type="button" className="button-icon" onClick={() => go(-1)} aria-label="Résultat précédent">
            <ChevronUp size={16} aria-hidden="true" />
          </button>
          <button type="button" className="button-icon" onClick={() => go(1)} aria-label="Résultat suivant">
            <ChevronDown size={16} aria-hidden="true" />
          </button>
        </>
      )}
    </div>
  );
}
