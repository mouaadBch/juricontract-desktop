import { Download, Eye } from "lucide-react";
import { useState } from "react";
import { copySavedFile } from "../lib/contracts";
import {
  isImage,
  loadImageUrl,
  loadPdfPageUrl,
  openInDefaultApp,
  pdfPageCount,
  type FileInfo,
  type SelectionError,
} from "../lib/fileInfo";
import { type StoreErrorCode, storeErrorMessage } from "../lib/store";
import { PagePreview, type PreviewSource } from "./PagePreview";

type Props = {
  files: FileInfo[];
  /** Which one of them the buttons are for. */
  index: number;
  /** The files of a saved contract are read from the database. */
  saved: boolean;
  onError: (error: SelectionError) => void;
};

/** The buttons of a file: look at it, or get a saved one back. */
export function FileActions({ files, index, saved, onError }: Props) {
  const file = files[index];
  const [preview, setPreview] = useState<PreviewSource | null>(null);
  const [notCopied, setNotCopied] = useState<StoreErrorCode | null>(null);

  async function show() {
    try {
      if (isImage(file.kind)) {
        // Photos: the preview flips through every page of the selection, starting at this one.
        setPreview({
          pageCount: files.length,
          startPage: index,
          title: (i) => files[i].name,
          loadPage: (i) => loadImageUrl(files[i]),
        });
      } else if (file.kind === "pdf") {
        const pageCount = await pdfPageCount(file);
        setPreview({
          pageCount,
          startPage: 0,
          title: () => file.name,
          loadPage: (i) => loadPdfPageUrl(file, i),
          // A saved file has no place on disk that another app could open.
          openExternal: saved ? undefined : () => openInDefaultApp(file).catch((e) => onError(e as SelectionError)),
        });
      } else {
        // DOCX: no in-app layout view.
        await openInDefaultApp(file);
      }
    } catch (error) {
      onError(error as SelectionError);
    }
  }

  return (
    <>
      {!(saved && file.kind === "docx") && (
        <button
          type="button"
          className="button-icon"
          onClick={show}
          aria-label={`Voir ${file.name}`}
          title={file.kind === "docx" ? "Ouvrir dans l'application par défaut" : "Voir"}
        >
          <Eye size={18} aria-hidden="true" />
        </button>
      )}
      {saved && (
        <button
          type="button"
          className="button-icon"
          onClick={() => {
            setNotCopied(null);
            copySavedFile(file).catch(setNotCopied);
          }}
          aria-label={`Enregistrer une copie de ${file.name}`}
          title="Enregistrer une copie"
        >
          <Download size={18} aria-hidden="true" />
        </button>
      )}
      {notCopied && (
        <span className="field-error" role="alert">
          {storeErrorMessage(notCopied)}
        </span>
      )}
      {preview && <PagePreview source={preview} onClose={() => setPreview(null)} />}
    </>
  );
}
