import { MotionConfig } from "motion/react";
import { useCallback, type ReactNode } from "react";
import { AppShell } from "./app/AppShell";
import type { Screen } from "./app/navigation";
import { PreferencesProvider } from "./app/preferences";
import { TooltipProvider } from "./components/ui/tooltip";
import { DataProvider } from "./data/DataProvider";
import type { DataSource } from "./data/source";
import { useDesktopSettings } from "./hooks/useDesktopSettings";
import type { DesktopSettings, SettingsClient } from "./lib/settings";
import { SettingsScreen, type SettingKey } from "./screens/SettingsScreen";

type Setter = (client: SettingsClient, value: boolean) => Promise<DesktopSettings>;

const SETTERS: Record<SettingKey, Setter> = {
  widgetVisible: (client, value) => client.setWidgetVisible(value),
  widgetAlwaysOnTop: (client, value) => client.setWidgetAlwaysOnTop(value),
  notificationsEnabled: (client, value) => client.setNotificationsEnabled(value),
  launchOnStartup: (client, value) => client.setLaunchOnStartup(value),
};

interface AppProps {
  source: DataSource;
  previewControls?: ReactNode;
  initialScreen?: Screen;
}

/** Dashboard window. Activity comes from `source`; desktop settings from the Tauri backend. */
export function App({ source, previewControls, initialScreen }: AppProps) {
  const { state, run } = useDesktopSettings();
  const onChange = useCallback(
    (key: SettingKey, value: boolean) => run((client) => SETTERS[key](client, value)),
    [run],
  );
  return (
    <MotionConfig reducedMotion="user">
      <TooltipProvider delayDuration={300}>
        <PreferencesProvider>
          <DataProvider source={source}>
            <AppShell
              initialScreen={initialScreen}
              previewControls={previewControls}
              settings={<SettingsScreen desktop={state} onDesktopChange={onChange} />}
            />
          </DataProvider>
        </PreferencesProvider>
      </TooltipProvider>
    </MotionConfig>
  );
}
