import i18n from "./i18n";
import type { AppSettings } from "./types";

const media = window.matchMedia("(prefers-color-scheme: dark)");
let current: AppSettings["theme"] = "system";
const listeners = new Set<() => void>();

export function isDark(): boolean {
  return current === "dark" || (current === "system" && media.matches);
}

export function applyTheme(theme: AppSettings["theme"]) {
  current = theme;
  document.documentElement.dataset.theme = isDark() ? "dark" : "light";
  listeners.forEach((l) => l());
}

media.addEventListener("change", () => applyTheme(current));

export function onThemeChange(l: () => void) {
  listeners.add(l);
  return () => listeners.delete(l);
}

export function applyLanguage(lang: AppSettings["language"]) {
  const resolved = lang === "auto" ? (navigator.language.toLowerCase().startsWith("tr") ? "tr" : "en") : lang;
  void i18n.changeLanguage(resolved);
  document.documentElement.lang = resolved;
}
