import { vi } from "vitest";
import type {
  NotificationClient,
  NotificationPreferences,
  NotificationRecord,
  NotificationSystemStatus,
  VoiceServiceStatus,
} from "../lib/notifications";

export const DEFAULT_PREFERENCES: NotificationPreferences = {
  toastMinPriority: "high",
  historyMinPriority: "high",
  alertStyle: "sound",
  soundMinPriority: "high",
  soundVolume: 70,
  voiceMinPriority: "high",
  voiceProvider: "eleven_labs",
  elevenlabsVoiceId: "ibbx9zDYGvLgtYzRbqqG",
  voiceName: null,
  voiceVolume: 80,
  voiceRate: 100,
  quietHours: { enabled: false, startMinute: 1320, endMinute: 420, allowCritical: true },
  agents: {
    claudeCode: { enabled: true, minPriority: "low" },
    antigravity: { enabled: true, minPriority: "low" },
    vscode: { enabled: true, minPriority: "low" },
  },
  priorities: {},
};

/** In-memory stand-in for the desktop backend. */
export function fakeNotificationClient(
  records: NotificationRecord[] = [],
  status: NotificationSystemStatus = {
    supported: true,
    notificationsEnabled: true,
    doNotDisturb: false,
  },
) {
  let history = [...records];
  let voice: VoiceServiceStatus = { supported: true, keyConfigured: false, lastError: null };
  let voiceChanged: (() => void) | undefined;
  let changed: (() => void) | undefined;
  let activated: ((id: number) => void) | undefined;
  const client = {
    history: vi.fn(async () => history),
    setRead: vi.fn(async (id: number, read: boolean) => {
      history = history.map((n) =>
        n.id === id ? { ...n, readAtMs: read ? (n.readAtMs ?? 1) : undefined } : n,
      );
      changed?.();
    }),
    markAllRead: vi.fn(async () => {
      history = history.map((n) => ({ ...n, readAtMs: n.readAtMs ?? 1 }));
      changed?.();
    }),
    dismiss: vi.fn(async (id: number) => {
      history = history.filter((n) => n.id !== id);
      changed?.();
    }),
    clear: vi.fn(async () => {
      history = [];
      changed?.();
    }),
    systemStatus: vi.fn(async () => status),
    voices: vi.fn(async () => [
      { name: "Microsoft David", language: "en-US" },
      { name: "Microsoft Zira", language: "en-US" },
    ]),
    test: vi.fn(async () => {}),
    voiceStatus: vi.fn(async () => voice),
    setElevenLabsKey: vi.fn(async (apiKey: string) => {
      if (!apiKey.trim()) throw "could not save the ElevenLabs API key: the API key is empty";
      voice = { ...voice, keyConfigured: true, lastError: null };
      return voice;
    }),
    removeElevenLabsKey: vi.fn(async () => {
      voice = { ...voice, keyConfigured: false, lastError: null };
      return voice;
    }),
    onVoiceStatusChanged: vi.fn(async (handler: () => void) => {
      voiceChanged = handler;
      return () => {
        voiceChanged = undefined;
      };
    }),
    onChanged: vi.fn(async (handler: () => void) => {
      changed = handler;
      return () => {
        changed = undefined;
      };
    }),
    onActivated: vi.fn(async (handler: (id: number) => void) => {
      activated = handler;
      return () => {
        activated = undefined;
      };
    }),
  } satisfies NotificationClient;
  return {
    client,
    /** Simulates the backend storing a new notification. */
    push(record: NotificationRecord) {
      history = [record, ...history];
      changed?.();
    },
    /** Simulates the backend reporting an ElevenLabs error. */
    voiceError(message: string) {
      voice = { ...voice, lastError: message };
      voiceChanged?.();
    },
    /** Simulates a click on a Windows notification. */
    click(id: number) {
      activated?.(id);
    },
  };
}

export function record(overrides: Partial<NotificationRecord> = {}): NotificationRecord {
  return {
    id: 1,
    agent: "claude_code",
    sessionId: "session-abc",
    eventSeq: 1,
    category: "task_completed",
    priority: "high",
    title: "Claude Code finished its task",
    body: "monarch · All tests green",
    workspace: "C:\\work\\monarch",
    createdAtMs: Date.now() - 60_000,
    ...overrides,
  };
}
