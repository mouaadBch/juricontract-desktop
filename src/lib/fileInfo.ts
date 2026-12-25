import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

/** Mirrors `FileInfo`, `FileError` and `SelectionError` in src-tauri/src/file_info.rs. */
type FileKind = "pdf" | "docx" | "png" | "jpg" | "webp";

export type FileInfo = {
  path: string;
  name: string;
  kind: FileKind;
  sizeBytes: number;
};

type FileErrorCode =
  | "notFound"
  | "notAFile"
  | "unreadable"
  | "tooSmall"
  | "tooLarge"
  | "invalidType"
  | "mixedTypes"
  | "tooManyImages"
  | "passwordProtected"
  | "pageNotFound"
  | "pdfEngineMissing"
  | "ocrEngineMissing"
  | "maskingFailed"
  | "notHidden";

export type SelectionError = {
  code: FileErrorCode;
  /** The file that caused it, or null when the set as a whole is refused. */
  fileName: string | null;
};

/** Extensions offered in the open-file window; Rust still checks the real type. */
const ACCEPTED_EXTENSIONS = ["pdf", "docx", "png", "jpg", "jpeg", "webp"];

/** Asks the user for files. Empty when they changed their mind. */
export async function pickFiles(): Promise<string[]> {
  const filters = [{ name: "Contrat", extensions: ACCEPTED_EXTENSIONS }];
  return (await open({ multiple: true, directory: false, filters })) ?? [];
}

const FILE_ERROR_MESSAGES: Record<FileErrorCode, string> = {
  notFound: "Fichier introuvable.",
  notAFile: "Ce n'est pas un fichier.",
  unreadable: "Impossible de lire ce fichier.",
  tooSmall: "Ce fichier est vide ou trop petit.",
  tooLarge: "Ce fichier dépasse 50 Mo.",
  invalidType: "Format non pris en charge. Formats acceptés : PDF, DOCX, PNG, JPG, WEBP.",
  mixedTypes: "Plusieurs fichiers ne sont possibles que pour des images (les pages d'un même contrat).",
  tooManyImages: "20 images maximum par contrat.",
  passwordProtected: "Ce PDF est protégé par un mot de passe.",
  pageNotFound: "Page introuvable.",
  pdfEngineMissing: "Le moteur PDF est introuvable. Réinstallez l'application.",
  ocrEngineMissing: "Le moteur de lecture des photos est introuvable. Réinstallez l'application.",
  maskingFailed: "Le masquage n'a pas fonctionné. Réinstallez l'application si cela continue.",
  notHidden: "Cette sélection n'a pas pu être masquée. Sélectionnez un ou plusieurs mots entiers.",
};

export const KIND_LABELS: Record<FileKind, string> = {
  pdf: "PDF",
  docx: "Word (DOCX)",
  png: "Image PNG",
  jpg: "Image JPG",
  webp: "Image WEBP",
};

export const isImage = (kind: FileKind) => kind === "png" || kind === "jpg" || kind === "webp";

/** Rust refuses with a `SelectionError`, or with a code alone when the command is about one file. */
function toSelectionError(error: unknown, fileName: string | null): SelectionError {
  const refused = error as Partial<SelectionError> | null;
  const code = typeof error === "string" ? error : refused?.code;
  return {
    code: code && code in FILE_ERROR_MESSAGES ? (code as FileErrorCode) : "unreadable",
    fileName: refused?.fileName ?? fileName,
  };
}

/** Calls a Rust command. Throws a `SelectionError` when it refuses, naming `file` if there is one. */
export async function callRust<T>(command: string, args: Record<string, unknown>, file?: FileInfo): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw toSelectionError(error, file?.name ?? null);
  }
}

/** Gets a picture from Rust as a URL for an <img>. Call `URL.revokeObjectURL` when done. */
export async function loadPicture(
  command: string,
  args: Record<string, unknown>,
  type: string,
  file?: FileInfo,
): Promise<string> {
  const bytes = await callRust<ArrayBuffer>(command, args, file);
  return URL.createObjectURL(new Blob([bytes], { type }));
}

/** Asks for the new selection: images added to images become extra pages, anything else replaces it. */
export const selectFiles = (current: FileInfo[], picked: string[]) =>
  callRust<FileInfo[]>("select_files", { current: current.map((f) => f.path), picked });

export const loadImageUrl = (file: FileInfo) =>
  loadPicture("read_image", { path: file.path }, `image/${file.kind === "jpg" ? "jpeg" : file.kind}`, file);

export const pdfPageCount = (file: FileInfo) => callRust<number>("pdf_page_count", { path: file.path }, file);

/** Draws one PDF page, counted from 0. */
export const loadPdfPageUrl = (file: FileInfo, page: number) =>
  loadPicture("render_pdf_page", { path: file.path, page }, "image/png", file);

/** A page of the selection as the user gave it: a photo, or a page of the PDF. Counted from 0. */
export const loadPageUrl = (files: FileInfo[], page: number) =>
  files[0].kind === "pdf" ? loadPdfPageUrl(files[0], page) : loadImageUrl(files[page]);

export const openInDefaultApp = (file: FileInfo) => callRust<void>("open_in_default_app", { path: file.path }, file);

export function errorMessage(error: SelectionError): string {
  const message = FILE_ERROR_MESSAGES[error.code];
  return error.fileName ? `${error.fileName} : ${message}` : message;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} o`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
}
