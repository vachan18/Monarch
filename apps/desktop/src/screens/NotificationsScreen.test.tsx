// @vitest-environment jsdom
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { createMockSource } from "../mocks/mockSource";
import { fakeNotificationClient, record } from "../test/fakeNotificationClient";

function renderLive(backend: ReturnType<typeof fakeNotificationClient>, initial = "notifications") {
  const user = userEvent.setup();
  render(
    <App
      source={createMockSource("live", { latencyMs: 0 })}
      notificationClient={backend.client}
      initialScreen={initial as "notifications" | "overview"}
    />,
  );
  return user;
}

const permission = record({
  id: 7,
  category: "permission_required",
  priority: "critical",
  title: "Claude Code needs your approval",
  body: "monarch · Needs permission: Bash. Respond in Claude Code to continue.",
});
const completed = record({ id: 3, readAtMs: 5 });

describe("notification history (desktop backend)", () => {
  it("labels observed context and AI interpretation separately", async () => {
    const backend = fakeNotificationClient([
      record({
        id: 11,
        title: "Claude Code finished its task",
        observedContext: "Recent steps: Edit succeeded: auth.ts · Tests failed",
        aiContext: "Claude Code finished after the tests failed.",
      }),
    ]);
    renderLive(backend);
    const list = await screen.findByRole("list", { name: "Notifications" });
    expect(within(list).getByText("Observed:")).toBeTruthy();
    expect(
      within(list).getByText("Recent steps: Edit succeeded: auth.ts · Tests failed"),
    ).toBeTruthy();
    expect(within(list).getByText("AI interpretation:")).toBeTruthy();
    expect(within(list).getByText("Claude Code finished after the tests failed.")).toBeTruthy();
  });

  it("lists the backend history with priorities and updates when it changes", async () => {
    const backend = fakeNotificationClient([permission, completed]);
    renderLive(backend);
    await screen.findByRole("heading", { level: 1, name: "Notifications" });
    const list = await screen.findByRole("list", { name: "Notifications" });
    expect(within(list).getByText("Claude Code needs your approval")).toBeTruthy();
    expect(within(list).getByText("Critical")).toBeTruthy();
    expect(screen.getByText("1 unread")).toBeTruthy();

    act(() => backend.push(record({ id: 9, title: "Build failed", category: "build_failed" })));
    expect(await within(list).findByText("Build failed")).toBeTruthy();
    expect(screen.getByText("2 unread")).toBeTruthy();
  });

  it("marks read, dismisses and clears through the backend", async () => {
    const backend = fakeNotificationClient([permission, completed]);
    const user = renderLive(backend);
    const list = await screen.findByRole("list", { name: "Notifications" });

    await user.click(within(list).getByRole("button", { name: "Mark read" }));
    expect(backend.client.setRead).toHaveBeenCalledWith(7, true);
    expect(await screen.findByText("You’re all caught up")).toBeTruthy();

    await user.click(
      within(list).getByRole("button", { name: "Dismiss: Claude Code finished its task" }),
    );
    expect(backend.client.dismiss).toHaveBeenCalledWith(3);
    await waitFor(() =>
      expect(within(list).queryByText("Claude Code finished its task")).toBeNull(),
    );

    // Clearing asks first; cancelling keeps the history.
    await user.click(screen.getByRole("button", { name: "Clear" }));
    let dialog = await screen.findByRole("dialog", { name: "Clear notification history?" });
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(backend.client.clear).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Clear" }));
    dialog = await screen.findByRole("dialog", { name: "Clear notification history?" });
    await user.click(within(dialog).getByRole("button", { name: "Clear history" }));
    expect(backend.client.clear).toHaveBeenCalledOnce();
    expect(await screen.findByText("No notifications")).toBeTruthy();
  });

  it("shows the session and points to the agent for approvals, without answering it", async () => {
    const backend = fakeNotificationClient([permission]);
    const user = renderLive(backend);
    const list = await screen.findByRole("list", { name: "Notifications" });

    await user.click(within(list).getByRole("button", { name: "Session" }));
    expect(within(list).getByText(/Switch to Claude Code to approve, deny or answer/)).toBeTruthy();
    expect(within(list).getByText("session-abc")).toBeTruthy();
    expect(within(list).getByText("C:\\work\\monarch")).toBeTruthy();
    // Opening the session marks the alert read but sends nothing to the agent.
    expect(backend.client.setRead).toHaveBeenCalledWith(7, true);
    expect(within(list).queryByRole("button", { name: /approve/i })).toBeNull();
  });

  it("opens the clicked Windows notification from any screen", async () => {
    const backend = fakeNotificationClient([completed, permission]);
    renderLive(backend, "overview");
    await screen.findByRole("heading", { level: 1, name: "Overview" });
    await waitFor(() => expect(backend.client.onActivated).toHaveBeenCalled());

    act(() => backend.click(7));
    await screen.findByRole("heading", { level: 1, name: "Notifications" });
    const list = await screen.findByRole("list", { name: "Notifications" });
    const focused = list.querySelector('[aria-current="true"]');
    expect(focused?.textContent).toContain("Claude Code needs your approval");
    expect(within(list).getByText(/Switch to Claude Code to approve/)).toBeTruthy();
  });

  it("filters by category with counts and groups entries by day", async () => {
    const backend = fakeNotificationClient([
      permission,
      completed,
      record({ id: 4, category: "build_failed", priority: "high", title: "Build failed" }),
      record({
        id: 5,
        category: "session_ended",
        priority: "low",
        title: "Session ended",
        createdAtMs: Date.now() - 3 * 86_400_000,
        readAtMs: 1,
      }),
    ]);
    const user = renderLive(backend);
    const list = await screen.findByRole("list", { name: "Notifications" });
    expect(within(list).getByRole("heading", { name: "Today" })).toBeTruthy();
    expect(within(list).getAllByRole("heading")).toHaveLength(2);
    // Category label from the backend record (not repeated when it equals the title), and the
    // priority for screen readers.
    expect(within(list).getByText("Permission or input required")).toBeTruthy();
    expect(within(list).getAllByText("Build failed")).toHaveLength(1);
    expect(within(list).getByText("Priority: Low")).toBeTruthy();

    const filters = screen.getByRole("radiogroup", { name: "Show" });
    expect(within(filters).getByRole("radio", { name: "Errors, 1" })).toBeTruthy();
    expect(within(filters).getByRole("radio", { name: "Important, 3" })).toBeTruthy();
    await user.click(within(filters).getByRole("radio", { name: "Errors, 1" }));
    // Removed entries animate out before leaving the DOM.
    await waitFor(() =>
      expect(within(list).queryByText("Claude Code needs your approval")).toBeNull(),
    );
    expect(within(list).getByText("Build failed")).toBeTruthy();
    await user.click(within(filters).getByRole("radio", { name: "Needs input, 1" }));
    expect(within(list).getByText("Claude Code needs your approval")).toBeTruthy();
    await user.click(within(filters).getByRole("radio", { name: "Info, 1" }));
    expect(within(list).getByText("Session ended")).toBeTruthy();
  });

  it("shows an error when the history cannot be loaded", async () => {
    const backend = fakeNotificationClient();
    backend.client.history.mockRejectedValue("database is locked");
    renderLive(backend);
    expect(await screen.findByText("database is locked")).toBeTruthy();
  });
});
