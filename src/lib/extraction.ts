import { Channel, invoke } from "@tauri-apps/api/core";
import { callRust, loadPicture, type FileInfo } from "./fileInfo";

/** Mirrors `Extraction` in src-tauri/src/extract.rs, and `PhotoView` in ocr.rs. */
export type ExtractedPage = {
  text: string;
  /** A scanned PDF page, with no usable text layer: it still waits for OCR. */
  needsOcr: boolean;
  /** The photo is too small to be read reliably. */
  tooSmall: boolean;
  /** For a photo: how it was read. Its text can contain reading mistakes. */
  photo: PhotoView | null;
};

/** The picture the OCR read (the photo once cleaned) and the lines it found on it. */
export type PhotoView = {
  /** "none" for a scan or a screenshot, read as it is. */
  cleaning: "none" | "light" | "flatAndLight";
  width: number;
  height: number;
  lines: ReadLine[];
};

type ReadLine = {
  /** Top left, top right, bottom right, bottom left, in pixels of the picture. */
  corners: [number, number][];
  /** "check": at least one doubtful word. "unread": something is there, but no word could be read. */
  trust: "good" | "check" | "unread";
  text: string;
};

export type Extraction = {
  pages: ExtractedPage[];
  /** Direction of most of the text: "rtl" when Arabic letters outnumber Latin ones. */
  direction: "rtl" | "ltr";
};

/** Sent by Rust while photos are read; `page` counts from 0. PDF and DOCX are too quick to need it. */
export type Progress = { page: number; pages: number } & (
  | { step: "prepare" }
  | { step: "find" }
  | { step: "read"; done: number; total: number }
);

/** Reads the text of the selection on this computer (DOCX, digital PDF, photos through OCR). */
export const extractText = (files: FileInfo[], onProgress: (progress: Progress) => void) =>
  callRust<Extraction>("extract_text", {
    paths: files.map((f) => f.path),
    onProgress: new Channel<Progress>(onProgress),
  });

/** The picture the OCR read for a page, counted from 0. */
export const loadPhotoAsRead = (page: number) => loadPicture("photo_as_read", { page }, "image/jpeg");

/** Drops the pictures of the last contract from Rust's memory. */
export function forgetPhotos(): void {
  invoke("forget_photos").catch(() => {});
}
