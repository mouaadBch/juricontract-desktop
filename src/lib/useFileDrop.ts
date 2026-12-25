import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useRef, useState } from "react";

/**
 * Files dropped anywhere on the window. Returns true while some are held over it.
 * It goes through Tauri, not the browser: only Tauri gives the file's real path on disk.
 */
export function useFileDrop(onPaths: (paths: string[]) => void): boolean {
  const [dragging, setDragging] = useState(false);
  // The listener is registered once; it reads the latest one through this ref.
  const latest = useRef(onPaths);
  latest.current = onPaths;

  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      // The user has a question to answer first.
      const asked = document.querySelector("dialog[open]") !== null;
      setDragging(!asked && (payload.type === "enter" || payload.type === "over"));
      if (payload.type === "drop" && !asked) latest.current(payload.paths);
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  return dragging;
}
