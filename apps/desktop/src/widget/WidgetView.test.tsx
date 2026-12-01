// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { createMockSnapshot } from "../mocks/mockSnapshot";
import { deriveWidgetModel } from "./model";
import { WidgetView } from "./WidgetView";

const NOW = new Date(2026, 11, 1, 15, 0).getTime();
const attention = deriveWidgetModel({
  status: "ready",
  link: "online",
  snapshot: createMockSnapshot(NOW),
});
const calmSnapshot = createMockSnapshot(NOW);
calmSnapshot.sessions = calmSnapshot.sessions.filter((s) => s.status !== "waiting");
const active = deriveWidgetModel({ status: "ready", link: "online", snapshot: calmSnapshot });

function renderWidget(props: Partial<Parameters<typeof WidgetView>[0]> = {}) {
  const handlers = { onToggleExpanded: vi.fn(), onHide: vi.fn(), onOpenDashboard: vi.fn() };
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
  it("compact: status line with expand and hide controls only", () => {
    renderWidget();
    expect(screen.getByText("2 agents working")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Expand" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /dashboard/i })).toBeNull();
  });

  it("expanded: lists sessions and opens the dashboard", async () => {
    const { onOpenDashboard } = renderWidget({ expanded: true });
    expect(screen.getByRole("button", { name: "Collapse" })).toBeTruthy();
    expect(screen.getByText("Add wallet payment sheet to checkout")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: /Open dashboard/ }));
    expect(onOpenDashboard).toHaveBeenCalledOnce();
  });

  it("attention: highlights the request and never offers to approve it", () => {
    const { container } = renderWidget({ expanded: true, model: attention });
    expect(container.firstElementChild?.getAttribute("data-mode")).toBe("attention");
    expect(screen.getByText("Needs your input")).toBeTruthy();
    expect(screen.getByText(/go test \.\/\.\.\. -race/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /Review in dashboard/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /approve|allow/i })).toBeNull();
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
  });

  it("shows action errors in place of the detail line", () => {
    renderWidget({ error: "IPC denied" });
    expect(screen.getByText("IPC denied")).toBeTruthy();
  });
});

describe("floating widget sizing", () => {
  it("shows one session row beside the attention card and counts the rest", () => {
    render(
      <WidgetView
        expanded
        model={attention}
        nowMs={NOW}
        error={null}
        onToggleExpanded={() => {}}
        onHide={() => {}}
        onOpenDashboard={() => {}}
      />,
    );
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(
      screen.getByText(`+${attention.sessions.length - 1} more in the dashboard`),
    ).toBeTruthy();
  });
});
