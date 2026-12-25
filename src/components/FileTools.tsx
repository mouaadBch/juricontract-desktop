import { Columns2, Images } from "lucide-react";
import { useState } from "react";
import type { FileInfo, SelectionError } from "../lib/fileInfo";
import { Dialog } from "./Dialog";
import { FileActions } from "./FileActions";
import { SelectedFiles } from "./SelectedFiles";

type Props = {
  files: FileInfo[];
  saved: boolean;
  /** Whether the pictures are shown next to the text, or null when there are none. */
  picture: boolean | null;
  onPicture: (shown: boolean) => void;
  /** Other pages, or another order: the contract must be read again. */
  onFiles: (files: FileInfo[]) => void;
  onError: (error: SelectionError) => void;
};

/** One line above the contract: its original files, and their pictures. */
export function FileTools({ files, saved, picture, onPicture, onFiles, onError }: Props) {
  const [listed, setListed] = useState(false);
  return (
    <div className="file-tools">
      {picture !== null && (
        <button type="button" className="button-secondary" aria-pressed={picture} onClick={() => onPicture(!picture)}>
          <Columns2 className="icon" size={18} aria-hidden="true" />
          Image d'origine
        </button>
      )}
      {files.length > 1 ? (
        <button type="button" className="button-secondary" onClick={() => setListed(true)}>
          <Images className="icon" size={18} aria-hidden="true" />
          {files.length} photos
        </button>
      ) : (
        <>
          <bdi className="file-name">{files[0].name}</bdi>
          <FileActions files={files} index={0} saved={saved} onError={onError} />
        </>
      )}
      {listed && (
        <Dialog title="Fichiers d'origine" onClose={() => setListed(false)}>
          <div className="listed-files">
            <SelectedFiles
              files={files}
              onChange={(next) => {
                setListed(false);
                onFiles(next);
              }}
              onError={onError}
              saved={saved}
            />
          </div>
          <div className="dialog-actions">
            <button type="button" className="button-primary" onClick={() => setListed(false)}>
              Fermer
            </button>
          </div>
        </Dialog>
      )}
    </div>
  );
}
