import { Channel, invoke } from "@tauri-apps/api/core";
import { callRust, loadPicture, type FileInfo } from "./fileInfo";
import { plain } from "./findText";

/** Top left, top right, bottom right, bottom left, in pixels of the picture. */
type Corners = [number, number][];

/** Mirrors `Extraction` in src-tauri/src/extract.rs, and `PhotoView` in ocr.rs. */
type ExtractedPage = {
  text: string;
  /** The picture is too small to be read reliably. */
  tooSmall: boolean;
  /** For a photo or a scanned PDF page: how it was read. Its text can contain reading mistakes. */
  photo: PhotoView | null;
};

/** The picture the OCR read (the photo once cleaned) and the lines it found on it. */
export type PhotoView = {
  /** "none" for a scan or a screenshot, read as it is. */
  cleaning: "none" | "light" | "flatAndLight";
  width: number;
  height: number;
  /** In reading order, then those where no word could be read. */
  lines: ReadLine[];
};

type ReadLine = {
  corners: Corners;
  /** "check": at least one doubtful word. "unread": something is there, but no word could be read. */
  trust: "good" | "check" | "unread";
  text: string;
  /** Its doubtful words. Missing from the contracts saved by the first versions of the app. */
  doubts?: string[];
};

export type Extraction = {
  pages: ExtractedPage[];
  /** Direction of most of the text: "rtl" when Arabic letters outnumber Latin ones. */
  direction: "rtl" | "ltr";
};

/** A word that may be misread, and where it is. */
export type Doubt = {
  /** Kept with the saved contract once the user found the word right: its form must not change. */
  key: string;
  page: number;
  line: number;
  word: string;
  /** The whole line, to find the word again in the text. */
  text: string;
};

export const doubtsOf = ({ pages }: Extraction): Doubt[] =>
  pages.flatMap(({ photo }, page) =>
    (photo?.lines ?? []).flatMap(({ trust, text, doubts }, line) =>
      trust === "check"
        ? (doubts ?? [text]).map((word, i) => ({ key: `${page}/${line}/${i}`, page, line, word, text }))
        : [],
    ),
  );

/** The line of a picture where a value was read. A long value goes over two lines: the one it starts on. */
export function lineOf(photo: PhotoView, value: string): number | null {
  const lines = photo.lines.map(({ text }) => plain(text));
  const words = plain(value).split(/\s+/).filter(Boolean);
  for (let count = words.length; count > 0; count--) {
    const start = words.slice(0, count).join(" ");
    // One short word alone could be anywhere.
    if (count < words.length && start.length < 5) break;
    const found = lines.findIndex((line) => line.includes(start));
    if (found >= 0) return found;
  }
  return null;
}

/**
 * Sent by Rust while photos and scanned pages are read; `page` counts from 0. Stored text is too quick
 * to need it.
 */
type Progress = { page: number; pages: number } & (
  | { step: "prepare" }
  /** The clean picture is ready: `loadPhotoAsRead` gives it. */
  | ({ step: "find" } & LivePicture)
  /** `total` can be more than `lines`: a photo is read in two versions, and one is shown. */
  | { step: "read"; lines: Corners[]; total: number }
  | { step: "line"; index: number | null; text: string; done: number }
);

type LivePicture = Pick<PhotoView, "cleaning" | "width" | "height">;

/** What is known so far about the page being read, put together from the `Progress` messages. */
export type LivePage = {
  page: number;
  pages: number;
  picture: LivePicture | null;
  /** Null until the lines are found; a line's text is null until it is read. */
  lines: { corners: Corners; text: string | null }[] | null;
  done: number;
  total: number;
};

export function follow(before: LivePage | null, progress: Progress): LivePage {
  const { page, pages } = progress;
  const now = before?.page === page ? before : { page, pages, picture: null, lines: null, done: 0, total: 0 };
  switch (progress.step) {
    case "prepare":
      return now;
    case "find":
      return { ...now, picture: progress };
    case "read":
      return { ...now, total: progress.total, lines: progress.lines.map((corners) => ({ corners, text: null })) };
    case "line": {
      const { index, text, done } = progress;
      const lines = now.lines?.map((line, i) => (i === index ? { ...line, text } : line)) ?? null;
      // Several lines are read at once, so the messages can arrive out of order.
      return { ...now, lines, done: Math.max(now.done, done) };
    }
  }
}

/** Reads the text of the selection on this computer (DOCX, PDF, photos; pictures go through OCR). */
export const extractText = (files: FileInfo[], onProgress: (progress: Progress) => void) =>
  callRust<Extraction>("extract_text", {
    paths: files.map((f) => f.path),
    onProgress: new Channel<Progress>(onProgress),
  });

/** The picture the OCR read for a page, counted from 0. */
export const loadPhotoAsRead = (page: number) => loadPicture("photo_as_read", { page }, "image/jpeg");

/** Drops the last contract from Rust's memory: its pictures and its real values. */
export async function forgetContract(): Promise<void> {
  await invoke("forget_contract").catch(() => {});
}
