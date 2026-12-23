import type { Extraction } from "./extraction";
import { callRust } from "./fileInfo";

/** What each placeholder of Rust's `newmean-pii` stands for, alone and in numbers. */
const FAMILIES = {
  PERSON: ["nom", "noms"],
  ORG: ["société", "sociétés"],
  ID_NUMBER: ["numéro d'identité", "numéros d'identité"],
  DATE_OF_BIRTH: ["date de naissance", "dates de naissance"],
  ADDRESS: ["adresse", "adresses"],
  PHONE: ["téléphone", "téléphones"],
  EMAIL: ["e-mail", "e-mails"],
  FINANCIAL: ["donnée bancaire", "données bancaires"],
  USERNAME: ["identifiant", "identifiants"],
  URL: ["lien", "liens"],
  SECRET: ["code secret", "codes secrets"],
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
const familyOf = (placeholder: string) => placeholder.replace(/^\[|_+\d+\]$/g, "") as Family;

/** "nom" for a placeholder or a family of names. */
export const labelOf = (placeholder: string) => FAMILIES[familyOf(placeholder)][0];

/** The text of each page with placeholders such as `[PERSON_1]`. The real values stay in Rust. */
export const maskText = ({ pages }: Extraction) =>
  callRust<string[]>("mask_text", { pages: pages.map((page) => page.text) });

/** Cuts masked text into plain text and placeholders; `label` is null for plain text. */
export const cutAtPlaceholders = (text: string) =>
  text.split(PLACEHOLDER).map((part, i) => ({ part, label: i % 2 ? labelOf(part) : null }));

/** How many different values are hidden in the contract, in total and as "2 noms", "1 téléphone"… */
export function countHidden(pages: string[]) {
  const placeholders = new Set(pages.flatMap((page) => page.split(PLACEHOLDER).filter((_, i) => i % 2)));
  const families = [...placeholders].map(familyOf);
  const labels = (Object.keys(FAMILIES) as Family[]).flatMap((family) => {
    const count = families.filter((f) => f === family).length;
    return count ? [`${count} ${FAMILIES[family][count > 1 ? 1 : 0]}`] : [];
  });
  return { total: placeholders.size, labels };
}

/** How many times a placeholder is in the contract. */
export const countPlaces = (pages: string[], placeholder: string) =>
  pages.reduce((count, page) => count + page.split(placeholder).length - 1, 0);

const WORDS = new RegExp(`${PLACEHOLDER.source}|[\\p{L}\\p{M}\\p{N}]+`, "gu");

/** The part of a paragraph between two positions, made longer so that it cuts no word or placeholder. */
export function wholeWords(paragraph: string, start: number, end: number): string {
  const touched = [...paragraph.matchAll(WORDS)].filter((w) => w.index < end && w.index + w[0].length > start);
  if (touched.length === 0) return "";
  const last = touched[touched.length - 1];
  return paragraph.slice(touched[0].index, last.index + last[0].length);
}

/** The real value behind a placeholder. */
export const hiddenValue = (placeholder: string) => callRust<string>("hidden_value", { placeholder });

/** Shows again the value behind a placeholder. Like the two next ones, returns the new masked pages. */
export const showValue = (placeholder: string) => callRust<string[]>("show_value", { placeholder });

/** Hides words of the masked text everywhere. They can contain placeholders. */
export const hideText = (text: string, family: Family) => callRust<string[]>("hide_text", { text, family });

export const undoCorrection = () => callRust<string[]>("undo_correction", {});
