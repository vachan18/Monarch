// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { ConnectorState } from "../hooks/useClaudeCodeConnector";
import type { ConnectorStatus } from "../lib/connectors";
import { ClaudeCodeConnectorView } from "./ClaudeCodeConnectorCard";

const base: ConnectorStatus = {
  enabled: false,
  installState: "not_installed",
  health: "off",
  detail: "Monarch is not receiving Claude Code events.",
  settingsPath: "C:\\Users\\me\\.claude\\settings.json",
  hooksDisabledInClaude: false,
  bufferedEvents: 0,
  lastEventAtMs: null,
  lastError: null,
};

function ready(connector: Partial<ConnectorStatus>, extra: Partial<ConnectorState> = {}) {
  return {
    status: "ready",
    connector: { ...base, ...connector },
    busy: false,
    actionError: null,
    ...extra,
  } as ConnectorState;
}

describe("ClaudeCodeConnectorView", () => {
  it("turns the integration on", async () => {
    const onSetEnabled = vi.fn();
    render(<ClaudeCodeConnectorView state={ready({})} onSetEnabled={onSetEnabled} />);
    expect(screen.getByText("Off")).toBeTruthy();
    await userEvent.click(screen.getByRole("switch", { name: "Claude Code" }));
    expect(onSetEnabled).toHaveBeenCalledWith(true);
  });

  it("shows health, buffered events and the settings path", () => {
    render(
      <ClaudeCodeConnectorView
        state={ready({
          enabled: true,
          installState: "installed",
          health: "degraded",
          detail: "3 events waiting to be delivered.",
          bufferedEvents: 3,
        })}
        onSetEnabled={() => {}}
      />,
    );
    expect(screen.getByText("Degraded")).toBeTruthy();
    expect(screen.getByText("3 events waiting to be delivered.")).toBeTruthy();
    expect(screen.getByText("3")).toBeTruthy();
    expect(screen.getByText(base.settingsPath)).toBeTruthy();
    expect(screen.getByRole("switch", { name: "Claude Code" }).getAttribute("aria-checked")).toBe(
      "true",
    );
  });

  it("offers a repair for outdated hooks", async () => {
    const onSetEnabled = vi.fn();
    render(
      <ClaudeCodeConnectorView
        state={ready({ enabled: true, installState: "needs_repair", health: "error" })}
        onSetEnabled={onSetEnabled}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Repair hooks" }));
    expect(onSetEnabled).toHaveBeenCalledWith(true);
  });

  it("reports action errors and disables the switch while busy", () => {
    render(
      <ClaudeCodeConnectorView
        state={ready({}, { busy: true, actionError: "settings.json is not valid JSON" })}
        onSetEnabled={() => {}}
      />,
    );
    expect(screen.getByRole("alert").textContent).toContain("not valid JSON");
    expect(
      (screen.getByRole("switch", { name: "Claude Code" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("explains when it is unavailable or failed", () => {
    const { rerender } = render(
      <ClaudeCodeConnectorView state={{ status: "unavailable" }} onSetEnabled={() => {}} />,
    );
    expect(screen.getByText("Available in the Monarch desktop app.")).toBeTruthy();
    rerender(
      <ClaudeCodeConnectorView
        state={{ status: "error", message: "boom" }}
        onSetEnabled={() => {}}
      />,
    );
    expect(screen.getByRole("alert").textContent).toContain("boom");
  });
});
