import { invoke } from "@tauri-apps/api/core";

/** Mirrors `StoreError` in src-tauri/src/db.rs. */
const STORE_ERROR_MESSAGES = {
  unavailable: "Impossible d'accéder à vos données enregistrées. Fermez l'application, puis rouvrez-la.",
  notFound: "Cet élément n'existe plus.",
  nameMissing: "Saisissez un nom.",
  titleMissing: "Saisissez un titre.",
  emailInvalid: "Cette adresse e-mail n'est pas valide.",
  iceInvalid: "L'ICE doit comporter exactement 15 chiffres.",
  tooLong: "Un des champs est trop long.",
  notMasked: "Le texte n'est pas masqué : ce contrat ne peut pas être enregistré.",
  fileMissing: "Le fichier d'origine est introuvable. Remettez-le à sa place, puis réessayez.",
  notCopied: "La copie n'a pas pu être enregistrée à cet endroit.",
};

export type StoreErrorCode = keyof typeof STORE_ERROR_MESSAGES;

export const storeErrorMessage = (code: StoreErrorCode) => STORE_ERROR_MESSAGES[code];

/** Calls a Rust command about saved data. Throws a `StoreErrorCode` when it refuses. */
export async function callStore<T>(command: string, args: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw typeof error === "string" && error in STORE_ERROR_MESSAGES ? error : "unavailable";
  }
}

/** "25 décembre 2026" for a date of the database (UTC). */
export const longDate = (date: string) => new Date(date).toLocaleDateString("fr-MA", { dateStyle: "long" });
