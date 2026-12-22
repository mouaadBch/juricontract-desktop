import { invoke } from "@tauri-apps/api/core";
import type { FileErrorCode, FileInfo, SelectionError } from "./fileInfo";

/** Mirrors `Extraction` and `ExtractedPage` in src-tauri/src/extract.rs. */
export type ExtractedPage = {
  text: string;
  /** No usable text layer (a scan or a photo): this page waits for OCR. */
  needsOcr: boolean;
};

export type Extraction = {
  pages: ExtractedPage[];
  /** Direction of most of the text: "rtl" when Arabic letters outnumber Latin ones. */
  direction: "rtl" | "ltr";
};

/** Reads the text of the selection on this computer (DOCX, digital PDF; photos wait for OCR). */
export async function extractText(files: FileInfo[]): Promise<Extraction> {
  try {
    return await invoke<Extraction>("extract_text", { paths: files.map((f) => f.path) });
  } catch (error) {
    const refused = error as Partial<SelectionError>;
    throw {
      code: (refused?.code ?? "unreadable") as FileErrorCode,
      fileName: refused?.fileName ?? null,
    } satisfies SelectionError;
  }
}
