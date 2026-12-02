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
    await client.antigravityStatus();
    await client.setAntigravityEnabled(true);
    await client.addAntigravityWorkspace("D:/work/demo");
    await client.removeAntigravityWorkspace("D:/work/demo");

    expect(invoke.mock.calls).toEqual([
      ["get_claude_code_status"],
      ["set_claude_code_enabled", { enabled: true }],
      ["set_claude_code_enabled", { enabled: false }],
      ["get_antigravity_status"],
      ["set_antigravity_enabled", { enabled: true }],
      ["add_antigravity_workspace", { workspace: "D:/work/demo" }],
      ["remove_antigravity_workspace", { workspace: "D:/work/demo" }],
    ]);
  });

  it("uses commands declared in build.rs and granted to the dashboard only", async () => {
    const invoke = vi.fn(async () => ({}));
    const client = createConnectorClient(invoke as never);
    await client.claudeCodeStatus();
    await client.setClaudeCodeEnabled(true);
    await client.antigravityStatus();
    await client.setAntigravityEnabled(true);
    await client.addAntigravityWorkspace("D:/work");
    await client.removeAntigravityWorkspace("D:/work");
    expect(invoke).toHaveBeenCalledTimes(6);
    for (const [command] of invoke.mock.calls as unknown as [string][]) {
      expect(buildRs).toContain(`"${command}"`);
      const permission = `allow-${command.replaceAll("_", "-")}`;
      expect(dashboardCapability.permissions).toContain(permission);
      expect(widgetCapability.permissions).not.toContain(permission);
    }
  });
});
