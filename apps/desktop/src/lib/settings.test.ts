import { describe, expect, it, vi } from "vitest";
// build.rs generates the `allow-*` permission of every command the frontend may call.
import buildRs from "../../src-tauri/build.rs?raw";
import {
  DASHBOARD_NAVIGATE_EVENT,
  SETTINGS_CHANGED_EVENT,
  createSettingsClient,
  errorMessage,
} from "./settings";

const settings = {
  widgetVisible: true,
  widgetAlwaysOnTop: true,
  widgetExpanded: false,
  notificationsEnabled: true,
  launchOnStartup: false,
};

function setup() {
  const invoke = vi.fn(async () => settings);
  const listen = vi.fn(async () => () => {});
  const client = createSettingsClient(invoke as never, listen as never);
  return { invoke, listen, client };
}

describe("settings client", () => {
  it("calls the backend commands with the expected arguments", async () => {
    const { invoke, client } = setup();
    await client.get();
    await client.setWidgetVisible(false);
    await client.setWidgetExpanded(true);
    await client.setWidgetAlwaysOnTop(false);
    await client.setNotificationsEnabled(false);
    await client.setLaunchOnStartup(true);
    await client.showDashboard();
    await client.showDashboard("claude_code:abc");

    expect(invoke.mock.calls).toEqual([
      ["get_settings"],
      ["set_widget_visible", { visible: false }],
      ["set_widget_expanded", { expanded: true }],
      ["set_widget_always_on_top", { enabled: false }],
      ["set_notifications_enabled", { enabled: false }],
      ["set_launch_on_startup", { enabled: true }],
      ["show_dashboard"],
      ["show_dashboard", { sessionId: "claude_code:abc" }],
    ]);
  });

  it("only uses commands declared in build.rs", async () => {
    const { invoke, client } = setup();
    await Promise.all([
      client.get(),
      client.setWidgetVisible(true),
      client.setWidgetExpanded(true),
      client.setWidgetAlwaysOnTop(true),
      client.setNotificationsEnabled(true),
      client.setLaunchOnStartup(true),
      client.showDashboard(),
    ]);
    for (const [command] of invoke.mock.calls as unknown as [string][]) {
      expect(buildRs).toContain(`"${command}"`);
    }
  });

  it("forwards settings-changed payloads", async () => {
    const { listen, client } = setup();
    const handler = vi.fn();
    await client.onChange(handler);

    expect(listen).toHaveBeenCalledWith(SETTINGS_CHANGED_EVENT, expect.any(Function));
    const callback = (listen.mock.calls[0] as unknown as [string, (e: unknown) => void])[1];
    callback({ payload: settings });
    expect(handler).toHaveBeenCalledWith(settings);
  });

  it("forwards dashboard navigation requests", async () => {
    const { listen, client } = setup();
    const handler = vi.fn();
    await client.onNavigate(handler);

    expect(listen).toHaveBeenCalledWith(DASHBOARD_NAVIGATE_EVENT, expect.any(Function));
    const callback = (listen.mock.calls[0] as unknown as [string, (e: unknown) => void])[1];
    callback({ payload: { sessionId: "vscode:1" } });
    expect(handler).toHaveBeenCalledWith("vscode:1");
  });

  it("formats errors from Tauri (strings) and JavaScript (Error)", () => {
    expect(errorMessage("autostart failed")).toBe("autostart failed");
    expect(errorMessage(new Error("boom"))).toBe("boom");
    expect(errorMessage(42)).toBe("Unexpected error");
  });
});
