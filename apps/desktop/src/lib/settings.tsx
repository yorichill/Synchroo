// Launcher settings, loaded once and shared by every page.

import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { api, DEFAULT_SETTINGS, type Settings } from "./api";

interface SettingsContextValue {
  settings: Settings;
  loaded: boolean;
  /** Save a change; resolves with the saved settings, rejects with the error text. */
  update: (change: Partial<Settings>) => Promise<Settings>;
  /** Replace with settings returned by another command (manual games…). */
  replace: (settings: Settings) => void;
}

const SettingsContext = createContext<SettingsContextValue>({
  settings: DEFAULT_SETTINGS,
  loaded: false,
  update: async () => DEFAULT_SETTINGS,
  replace: () => undefined,
});

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    api
      .getSettings()
      .then(setSettings)
      .catch(() => undefined)
      .finally(() => setLoaded(true));
  }, []);

  const update = useCallback(
    async (change: Partial<Settings>) => {
      const saved = await api.saveSettings({ ...settings, ...change });
      setSettings(saved);
      return saved;
    },
    [settings],
  );

  return (
    <SettingsContext.Provider value={{ settings, loaded, update, replace: setSettings }}>
      {children}
    </SettingsContext.Provider>
  );
}

export function useSettings() {
  return useContext(SettingsContext);
}

/** "dark" or "light" for a theme setting, following the system for "system". */
export type ResolvedTheme = "dark" | "light" | "pastel" | "pastel-night";

export function useResolvedTheme(theme: Settings["theme"]): ResolvedTheme {
  const query = "(prefers-color-scheme: light)";
  const [systemLight, setSystemLight] = useState(
    () => typeof window !== "undefined" && window.matchMedia?.(query).matches,
  );
  useEffect(() => {
    const m = window.matchMedia?.(query);
    if (!m) return;
    const on = (e: MediaQueryListEvent) => setSystemLight(e.matches);
    m.addEventListener("change", on);
    return () => m.removeEventListener("change", on);
  }, []);
  if (theme === "system") return systemLight ? "light" : "dark";
  return theme;
}
