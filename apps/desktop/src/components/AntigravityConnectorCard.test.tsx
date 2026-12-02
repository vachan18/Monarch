// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { AntigravityConnectorState } from "../hooks/useAntigravityConnector";
import type { AntigravityStatus, HooksFileStatus } from "../lib/connectors";
import { AntigravityConnectorView, hooksFileLabel } from "./AntigravityConnectorCard";

const GLOBAL_PATH = "C:\\Users\\me\\.gemini\\config\\hooks.json";
const WORKSPACE = "C:\\work\\demo";

const notInstalled: HooksFileStatus = {
  path: GLOBAL_PATH,
  installState: "not_installed",
  disabledInAntigravity: false,
  error: null,
};

const base: AntigravityStatus = {
  enabled: false,
  health: "off",
  detail: "Monarch is not receiving Antigravity events.",
  global: notInstalled,
  workspaces: [],
  bufferedEvents: 0,
  lastEventAtMs: null,
  lastError: null,
  warnings: [],
};

function ready(
  connector: Partial<AntigravityStatus>,
  extra: { busy?: boolean; actionError?: string | null } = {},
): AntigravityConnectorState {
  return {
    status: "ready",
    connector: { ...base, ...connector },
    busy: extra.busy ?? false,
    actionError: extra.actionError ?? null,
  };
}

function renderView(state: AntigravityConnectorState) {
  const handlers = {
    onSetEnabled: vi.fn(),
    onAddWorkspace: vi.fn(),
    onRemoveWorkspace: vi.fn(),
  };
  render(<AntigravityConnectorView state={state} {...handlers} />);
  return handlers;
}

describe("AntigravityConnectorView", () => {
  it("turns global hooks on", async () => {
    const { onSetEnabled } = renderView(ready({}));
    expect(screen.getByText("Off")).toBeTruthy();
    expect(screen.getByText(GLOBAL_PATH)).toBeTruthy();
    await userEvent.click(screen.getByRole("switch", { name: "Google Antigravity" }));
    expect(onSetEnabled).toHaveBeenCalledWith(true);
  });

  it("adds a workspace by path", async () => {
    const { onAddWorkspace } = renderView(ready({}));
    const add = screen.getByRole("button", { name: "Add" });
    expect(add.hasAttribute("disabled")).toBe(true);
    await userEvent.type(screen.getByLabelText("Workspace folder"), `  ${WORKSPACE}  `);
    await userEvent.click(add);
    expect(onAddWorkspace).toHaveBeenCalledWith(WORKSPACE);
  });

  it("lists workspaces with their state, and repairs or removes them", async () => {
    const { onAddWorkspace, onRemoveWorkspace } = renderView(
      ready({
        health: "error",
        workspaces: [
          {
            workspace: WORKSPACE,
            hooks: {
              ...notInstalled,
              path: `${WORKSPACE}\\.agents\\hooks.json`,
              installState: "needs_repair",
            },
          },
        ],
      }),
    );
    expect(screen.getByText(WORKSPACE)).toBeTruthy();
    expect(screen.getByText("Needs repair")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: `Repair hooks in ${WORKSPACE}` }));
    expect(onAddWorkspace).toHaveBeenCalledWith(WORKSPACE);
    await userEvent.click(screen.getByRole("button", { name: `Remove hooks from ${WORKSPACE}` }));
    expect(onRemoveWorkspace).toHaveBeenCalledWith(WORKSPACE);
  });

  it("shows health, warnings and a global repair", async () => {
    const { onSetEnabled } = renderView(
      ready({
        enabled: true,
        health: "error",
        detail: "Monarch's hooks are outdated.",
        global: { ...notInstalled, installState: "needs_repair" },
        warnings: ["Hooks are configured globally and in a workspace."],
        bufferedEvents: 4,
      }),
    );
    expect(screen.getByText("Needs attention")).toBeTruthy();
    expect(screen.getByText("Hooks are configured globally and in a workspace.")).toBeTruthy();
    expect(screen.getByText("4")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Repair global hooks" }));
    expect(onSetEnabled).toHaveBeenCalledWith(true);
  });

  it("reports action errors and disables controls while busy", () => {
    renderView(ready({}, { busy: true, actionError: "C:\\nope is not an existing folder" }));
    expect(screen.getByRole("alert").textContent).toContain("not an existing folder");
    expect(
      screen.getByRole("switch", { name: "Google Antigravity" }).hasAttribute("disabled"),
    ).toBe(true);
  });

  it("shows loading, unavailable and error states", () => {
    const { unmount } = render(
      <AntigravityConnectorView
        state={{ status: "loading" }}
        onSetEnabled={() => {}}
        onAddWorkspace={() => {}}
        onRemoveWorkspace={() => {}}
      />,
    );
    expect(screen.getByText("Checking integration…")).toBeTruthy();
    unmount();
    renderView({ status: "error", message: "boom" });
    expect(screen.getByRole("alert").textContent).toContain("boom");
  });
});

describe("hooksFileLabel", () => {
  it("describes each file state", () => {
    expect(hooksFileLabel(notInstalled)).toBe("Not installed");
    expect(hooksFileLabel({ ...notInstalled, installState: "installed" })).toBe("Installed");
    expect(
      hooksFileLabel({ ...notInstalled, installState: "installed", disabledInAntigravity: true }),
    ).toBe("Turned off in Antigravity");
    expect(hooksFileLabel({ ...notInstalled, installState: null, error: "invalid JSON" })).toBe(
      "Unreadable",
    );
  });
});
