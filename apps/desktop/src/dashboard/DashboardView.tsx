import type { DesktopSettings } from "../lib/settings";
import type { SettingsState } from "../hooks/useDesktopSettings";
import { Toggle } from "../components/Toggle";

export type SettingKey = Exclude<keyof DesktopSettings, "widgetExpanded">;

interface DashboardViewProps {
  state: SettingsState;
  onChange: (key: SettingKey, value: boolean) => void;
}

const SETTINGS: { key: SettingKey; label: string; description: string }[] = [
  {
    key: "widgetVisible",
    label: "Floating widget",
    description: "Show the compact activity widget on your desktop.",
  },
  {
    key: "widgetAlwaysOnTop",
    label: "Keep widget on top",
    description: "Keep the widget above other windows.",
  },
  {
    key: "notificationsEnabled",
    label: "Notifications",
    description:
      "Saved preference. Desktop alerts are delivered once agent integrations are available.",
  },
  {
    key: "launchOnStartup",
    label: "Launch on Windows startup",
    description: "Start DevPulse in the system tray when you sign in.",
  },
];

export function DashboardView({ state, onChange }: DashboardViewProps) {
  return (
    <main className="min-h-screen bg-slate-950 text-slate-100">
      <div className="mx-auto flex max-w-3xl flex-col gap-8 px-8 py-10">
        <header className="flex flex-col gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">DevPulse AI</h1>
          <p className="text-sm text-slate-400">
            Closing this window keeps DevPulse running in the system tray.
          </p>
        </header>

        <section
          aria-labelledby="activity-heading"
          className="rounded-xl border border-slate-800 bg-slate-900/60 p-6"
        >
          <h2 id="activity-heading" className="text-sm font-medium text-slate-300">
            Agent activity
          </h2>
          <p className="mt-2 text-sm text-slate-400">
            No agents connected. Claude Code, VS Code and Antigravity integrations arrive in
            upcoming releases.
          </p>
        </section>

        <section aria-labelledby="desktop-heading" className="flex flex-col gap-3">
          <h2 id="desktop-heading" className="text-sm font-medium text-slate-300">
            Desktop
          </h2>
          <SettingsBody state={state} onChange={onChange} />
        </section>
      </div>
    </main>
  );
}

function SettingsBody({ state, onChange }: DashboardViewProps) {
  switch (state.status) {
    case "loading":
      return <p className="text-sm text-slate-400">Loading settings…</p>;
    case "unavailable":
      return (
        <p className="text-sm text-slate-400">
          Settings are available in the DevPulse desktop app.
        </p>
      );
    case "error":
      return (
        <p role="alert" className="text-sm text-red-400">
          Could not load settings: {state.message}
        </p>
      );
    case "ready":
      return (
        <>
          {state.actionError && (
            <p role="alert" className="text-sm text-red-400">
              {state.actionError}
            </p>
          )}
          <ul className="divide-y divide-slate-800 rounded-xl border border-slate-800 bg-slate-900/60">
            {SETTINGS.map(({ key, label, description }) => (
              <li key={key} className="flex items-center justify-between gap-6 px-5 py-4">
                <div className="flex flex-col gap-0.5">
                  <span id={`${key}-label`} className="text-sm font-medium">
                    {label}
                  </span>
                  <span className="text-xs text-slate-400">{description}</span>
                </div>
                <Toggle
                  labelledBy={`${key}-label`}
                  checked={state.settings[key]}
                  onChange={(value) => onChange(key, value)}
                />
              </li>
            ))}
          </ul>
        </>
      );
  }
}
