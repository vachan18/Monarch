import { useCallback } from "react";
import { DashboardView, type SettingKey } from "./dashboard/DashboardView";
import { useDesktopSettings } from "./hooks/useDesktopSettings";
import type { DesktopSettings, SettingsClient } from "./lib/settings";

type Setter = (client: SettingsClient, value: boolean) => Promise<DesktopSettings>;

const SETTERS: Record<SettingKey, Setter> = {
  widgetVisible: (client, value) => client.setWidgetVisible(value),
  widgetAlwaysOnTop: (client, value) => client.setWidgetAlwaysOnTop(value),
  notificationsEnabled: (client, value) => client.setNotificationsEnabled(value),
  launchOnStartup: (client, value) => client.setLaunchOnStartup(value),
};

/** Dashboard window. */
export function App() {
  const { state, run } = useDesktopSettings();
  const onChange = useCallback(
    (key: SettingKey, value: boolean) => run((client) => SETTERS[key](client, value)),
    [run],
  );
  return <DashboardView state={state} onChange={onChange} />;
}
