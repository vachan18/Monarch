import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AgentKind } from "@monarch/event-schema";
import type { AppNotification, NotificationKind } from "../domain/types";

/** Mirrors `monarch_notify::Priority`. Ordered from least to most urgent. */
export const PRIORITIES = ["low", "normal", "high", "critical"] as const;
export type Priority = (typeof PRIORITIES)[number];

export const PRIORITY_LABEL: Record<Priority, string> = {
  low: "Low",
  normal: "Normal",
  high: "High",
  critical: "Critical",
};

/** Mirrors `monarch_notify::Category`. */
export const CATEGORIES = [
  "permission_required",
  "agent_error",
  "task_completed",
  "build_failed",
  "tests_failed",
  "build_completed",
  "tests_completed",
  "agent_started",
  "tool_completed",
  "tool_failed",
  "session_ended",
  "tool_activity",
  "file_activity",
] as const;
export type NotificationCategory = (typeof CATEGORIES)[number];

export const CATEGORY_META: Record<
  NotificationCategory,
  { label: string; defaultPriority: Priority; kind: NotificationKind }
> = {
  permission_required: {
    label: "Permission or input required",
    defaultPriority: "critical",
    kind: "attention",
  },
  agent_error: { label: "Agent error", defaultPriority: "critical", kind: "failed" },
  task_completed: { label: "Task completed", defaultPriority: "high", kind: "completed" },
  build_failed: { label: "Build failed", defaultPriority: "high", kind: "failed" },
  tests_failed: { label: "Tests failed", defaultPriority: "high", kind: "failed" },
  build_completed: { label: "Build succeeded", defaultPriority: "normal", kind: "completed" },
  tests_completed: { label: "Tests passed", defaultPriority: "normal", kind: "completed" },
  agent_started: { label: "Agent started", defaultPriority: "normal", kind: "info" },
  tool_completed: { label: "Tool completed", defaultPriority: "normal", kind: "info" },
  tool_failed: { label: "Tool failed", defaultPriority: "normal", kind: "failed" },
  session_ended: { label: "Session ended", defaultPriority: "low", kind: "info" },
  tool_activity: { label: "Tool activity", defaultPriority: "low", kind: "info" },
  file_activity: { label: "File saved", defaultPriority: "low", kind: "info" },
};

/** Mirrors `monarch_notify::AlertStyle`. */
export type AlertStyle = "voice" | "sound" | "silent";

/** Mirrors `monarch_notify::VoiceProvider`. */
export type VoiceProvider = "eleven_labs" | "windows";

/** "Bunty – Smart Friendly Assistant", the default ElevenLabs voice. */
export const DEFAULT_ELEVENLABS_VOICE_ID = "ibbx9zDYGvLgtYzRbqqG";
export const DEFAULT_ELEVENLABS_VOICE_NAME = "Bunty – Smart Friendly Assistant";

/** Same rule as the backend: ASCII letters and digits, 1–64 characters. */
export function isValidVoiceId(id: string): boolean {
  return /^[A-Za-z0-9]{1,64}$/.test(id);
}

export interface QuietHours {
  enabled: boolean;
  /** Minutes after local midnight. */
  startMinute: number;
  endMinute: number;
  allowCritical: boolean;
}

export interface AgentPreferences {
  enabled: boolean;
  minPriority: Priority;
}

/** Mirrors `monarch_notify::NotificationPreferences` (camelCase). */
export interface NotificationPreferences {
  toastMinPriority: Priority;
  historyMinPriority: Priority;
  alertStyle: AlertStyle;
  soundMinPriority: Priority;
  soundVolume: number;
  voiceMinPriority: Priority;
  voiceProvider: VoiceProvider;
  elevenlabsVoiceId: string;
  voiceName: string | null;
  voiceVolume: number;
  voiceRate: number;
  quietHours: QuietHours;
  agents: Record<"claudeCode" | "antigravity" | "vscode", AgentPreferences>;
  /** Overrides keyed by category; categories not listed use their default priority. */
  priorities: Partial<Record<NotificationCategory, Priority>>;
}

export const AGENT_PREFERENCE_KEY: Record<AgentKind, keyof NotificationPreferences["agents"]> = {
  claude_code: "claudeCode",
  antigravity: "antigravity",
  vscode: "vscode",
};

/** Mirrors `NotificationRecord` in `monarch-storage`. */
export interface NotificationRecord {
  id: number;
  agent: AgentKind;
  sessionId: string;
  eventSeq: number;
  category: string;
  priority: string;
  title: string;
  body: string;
  workspace?: string;
  createdAtMs: number;
  readAtMs?: number;
  observedContext?: string;
  aiContext?: string;
}

/** Mirrors `SystemStatus` in `src-tauri/src/notifications/mod.rs`. */
export interface NotificationSystemStatus {
  supported: boolean;
  notificationsEnabled: boolean;
  doNotDisturb: boolean;
}

export interface VoiceInfo {
  name: string;
  language: string;
}

/** Mirrors `CloudStatus` in `src-tauri/src/notifications/elevenlabs.rs`. The key itself is never sent to the UI. */
export interface VoiceServiceStatus {
  supported: boolean;
  keyConfigured: boolean;
  lastError: string | null;
}

export const NOTIFICATIONS_CHANGED_EVENT = "notifications-changed";
export const NOTIFICATION_ACTIVATED_EVENT = "notification-activated";
export const VOICE_STATUS_CHANGED_EVENT = "voice-status-changed";

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
type Listen = <T>(event: string, handler: (event: { payload: T }) => void) => Promise<UnlistenFn>;

export interface NotificationClient {
  history(): Promise<NotificationRecord[]>;
  setRead(id: number, read: boolean): Promise<void>;
  markAllRead(): Promise<void>;
  dismiss(id: number): Promise<void>;
  clear(): Promise<void>;
  systemStatus(): Promise<NotificationSystemStatus>;
  voices(): Promise<VoiceInfo[]>;
  test(priority: Priority): Promise<void>;
  voiceStatus(): Promise<VoiceServiceStatus>;
  setElevenLabsKey(apiKey: string): Promise<VoiceServiceStatus>;
  removeElevenLabsKey(): Promise<VoiceServiceStatus>;
  onVoiceStatusChanged(handler: () => void): Promise<UnlistenFn>;
  onChanged(handler: () => void): Promise<UnlistenFn>;
  /** The user clicked a Windows notification. */
  onActivated(handler: (notificationId: number) => void): Promise<UnlistenFn>;
}

/** Typed wrapper around the notification commands; names must match `build.rs`. */
export function createNotificationClient(
  invoke: Invoke = tauriInvoke,
  listen: Listen = tauriListen,
): NotificationClient {
  return {
    history: () => invoke("get_notification_history"),
    setRead: (id, read) => invoke("set_notification_read", { id, read }),
    markAllRead: () => invoke("mark_all_notifications_read"),
    dismiss: (id) => invoke("dismiss_notification", { id }),
    clear: () => invoke("clear_notifications"),
    systemStatus: () => invoke("get_notification_system_status"),
    voices: () => invoke("list_voices"),
    test: (priority) => invoke("test_announcement", { priority }),
    voiceStatus: () => invoke("get_voice_service_status"),
    setElevenLabsKey: (apiKey) => invoke("set_elevenlabs_api_key", { apiKey }),
    removeElevenLabsKey: () => invoke("remove_elevenlabs_api_key"),
    onVoiceStatusChanged: (handler) => listen(VOICE_STATUS_CHANGED_EVENT, () => handler()),
    onChanged: (handler) => listen(NOTIFICATIONS_CHANGED_EVENT, () => handler()),
    onActivated: (handler) =>
      listen<{ notificationId: number }>(NOTIFICATION_ACTIVATED_EVENT, (event) =>
        handler(event.payload.notificationId),
      ),
  };
}

function isCategory(value: string): value is NotificationCategory {
  return (CATEGORIES as readonly string[]).includes(value);
}

function isPriority(value: string): value is Priority {
  return (PRIORITIES as readonly string[]).includes(value);
}

/** Converts a stored notification to the dashboard view model. */
export function toAppNotification(record: NotificationRecord): AppNotification {
  const category = isCategory(record.category) ? record.category : undefined;
  return {
    id: String(record.id),
    kind: category ? CATEGORY_META[category].kind : "info",
    title: record.title,
    body: record.body,
    agent: record.agent,
    sessionId: record.sessionId,
    createdAtMs: record.createdAtMs,
    read: record.readAtMs !== undefined,
    priority: isPriority(record.priority) ? record.priority : undefined,
    categoryLabel: category ? CATEGORY_META[category].label : undefined,
    workspace: record.workspace,
    observedContext: record.observedContext,
    aiContext: record.aiContext,
  };
}

/** The effective priority of a category: the user's override or the default. */
export function priorityFor(
  preferences: NotificationPreferences,
  category: NotificationCategory,
): Priority {
  return preferences.priorities[category] ?? CATEGORY_META[category].defaultPriority;
}

/** Returns preferences with `category` set to `priority` (defaults are stored as no override). */
export function withPriority(
  preferences: NotificationPreferences,
  category: NotificationCategory,
  priority: Priority,
): NotificationPreferences {
  const priorities = { ...preferences.priorities };
  if (priority === CATEGORY_META[category].defaultPriority) delete priorities[category];
  else priorities[category] = priority;
  return { ...preferences, priorities };
}

/** 0–1439 minutes → "HH:MM" (the value format of `<input type="time">`). */
export function minutesToTime(minutes: number): string {
  const normalized = ((Math.trunc(minutes) % 1440) + 1440) % 1440;
  const h = Math.floor(normalized / 60);
  const m = normalized % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

/** "HH:MM" → minutes after midnight, or null if the value is not a valid time. */
export function timeToMinutes(value: string): number | null {
  const match = /^(\d{2}):(\d{2})$/.exec(value);
  if (!match) return null;
  const h = Number(match[1]);
  const m = Number(match[2]);
  return h < 24 && m < 60 ? h * 60 + m : null;
}
