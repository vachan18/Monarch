import { invoke as tauriInvoke, isTauri } from "@tauri-apps/api/core";
import { listen as tauriListen, type UnlistenFn } from "@tauri-apps/api/event";
import type { InsightPreferences } from "./insights";
import type { NotificationPreferences } from "./notifications";

/** Mirrors `SettingsView` in `src-tauri/src/actions.rs`. */
export interface DesktopSettings {
  widgetVisible: boolean;
  widgetAlwaysOnTop: boolean;
  widgetExpanded: boolean;
  notificationsEnabled: boolean;
  launchOnStartup: boolean;
  notifications: NotificationPreferences;
  insights: InsightPreferences;
}

/** Event emitted by the backend after any settings change (tray, dashboard or widget). */
export const SETTINGS_CHANGED_EVENT = "settings-changed";

/** Sent to the dashboard only, asking it to open a session (`DASHBOARD_NAVIGATE_EVENT`). */
export const DASHBOARD_NAVIGATE_EVENT = "dashboard-navigate";

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
type Listen = <T>(event: string, handler: (event: { payload: T }) => void) => Promise<UnlistenFn>;

export interface SettingsClient {
  get(): Promise<DesktopSettings>;
  setWidgetVisible(visible: boolean): Promise<DesktopSettings>;
  setWidgetExpanded(expanded: boolean): Promise<DesktopSettings>;
  setWidgetAlwaysOnTop(enabled: boolean): Promise<DesktopSettings>;
  setNotificationsEnabled(enabled: boolean): Promise<DesktopSettings>;
  setLaunchOnStartup(enabled: boolean): Promise<DesktopSettings>;
  setNotificationPreferences(preferences: NotificationPreferences): Promise<DesktopSettings>;
  setInsightPreferences(preferences: InsightPreferences): Promise<DesktopSettings>;
  /** Shows the dashboard; on the session with this key (`agent:id`) when given. */
  showDashboard(sessionId?: string): Promise<void>;
  onChange(handler: (settings: DesktopSettings) => void): Promise<UnlistenFn>;
  /** Dashboard only: the widget asked to open a session. */
  onNavigate(handler: (sessionId: string) => void): Promise<UnlistenFn>;
}

/**
 * Typed wrapper around the backend commands. `invoke`/`listen` are injectable for tests.
 * Command names must match `build.rs` and the window capabilities.
 */
export function createSettingsClient(
  invoke: Invoke = tauriInvoke,
  listen: Listen = tauriListen,
): SettingsClient {
  return {
    get: () => invoke("get_settings"),
    setWidgetVisible: (visible) => invoke("set_widget_visible", { visible }),
    setWidgetExpanded: (expanded) => invoke("set_widget_expanded", { expanded }),
    setWidgetAlwaysOnTop: (enabled) => invoke("set_widget_always_on_top", { enabled }),
    setNotificationsEnabled: (enabled) => invoke("set_notifications_enabled", { enabled }),
    setLaunchOnStartup: (enabled) => invoke("set_launch_on_startup", { enabled }),
    setNotificationPreferences: (preferences) =>
      invoke("set_notification_preferences", { preferences }),
    setInsightPreferences: (preferences) => invoke("set_insight_preferences", { preferences }),
    showDashboard: (sessionId) =>
      sessionId === undefined ? invoke("show_dashboard") : invoke("show_dashboard", { sessionId }),
    onChange: (handler) =>
      listen<DesktopSettings>(SETTINGS_CHANGED_EVENT, (event) => handler(event.payload)),
    onNavigate: (handler) =>
      listen<{ sessionId: string }>(DASHBOARD_NAVIGATE_EVENT, (event) =>
        handler(event.payload.sessionId),
      ),
  };
}

/** True inside the Monarch desktop app; false in a plain browser (e.g. `pnpm dev`). */
export function isDesktopRuntime(): boolean {
  return isTauri();
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Unexpected error";
}
