import { describe, expect, it, vi } from "vitest";
import buildRs from "../../src-tauri/build.rs?raw";
import dashboardCapability from "../../src-tauri/capabilities/dashboard.json";
import {
  CATEGORIES,
  CATEGORY_META,
  NOTIFICATION_ACTIVATED_EVENT,
  NOTIFICATIONS_CHANGED_EVENT,
  createNotificationClient,
  isValidVoiceId,
  minutesToTime,
  priorityFor,
  timeToMinutes,
  toAppNotification,
  withPriority,
  type NotificationPreferences,
  type NotificationRecord,
} from "./notifications";

function setup() {
  const invoke = vi.fn(async () => undefined);
  const listen = vi.fn(async () => () => {});
  const client = createNotificationClient(invoke as never, listen as never);
  return { invoke, listen, client };
}

async function callEverything(client: ReturnType<typeof createNotificationClient>) {
  await client.history();
  await client.setRead(4, true);
  await client.markAllRead();
  await client.dismiss(5);
  await client.clear();
  await client.systemStatus();
  await client.voices();
  await client.test("critical");
  await client.voiceStatus();
  await client.setElevenLabsKey("sk_test");
  await client.removeElevenLabsKey();
}

const preferences = {
  priorities: { task_completed: "critical" },
} as unknown as NotificationPreferences;

describe("notification client", () => {
  it("calls the backend commands with the expected arguments", async () => {
    const { invoke, client } = setup();
    await callEverything(client);
    expect(invoke.mock.calls).toEqual([
      ["get_notification_history"],
      ["set_notification_read", { id: 4, read: true }],
      ["mark_all_notifications_read"],
      ["dismiss_notification", { id: 5 }],
      ["clear_notifications"],
      ["get_notification_system_status"],
      ["list_voices"],
      ["test_announcement", { priority: "critical" }],
      ["get_voice_service_status"],
      ["set_elevenlabs_api_key", { apiKey: "sk_test" }],
      ["remove_elevenlabs_api_key"],
    ]);
  });

  it("only uses commands declared in build.rs and granted to the dashboard", async () => {
    const { invoke, client } = setup();
    await callEverything(client);
    const granted = dashboardCapability.permissions as string[];
    for (const [command] of invoke.mock.calls as unknown as [string][]) {
      expect(buildRs).toContain(`"${command}"`);
      expect(granted).toContain(`allow-${command.replaceAll("_", "-")}`);
    }
    expect(buildRs).toContain('"set_notification_preferences"');
    expect(granted).toContain("allow-set-notification-preferences");
  });

  it("subscribes to change and click events", async () => {
    const { listen, client } = setup();
    const changed = vi.fn();
    const activated = vi.fn();
    await client.onChanged(changed);
    await client.onActivated(activated);

    const calls = listen.mock.calls as unknown as [string, (e: unknown) => void][];
    expect(calls.map(([event]) => event)).toEqual([
      NOTIFICATIONS_CHANGED_EVENT,
      NOTIFICATION_ACTIVATED_EVENT,
    ]);
    calls[0]?.[1]({ payload: null });
    calls[1]?.[1]({ payload: { notificationId: 12 } });
    expect(changed).toHaveBeenCalledOnce();
    expect(activated).toHaveBeenCalledWith(12);
  });
});

describe("notification helpers", () => {
  const record: NotificationRecord = {
    id: 3,
    agent: "claude_code",
    sessionId: "s1",
    eventSeq: 9,
    category: "permission_required",
    priority: "critical",
    title: "Claude Code needs your approval",
    body: "Respond in Claude Code to continue.",
    workspace: "C:\\work",
    createdAtMs: 100,
  };

  it("maps stored notifications to the dashboard model", () => {
    expect(toAppNotification(record)).toEqual({
      id: "3",
      kind: "attention",
      title: record.title,
      body: record.body,
      agent: "claude_code",
      sessionId: "s1",
      createdAtMs: 100,
      read: false,
      priority: "critical",
      categoryLabel: "Permission or input required",
      workspace: "C:\\work",
    });
    const read = toAppNotification({ ...record, readAtMs: 200, category: "tests_failed" });
    expect(read.read).toBe(true);
    expect(read.kind).toBe("failed");
    // Values from a newer backend degrade gracefully.
    const unknown = toAppNotification({ ...record, category: "future", priority: "urgent" });
    expect(unknown.kind).toBe("info");
    expect(unknown.priority).toBeUndefined();
    expect(unknown.categoryLabel).toBeUndefined();
  });

  it("applies priority overrides and stores defaults as no override", () => {
    expect(priorityFor(preferences, "task_completed")).toBe("critical");
    expect(priorityFor(preferences, "tests_failed")).toBe("high");
    const reset = withPriority(preferences, "task_completed", "high");
    expect(reset.priorities).toEqual({});
    const raised = withPriority(preferences, "tool_completed", "high");
    expect(raised.priorities).toEqual({ task_completed: "critical", tool_completed: "high" });
  });

  it("every category has metadata", () => {
    for (const category of CATEGORIES) expect(CATEGORY_META[category].label).toBeTruthy();
  });

  it("accepts only safe ElevenLabs voice IDs", () => {
    expect(isValidVoiceId("ibbx9zDYGvLgtYzRbqqG")).toBe(true);
    expect(isValidVoiceId("")).toBe(false);
    expect(isValidVoiceId("../v1/user")).toBe(false);
    expect(isValidVoiceId("a".repeat(65))).toBe(false);
  });

  it("converts between minutes and time input values", () => {
    expect(minutesToTime(0)).toBe("00:00");
    expect(minutesToTime(22 * 60 + 5)).toBe("22:05");
    expect(minutesToTime(1440 + 61)).toBe("01:01");
    expect(timeToMinutes("07:30")).toBe(450);
    expect(timeToMinutes("24:00")).toBeNull();
    expect(timeToMinutes("7:30")).toBeNull();
    expect(timeToMinutes("")).toBeNull();
  });
});
