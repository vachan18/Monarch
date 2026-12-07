// @vitest-environment jsdom
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { createMockSnapshot } from "../mocks/mockSnapshot";
import { deriveWidgetModel } from "./model";
import { WidgetView } from "./WidgetView";

const NOW = new Date(2026, 11, 1, 15, 0).getTime();
const attention = deriveWidgetModel(
  { status: "ready", link: "online", snapshot: createMockSnapshot(NOW) },
  NOW,
);
const calmSnapshot = createMockSnapshot(NOW);
calmSnapshot.sessions = calmSnapshot.sessions.filter((s) => s.status !== "waiting");
calmSnapshot.events = calmSnapshot.events.filter((e) => e.severity !== "error");
const active = deriveWidgetModel({ status: "ready", link: "online", snapshot: calmSnapshot }, NOW);

function renderWidget(props: Partial<Parameters<typeof WidgetView>[0]> = {}) {
  const handlers = {
    onToggleExpanded: vi.fn(),
    onHide: vi.fn(),
    onOpenDashboard: vi.fn(),
    onOpenSession: vi.fn(),
  };
  const result = render(
    <WidgetView
      expanded={false}
      model={active}
      nowMs={NOW}
      error={null}
      {...handlers}
      {...props}
    />,
  );
  return { ...handlers, ...result };
}

describe("floating widget", () => {
  it("compact: status line, agent indicators, expand and hide controls only", () => {
    renderWidget();
    expect(screen.getByText("2 agents working")).toBeTruthy();
    expect(
      screen.getByRole("img", { name: /Claude Code: .*Antigravity: .*VS Code: / }),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Expand" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /dashboard/i })).toBeNull();
  });

  it("expanded: agent strip, sessions, latest activity and dashboard access", async () => {
    const { onOpenDashboard } = renderWidget({ expanded: true });
    expect(screen.getByRole("button", { name: "Collapse" })).toBeTruthy();
    expect(
      within(screen.getByRole("list", { name: "Agents" })).getAllByRole("listitem"),
    ).toHaveLength(3);
    expect(screen.getByText("Add wallet payment sheet to checkout")).toBeTruthy();
    expect(screen.getByText("Latest")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: /Open dashboard/ }));
    expect(onOpenDashboard).toHaveBeenCalledOnce();
  });

  it("opens the dashboard on a session from its row", async () => {
    const { onOpenSession } = renderWidget({ expanded: true });
    await userEvent.click(screen.getByRole("button", { name: /Add wallet payment sheet/ }));
    const entry = active.sessions.find(
      (s) => s.session.title === "Add wallet payment sheet to checkout",
    );
    expect(onOpenSession).toHaveBeenCalledWith(entry?.session.id);
  });

  it("attention: names the agent, opens its session and never offers to approve it", async () => {
    const { container, onOpenSession } = renderWidget({ expanded: true, model: attention });
    expect(container.firstElementChild?.getAttribute("data-mode")).toBe("attention");
    expect(screen.getByText("Needs your input")).toBeTruthy();
    expect(screen.getByText(/go test \.\/\.\.\. -race/)).toBeTruthy();
    expect(screen.getByText("Respond in the agent")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: /Open session/ }));
    expect(onOpenSession).toHaveBeenCalledWith(attention.attention?.session.id);
    expect(screen.queryByRole("button", { name: /approve|allow|deny/i })).toBeNull();
  });

  it("flags a recent failure and opens its session", async () => {
    const [base] = calmSnapshot.events;
    if (!base) throw new Error("mock data changed");
    const snapshot = {
      ...calmSnapshot,
      events: [
        ...calmSnapshot.events,
        {
          ...base,
          id: "x",
          severity: "error" as const,
          summary: "Build exploded",
          occurredAtMs: NOW,
        },
      ],
    };
    const model = deriveWidgetModel({ status: "ready", link: "online", snapshot }, NOW);
    const { onOpenSession } = renderWidget({ expanded: true, model });
    await userEvent.click(screen.getByRole("button", { name: /Build exploded/ }));
    expect(onOpenSession).toHaveBeenCalledWith(base.sessionId);
  });

  it("wires expand and hide", async () => {
    const { onToggleExpanded, onHide } = renderWidget();
    await userEvent.click(screen.getByRole("button", { name: "Expand" }));
    await userEvent.click(screen.getByRole("button", { name: "Hide widget" }));
    expect(onToggleExpanded).toHaveBeenCalledOnce();
    expect(onHide).toHaveBeenCalledOnce();
  });

  it("is draggable but its buttons are not drag regions", () => {
    const { container } = renderWidget({ expanded: true });
    expect(container.querySelector("[data-tauri-drag-region]")).toBeTruthy();
    expect(container.querySelector("button[data-tauri-drag-region]")).toBeNull();
    expect(container.querySelector("button [data-tauri-drag-region]")).toBeNull();
  });

  it("shows action errors in place of the detail line", () => {
    renderWidget({ error: "IPC denied" });
    expect(screen.getByText("IPC denied")).toBeTruthy();
  });
});

describe("floating widget sizing", () => {
  it("shows one session row beside the attention card and counts the rest", () => {
    renderWidget({ expanded: true, model: attention });
    const sessions = screen.getByRole("region", { name: "Active sessions" });
    expect(within(sessions).getAllByRole("listitem")).toHaveLength(2);
    expect(
      within(sessions).getByText(`+${attention.sessions.length - 1} more in the dashboard`),
    ).toBeTruthy();
  });
});
