import { ArrowDown, ArrowUp, FileText, X } from "lucide-react";
import { KIND_LABELS, formatBytes, isImage, type FileInfo, type SelectionError } from "../lib/fileInfo";
import { FileActions } from "./FileActions";

type Props = {
  files: FileInfo[];
  onChange: (files: FileInfo[]) => void;
  onError: (error: SelectionError) => void;
  /** The files can be viewed, not changed. */
  disabled?: boolean;
  /** The files of a saved contract: they no longer change. */
  saved?: boolean;
};

/** The chosen file, or the pages of a photographed contract in reading order. */
export function SelectedFiles({ files, onChange, onError, disabled = false, saved = false }: Props) {
  const pages = isImage(files[0].kind);

  function move(from: number, to: number) {
    const next = [...files];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    onChange(next);
  }

  return (
    <ol className="file-list" aria-label="Fichiers sélectionnés">
      {files.map((file, index) => (
        <li key={file.path} className="file-card">
          <span className="file-page">{pages ? index + 1 : <FileText size={18} aria-hidden="true" />}</span>
          <div className="file-text">
            <p className="file-name" dir="auto">
              {file.name}
            </p>
            <p className="file-meta">
              {KIND_LABELS[file.kind]}, {formatBytes(file.sizeBytes)}
            </p>
          </div>
          <div className="file-actions">
            <FileActions files={files} index={index} saved={saved} onError={onError} />
            {pages && !saved && files.length > 1 && (
              <>
                <button
                  type="button"
                  className="button-icon"
                  onClick={() => move(index, index - 1)}
                  disabled={disabled || index === 0}
                  aria-label={`Monter la page ${index + 1}`}
                >
                  <ArrowUp size={18} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  className="button-icon"
                  onClick={() => move(index, index + 1)}
                  disabled={disabled || index === files.length - 1}
                  aria-label={`Descendre la page ${index + 1}`}
                >
                  <ArrowDown size={18} aria-hidden="true" />
                </button>
              </>
            )}
            {!saved && (
              <button
                type="button"
                className="button-icon"
                onClick={() => onChange(files.filter((_, i) => i !== index))}
                disabled={disabled}
                aria-label={`Retirer ${file.name}`}
              >
                <X size={18} aria-hidden="true" />
              </button>
            )}
          </div>
        </li>
      ))}
    </ol>
  );
}
