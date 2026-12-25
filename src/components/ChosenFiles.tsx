import { ArrowLeft, Plus } from "lucide-react";
import type { ReactNode } from "react";
import { isImage, pickFiles, type FileInfo, type SelectionError } from "../lib/fileInfo";
import { SelectedFiles } from "./SelectedFiles";

type Props = {
  files: FileInfo[];
  /** What went wrong, if something did. */
  notice: ReactNode;
  busy: boolean;
  onChange: (files: FileInfo[]) => void;
  onAdd: (paths: string[]) => void;
  onError: (error: SelectionError) => void;
  onRead: () => void;
  onBack: () => void;
};

/** Before the reading: the photos of a contract, to put in order. Or a file that could not be read. */
export function ChosenFiles({ files, notice, busy, onChange, onAdd, onError, onRead, onBack }: Props) {
  const photos = isImage(files[0].kind);
  return (
    <>
      <header className="bar">
        <button type="button" className="button-icon" onClick={onBack} aria-label="Retour à l'accueil" title="Retour">
          <ArrowLeft size={20} aria-hidden="true" />
        </button>
        <div className="bar-title">
          <h1>Nouveau contrat</h1>
          {photos && <p>Mettez les pages dans l'ordre de lecture.</p>}
        </div>
        {photos && (
          <button
            type="button"
            className="button-secondary"
            onClick={async () => {
              const picked = await pickFiles();
              if (picked.length > 0) onAdd(picked);
            }}
            disabled={busy}
          >
            <Plus className="icon" size={18} aria-hidden="true" />
            Ajouter des pages
          </button>
        )}
        <button type="button" className="button-primary" onClick={onRead} disabled={busy}>
          Lire le texte
        </button>
      </header>
      <main className="desk">
        <div className="chosen-files">
          {notice}
          <SelectedFiles files={files} onChange={onChange} onError={onError} disabled={busy} />
        </div>
      </main>
    </>
  );
}
