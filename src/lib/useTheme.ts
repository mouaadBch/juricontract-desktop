import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";

export type Theme = "light" | "dark";

const STORAGE_KEY = "theme";

/**
 * Light or dark. The app follows the computer until the user picks one, which is then remembered.
 * index.html sets the first `data-theme`, before anything is drawn.
 */
export function useTheme() {
  const [theme, setTheme] = useState(() => document.documentElement.dataset.theme as Theme);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    // The title bar belongs to the system: it only needs telling when the user picked a theme.
    if (localStorage.getItem(STORAGE_KEY)) {
      getCurrentWindow().setTheme(theme).catch(console.error);
    }
  }, [theme]);

  useEffect(() => {
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const followComputer = () => {
      if (!localStorage.getItem(STORAGE_KEY)) setTheme(dark.matches ? "dark" : "light");
    };
    dark.addEventListener("change", followComputer);
    return () => dark.removeEventListener("change", followComputer);
  }, []);

  function toggleTheme() {
    const next = theme === "dark" ? "light" : "dark";
    localStorage.setItem(STORAGE_KEY, next);
    setTheme(next);
  }

  return { theme, toggleTheme };
}
