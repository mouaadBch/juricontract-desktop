import { invoke } from "@tauri-apps/api/core";

/** Mirrors `FileInfo`, `FileError` and `SelectionError` in src-tauri/src/file_info.rs. */
export type FileKind = "pdf" | "docx" | "png" | "jpg" | "webp";

export type FileInfo = {
  path: string;
  name: string;
  kind: FileKind;
  sizeBytes: number;
};

export type FileErrorCode =
  | "notFound"
  | "notAFile"
  | "unreadable"
  | "tooSmall"
  | "tooLarge"
  | "invalidType"
  | "mixedTypes"
  | "tooManyImages";

export type SelectionError = {
  code: FileErrorCode;
  /** The file that caused it, or null when the set as a whole is refused. */
  fileName: string | null;
};

/** Extensions offered in the open-file window; Rust still checks the real type. */
export const ACCEPTED_EXTENSIONS = ["pdf", "docx", "png", "jpg", "jpeg", "webp"];

export const FILE_ERROR_MESSAGES: Record<FileErrorCode, string> = {
  notFound: "Fichier introuvable.",
  notAFile: "Ce n'est pas un fichier.",
  unreadable: "Impossible de lire ce fichier.",
  tooSmall: "Ce fichier est vide ou trop petit.",
  tooLarge: "Ce fichier dépasse 50 Mo.",
  invalidType: "Format non pris en charge. Formats acceptés : PDF, DOCX, PNG, JPG, WEBP.",
  mixedTypes: "Plusieurs fichiers ne sont possibles que pour des images (les pages d'un même contrat).",
  tooManyImages: "20 images maximum par contrat.",
};

export const KIND_LABELS: Record<FileKind, string> = {
  pdf: "PDF",
  docx: "Word (DOCX)",
  png: "Image PNG",
  jpg: "Image JPG",
  webp: "Image WEBP",
};

export const isImage = (kind: FileKind) => kind === "png" || kind === "jpg" || kind === "webp";

/**
 * Asks Rust for the new selection: images added to images become extra pages,
 * anything else replaces the selection. Throws a `SelectionError` when refused.
 */
export async function selectFiles(current: FileInfo[], picked: string[]): Promise<FileInfo[]> {
  try {
    return await invoke<FileInfo[]>("select_files", {
      current: current.map((f) => f.path),
      picked,
    });
  } catch (error) {
    const refused = error as Partial<SelectionError>;
    if (refused?.code) throw { code: refused.code, fileName: refused.fileName ?? null } satisfies SelectionError;
    throw { code: "unreadable", fileName: null } satisfies SelectionError;
  }
}

export function errorMessage(error: SelectionError): string {
  const message = FILE_ERROR_MESSAGES[error.code];
  return error.fileName ? `${error.fileName} : ${message}` : message;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} o`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
}
