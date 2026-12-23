import { useState } from "react";
import {
  KIND_LABELS,
  formatBytes,
  isImage,
  loadImageUrl,
  loadPdfPageUrl,
  openInDefaultApp,
  pdfPageCount,
  type FileInfo,
  type SelectionError,
} from "../lib/fileInfo";
import { PagePreview, type PreviewSource } from "./PagePreview";

type Props = {
  files: FileInfo[];
  onChange: (files: FileInfo[]) => void;
  onError: (error: SelectionError) => void;
  /** While the contract is being read: the files can be viewed, not changed. */
  disabled?: boolean;
};

function EyeIcon() {
  return (
    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z" />
      <circle cx="12" cy="12" r="3" />
    </svg>
  );
}

/** The chosen file, or the pages of a photographed contract in reading order. */
export function SelectedFiles({ files, onChange, onError, disabled = false }: Props) {
  const pages = files.length > 1 || isImage(files[0].kind);
  const [preview, setPreview] = useState<PreviewSource | null>(null);

  async function show(file: FileInfo, index: number) {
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
          openExternal: () => openInDefaultApp(file).catch((e) => onError(e as SelectionError)),
        });
      } else {
        // DOCX: no in-app layout view; its text will be shown after extraction.
        await openInDefaultApp(file);
      }
    } catch (error) {
      onError(error as SelectionError);
    }
  }

  function move(from: number, to: number) {
    const next = [...files];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    onChange(next);
  }

  const remove = (index: number) => onChange(files.filter((_, i) => i !== index));

  return (
    <section className="file-list" aria-label="Fichiers sélectionnés">
      {pages && (
        <p className="file-list-hint">
          {files.length} page{files.length > 1 ? "s" : ""} — déposez d'autres photos pour ajouter des pages.
        </p>
      )}
      <ol>
        {files.map((file, index) => (
          <li key={file.path} className="file-card">
            {pages && <span className="file-page">{index + 1}</span>}
            <div className="file-text">
              <p className="file-name" dir="auto">
                {file.name}
              </p>
              <p className="file-meta">
                {KIND_LABELS[file.kind]} · {formatBytes(file.sizeBytes)}
              </p>
            </div>
            <div className="file-actions">
              <button
                type="button"
                className="button-icon"
                onClick={() => show(file, index)}
                aria-label={`Voir ${file.name}`}
                title={file.kind === "docx" ? "Ouvrir dans l'application par défaut" : "Voir"}
              >
                <EyeIcon />
              </button>
              {pages && (
                <>
                  <button
                    type="button"
                    className="button-icon"
                    onClick={() => move(index, index - 1)}
                    disabled={disabled || index === 0}
                    aria-label={`Monter la page ${index + 1}`}
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    className="button-icon"
                    onClick={() => move(index, index + 1)}
                    disabled={disabled || index === files.length - 1}
                    aria-label={`Descendre la page ${index + 1}`}
                  >
                    ↓
                  </button>
                </>
              )}
              <button
                type="button"
                className="button-icon"
                onClick={() => remove(index)}
                disabled={disabled}
                aria-label={`Retirer ${file.name}`}
              >
                ✕
              </button>
            </div>
          </li>
        ))}
      </ol>
      {preview && <PagePreview source={preview} onClose={() => setPreview(null)} />}
    </section>
  );
}
