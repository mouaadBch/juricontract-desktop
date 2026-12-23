import { Moon, Sun } from "lucide-react";
import { useTheme } from "../lib/useTheme";

export function ThemeButton() {
  const { theme, toggleTheme } = useTheme();
  const label = theme === "dark" ? "Passer en mode clair" : "Passer en mode sombre";
  const Icon = theme === "dark" ? Sun : Moon;

  return (
    <button type="button" className="button-icon" onClick={toggleTheme} aria-label={label} title={label}>
      <Icon className="icon" size={20} aria-hidden="true" />
    </button>
  );
}
