import { createContext, use, useMemo, useState, type ReactNode } from "react";

/**
 * Alert, voice and AI preferences. Held in memory for this UI phase only; they will be
 * persisted by the backend together with the notification engine and AI adapters.
 */
export interface Preferences {
  notifyAttention: boolean;
  notifyCompleted: boolean;
  notifyFailed: boolean;
  soundEnabled: boolean;
  voiceEnabled: boolean;
  aiProvider: "off" | "anthropic" | "google";
  aiSummaries: boolean;
}

export const DEFAULT_PREFERENCES: Preferences = {
  notifyAttention: true,
  notifyCompleted: true,
  notifyFailed: true,
  soundEnabled: true,
  voiceEnabled: false,
  aiProvider: "off",
  aiSummaries: false,
};

interface PreferencesContextValue {
  preferences: Preferences;
  update: <K extends keyof Preferences>(key: K, value: Preferences[K]) => void;
}

const PreferencesContext = createContext<PreferencesContextValue | null>(null);

export function PreferencesProvider({ children }: { children: ReactNode }) {
  const [preferences, setPreferences] = useState(DEFAULT_PREFERENCES);
  const value = useMemo<PreferencesContextValue>(
    () => ({
      preferences,
      update: (key, value) => setPreferences((current) => ({ ...current, [key]: value })),
    }),
    [preferences],
  );
  return <PreferencesContext value={value}>{children}</PreferencesContext>;
}

export function usePreferences(): PreferencesContextValue {
  const context = use(PreferencesContext);
  if (!context) throw new Error("usePreferences must be used inside <PreferencesProvider>");
  return context;
}
