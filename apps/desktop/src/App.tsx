import { MotionConfig } from "motion/react";
import { useCallback, useMemo, type ReactNode } from "react";
import { AppShell } from "./app/AppShell";
import type { Screen } from "./app/navigation";
import { TooltipProvider } from "./components/ui/tooltip";
import { DataProvider } from "./data/DataProvider";
import { InsightsProvider } from "./data/InsightsContext";
import { NotificationCenterProvider } from "./data/NotificationCenter";
import type { DataSource } from "./data/source";
import { useDesktopSettings } from "./hooks/useDesktopSettings";
import { createInsightsClient, type InsightPreferences, type InsightsClient } from "./lib/insights";
import { createNotificationClient, type NotificationPreferences } from "./lib/notifications";
import { isDesktopRuntime, type DesktopSettings, type SettingsClient } from "./lib/settings";
import { SettingsScreen, type SettingKey } from "./screens/SettingsScreen";

type Setter = (client: SettingsClient, value: boolean) => Promise<DesktopSettings>;

const SETTERS: Record<SettingKey, Setter> = {
  widgetVisible: (client, value) => client.setWidgetVisible(value),
  widgetAlwaysOnTop: (client, value) => client.setWidgetAlwaysOnTop(value),
  notificationsEnabled: (client, value) => client.setNotificationsEnabled(value),
  launchOnStartup: (client, value) => client.setLaunchOnStartup(value),
  widgetExpanded: (client, value) => client.setWidgetExpanded(value),
};

interface AppProps {
  source: DataSource;
  /** Overrides the notification backend (tests). Defaults to the desktop backend when present. */
  notificationClient?: ReturnType<typeof createNotificationClient> | null;
  /** Overrides the intelligence backend (tests). Defaults to the desktop backend when present. */
  insightsClient?: InsightsClient | null;
  previewControls?: ReactNode;
  initialScreen?: Screen;
}

/** Dashboard window. Activity comes from `source`; desktop settings from the Tauri backend. */
export function App({
  source,
  previewControls,
  initialScreen,
  notificationClient,
  insightsClient,
}: AppProps) {
  const { state, run, client } = useDesktopSettings();
  const onSessionRequest = useMemo(
    () => (isDesktopRuntime() ? client.onNavigate : undefined),
    [client],
  );
  const onChange = useCallback(
    (key: SettingKey, value: boolean) => run((client) => SETTERS[key](client, value)),
    [run],
  );
  const onNotificationPreferencesChange = useCallback(
    (preferences: NotificationPreferences) =>
      run((client) => client.setNotificationPreferences(preferences)),
    [run],
  );
  const onInsightPreferencesChange = useCallback(
    (preferences: InsightPreferences) => run((client) => client.setInsightPreferences(preferences)),
    [run],
  );
  const insights = useMemo(
    () =>
      insightsClient !== undefined
        ? insightsClient
        : isDesktopRuntime()
          ? createInsightsClient()
          : null,
    [insightsClient],
  );
  const notifications = useMemo(
    () =>
      notificationClient !== undefined
        ? notificationClient
        : isDesktopRuntime()
          ? createNotificationClient()
          : null,
    [notificationClient],
  );
  return (
    <MotionConfig reducedMotion="user">
      <TooltipProvider delayDuration={300}>
        <DataProvider source={source}>
          <NotificationCenterProvider client={notifications}>
            <InsightsProvider client={insights}>
              <AppShell
                initialScreen={initialScreen}
                onSessionRequest={onSessionRequest}
                previewControls={previewControls}
                settings={(params) => (
                  <SettingsScreen
                    key={params.settingsSection ?? ""}
                    initialSection={params.settingsSection}
                    desktop={state}
                    onDesktopChange={onChange}
                    onNotificationPreferencesChange={onNotificationPreferencesChange}
                    onInsightPreferencesChange={onInsightPreferencesChange}
                    insightsClient={insights}
                  />
                )}
              />
            </InsightsProvider>
          </NotificationCenterProvider>
        </DataProvider>
      </TooltipProvider>
    </MotionConfig>
  );
}
