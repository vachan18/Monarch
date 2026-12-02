import { describe, expect, it, vi } from "vitest";
import buildRs from "../../src-tauri/build.rs?raw";
import dashboardCapability from "../../src-tauri/capabilities/dashboard.json";
import widgetCapability from "../../src-tauri/capabilities/widget.json";
import { createConnectorClient } from "./connectors";

describe("connector client", () => {
  it("calls the backend commands with the expected arguments", async () => {
    const invoke = vi.fn(async () => ({}));
    const client = createConnectorClient(invoke as never);
    await client.claudeCodeStatus();
    await client.setClaudeCodeEnabled(true);
    await client.setClaudeCodeEnabled(false);

    expect(invoke.mock.calls).toEqual([
      ["get_claude_code_status"],
      ["set_claude_code_enabled", { enabled: true }],
      ["set_claude_code_enabled", { enabled: false }],
    ]);
  });

  it("uses commands declared in build.rs and granted to the dashboard only", async () => {
    const invoke = vi.fn(async () => ({}));
    const client = createConnectorClient(invoke as never);
    await client.claudeCodeStatus();
    await client.setClaudeCodeEnabled(true);
    for (const [command] of invoke.mock.calls as unknown as [string][]) {
      expect(buildRs).toContain(`"${command}"`);
      const permission = `allow-${command.replaceAll("_", "-")}`;
      expect(dashboardCapability.permissions).toContain(permission);
      expect(widgetCapability.permissions).not.toContain(permission);
    }
  });
});
