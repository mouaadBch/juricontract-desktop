import { KIND_LABELS, formatBytes, isImage, type FileInfo } from "../lib/fileInfo";

type Props = {
  files: FileInfo[];
  onChange: (files: FileInfo[]) => void;
};

/** The chosen file, or the pages of a photographed contract in reading order. */
export function SelectedFiles({ files, onChange }: Props) {
  const pages = files.length > 1 || isImage(files[0].kind);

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
              {pages && (
                <>
                  <button
                    type="button"
                    className="button-icon"
                    onClick={() => move(index, index - 1)}
                    disabled={index === 0}
                    aria-label={`Monter la page ${index + 1}`}
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    className="button-icon"
                    onClick={() => move(index, index + 1)}
                    disabled={index === files.length - 1}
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
                aria-label={`Retirer ${file.name}`}
              >
                ✕
              </button>
            </div>
          </li>
        ))}
      </ol>
    </section>
  );
}
