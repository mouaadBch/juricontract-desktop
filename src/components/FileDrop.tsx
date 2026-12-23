import { Upload } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { ACCEPTED_EXTENSIONS } from "../lib/fileInfo";

type Props = {
  /** Called with every path the user picked or dropped. */
  onPaths: (paths: string[]) => void;
  disabled?: boolean;
  /** A single row, once files are chosen. */
  compact?: boolean;
};

/**
 * Drop zone + "choose a file" button.
 * Drag-and-drop goes through Tauri, not the browser: only Tauri gives the file's real path on disk.
 */
export function FileDrop({ onPaths, disabled, compact = false }: Props) {
  const [dragging, setDragging] = useState(false);
  // The listener is registered once; it reads the latest props through this ref.
  const latest = useRef({ onPaths, disabled });
  latest.current = { onPaths, disabled };

  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      const { type } = event.payload;
      if (type === "enter" || type === "over") setDragging(true);
      else if (type === "leave") setDragging(false);
      else if (type === "drop") {
        setDragging(false);
        if (!latest.current.disabled) latest.current.onPaths(event.payload.paths);
      }
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  async function chooseFile() {
    const picked = await open({
      multiple: true,
      directory: false,
      filters: [{ name: "Contrat", extensions: ACCEPTED_EXTENSIONS }],
    });
    if (picked && picked.length > 0) onPaths(picked);
  }

  return (
    <div className={`drop-zone${dragging ? " is-dragging" : ""}${compact ? " is-compact" : ""}`}>
      <span className="drop-icon" aria-hidden="true">
        <Upload size={compact ? 18 : 24} />
      </span>
      <div className="drop-words">
        <p className="drop-title">{compact ? "Déposez un autre fichier" : "Déposez votre contrat ici"}</p>
        <p className="drop-hint">Un PDF ou un DOCX, ou des photos (une par page).</p>
      </div>
      <button type="button" className={compact ? "button-secondary" : "button-primary"} onClick={chooseFile} disabled={disabled}>
        Choisir des fichiers
      </button>
    </div>
  );
}
