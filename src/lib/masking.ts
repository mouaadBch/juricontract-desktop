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

type Family = keyof typeof FAMILIES;

const PLACEHOLDER = new RegExp(`(\\[(?:${Object.keys(FAMILIES).join("|")})_+\\d+\\])`);

const familyOf = (placeholder: string) => placeholder.slice(1).replace(/_+\d+\]$/, "") as Family;

/** The text of each page with placeholders such as `[PERSON_1]`. The real values stay in Rust. */
export const maskText = ({ pages }: Extraction) =>
  callRust<string[]>("mask_text", { pages: pages.map((page) => page.text) });

/** Cuts masked text into plain text and placeholders; `label` is null for plain text. */
export const cutAtPlaceholders = (text: string) =>
  text.split(PLACEHOLDER).map((part, i) => ({ part, label: i % 2 ? FAMILIES[familyOf(part)][0] : null }));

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
