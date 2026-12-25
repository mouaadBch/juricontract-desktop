import type { Extraction } from "./extraction";
import { callRust } from "./fileInfo";

/** What each placeholder of Rust's `newmean-pii` stands for: alone, in numbers, and on its label. */
const FAMILIES = {
  PERSON: ["nom", "noms", "Nom"],
  ORG: ["société", "sociétés", "Société"],
  ID_NUMBER: ["numéro d'identité", "numéros d'identité", "Identité"],
  DATE_OF_BIRTH: ["date de naissance", "dates de naissance", "Naissance"],
  ADDRESS: ["adresse", "adresses", "Adresse"],
  PHONE: ["téléphone", "téléphones", "Téléphone"],
  EMAIL: ["e-mail", "e-mails", "E-mail"],
  FINANCIAL: ["donnée bancaire", "données bancaires", "Banque"],
  USERNAME: ["identifiant", "identifiants", "Identifiant"],
  URL: ["lien", "liens", "Lien"],
  SECRET: ["code secret", "codes secrets", "Code"],
} as const;

export type Family = keyof typeof FAMILIES;

/** What the user can hide a selection as. */
export const CHOICES: Family[] = [
  "PERSON",
  "ORG",
  "ADDRESS",
  "ID_NUMBER",
  "PHONE",
  "EMAIL",
  "FINANCIAL",
  "DATE_OF_BIRTH",
];

const PLACEHOLDER = new RegExp(`(\\[(?:${Object.keys(FAMILIES).join("|")})_+\\d+\\])`);

/** The family of a placeholder: "PERSON" for `[PERSON_1]`. */
export const familyOf = (placeholder: string) => placeholder.replace(/^\[|_+\d+\]$/g, "") as Family;

/** "nom" for a placeholder or a family of names. */
export const labelOf = (placeholder: string) => FAMILIES[familyOf(placeholder)][0];

/** "Nom 1" for `[PERSON_1]`: what the user sees in its place. */
export const shortName = (placeholder: string) =>
  `${FAMILIES[familyOf(placeholder)][2]} ${placeholder.match(/\d+/)?.[0] ?? ""}`;

/** The text of each page with placeholders such as `[PERSON_1]`. The real values stay in Rust. */
export const maskText = ({ pages }: Extraction) =>
  callRust<string[]>("mask_text", { pages: pages.map((page) => page.text) });

export const isPlaceholder = (text: string) => text.replace(PLACEHOLDER, "") === "" && text !== "";

/** Cuts masked text into plain text and placeholders; `label` is null for plain text. */
export const cutAtPlaceholders = (text: string) =>
  text.split(PLACEHOLDER).map((part, i) => ({ part, label: i % 2 ? labelOf(part) : null }));

export type HiddenGroup = {
  family: Family;
  /** "noms", or "nom" when there is only one. */
  name: string;
  /** `times`: how often it is in the contract. */
  items: { placeholder: string; times: number }[];
};

/** Every placeholder of the contract, by kind of data, in the order of their numbers. */
export function listHidden(pages: string[]): HiddenGroup[] {
  const times = new Map<string, number>();
  for (const part of pages.flatMap((page) => page.split(PLACEHOLDER).filter((_, i) => i % 2)))
    times.set(part, (times.get(part) ?? 0) + 1);
  const number = (placeholder: string) => Number(placeholder.match(/\d+/)?.[0]);
  return (Object.keys(FAMILIES) as Family[]).flatMap((family) => {
    const items = [...times]
      .filter(([placeholder]) => familyOf(placeholder) === family)
      .map(([placeholder, times]) => ({ placeholder, times }))
      .sort((a, b) => number(a.placeholder) - number(b.placeholder));
    return items.length ? [{ family, name: FAMILIES[family][items.length > 1 ? 1 : 0], items }] : [];
  });
}

const WORDS = new RegExp(`${PLACEHOLDER.source}|[\\p{L}\\p{M}\\p{N}]+`, "gu");

/** The part of a paragraph between two positions, made longer so that it cuts no word or placeholder. */
export function wholeWords(paragraph: string, start: number, end: number): string {
  const touched = [...paragraph.matchAll(WORDS)].filter((w) => w.index < end && w.index + w[0].length > start);
  if (touched.length === 0) return "";
  const last = touched[touched.length - 1];
  return paragraph.slice(touched[0].index, last.index + last[0].length);
}
