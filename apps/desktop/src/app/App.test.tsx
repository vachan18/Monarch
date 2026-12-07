// @vitest-environment jsdom
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { createMockSource, type PreviewScenario } from "../mocks/mockSource";
import type { Screen } from "./navigation";

function renderApp(scenario: PreviewScenario = "live", initialScreen?: Screen) {
  const user = userEvent.setup();
  render(
    <App source={createMockSource(scenario, { latencyMs: 0 })} initialScreen={initialScreen} />,
  );
  return user;
}

const heading = (name: string) => screen.findByRole("heading", { level: 1, name });

describe("dashboard app", () => {
  it("labels preview data and shows live sessions on the overview", async () => {
    renderApp();
    await heading("Overview");
    expect(screen.getByText("Preview data")).toBeTruthy();
    expect(await screen.findByText("Broadcast session updates over WebSocket")).toBeTruthy();
    expect(screen.getByText(/Claude Code needs your input/)).toBeTruthy();
  });

  it("navigates with the sidebar and marks the current page", async () => {
    const user = renderApp();
    await heading("Overview");
    const nav = screen.getByRole("navigation", { name: "Main" });
    await user.click(within(nav).getByRole("button", { name: /^Activity/ }));
    await heading("Activity");
    expect(
      within(nav)
        .getByRole("button", { name: /^Activity/ })
        .getAttribute("aria-current"),
    ).toBe("page");
  });

  it("opens Sessions on the full session history", async () => {
    const user = renderApp();
    await heading("Overview");
    const nav = screen.getByRole("navigation", { name: "Main" });
    await user.click(within(nav).getByRole("button", { name: /^Live Agents/ }));
    await heading("Live Agents");
    expect(screen.getByRole("radio", { name: "Active" }).getAttribute("aria-checked")).toBe("true");
    await user.click(within(nav).getByRole("button", { name: /^Sessions/ }));
    await heading("Sessions");
    expect(screen.getByRole("radio", { name: "All" }).getAttribute("aria-checked")).toBe("true");
  });

  it("jumps to a page with Ctrl+K quick navigation", async () => {
    const user = renderApp();
    await heading("Overview");
    await user.keyboard("{Control>}k{/Control}");
    const search = await screen.findByRole("combobox", { name: "Search pages" });
    await user.type(search, "insi");
    expect(screen.getAllByRole("option")).toHaveLength(1);
    await user.keyboard("{Enter}");
    await heading("AI Insights");
    expect(screen.queryByRole("combobox", { name: "Search pages" })).toBeNull();
  });

  it("collapses the sidebar and remembers the choice", async () => {
    window.localStorage.removeItem("monarch.sidebar.collapsed");
    const user = renderApp();
    await heading("Overview");
    await user.click(screen.getByRole("button", { name: "Collapse sidebar" }));
    expect(screen.getByRole("button", { name: "Expand sidebar" })).toBeTruthy();
    expect(window.localStorage.getItem("monarch.sidebar.collapsed")).toBe("1");
    // Labels stay available to assistive technology when collapsed.
    const nav = screen.getByRole("navigation", { name: "Main" });
    expect(within(nav).getByRole("button", { name: /^Overview/ })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Expand sidebar" }));
    expect(window.localStorage.getItem("monarch.sidebar.collapsed")).toBe("0");
  });

  it("shows agent connectivity in the top bar and links to integrations", async () => {
    const user = renderApp();
    await heading("Overview");
    const trigger = screen.getByRole("button", { name: /Event service online, \d of \d agents/ });
    await user.click(trigger);
    expect(await screen.findByRole("menu")).toBeTruthy();
    await user.click(screen.getByRole("menuitem", { name: "Manage integrations" }));
    await heading("Settings");
  });

  it("supports Ctrl+number shortcuts", async () => {
    const user = renderApp();
    await heading("Overview");
    await user.keyboard("{Control>}3{/Control}");
    await heading("Sessions");
    await user.keyboard("{Control>}6{/Control}");
    await heading("Analytics");
    await user.keyboard("{Control>}7{/Control}");
    await heading("AI Insights");
    await user.keyboard("{Control>}9{/Control}");
    await heading("Settings");
  });

  it("filters the timeline and clears filters", async () => {
    const user = renderApp("live", "timeline");
    await heading("Activity");
    const total = screen.getByText(/of \d+ events/).textContent;
    await user.type(screen.getByRole("searchbox", { name: "Search events" }), "clippy");
    await waitFor(() => expect(screen.getByText(/of \d+ events/).textContent).not.toBe(total));
    expect(screen.getAllByText(/clippy/i).length).toBeGreaterThan(0);
    await user.type(screen.getByRole("searchbox", { name: "Search events" }), "zzz-no-match");
    expect(await screen.findByText("No events match these filters")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Clear filters" }));
    expect(screen.getByText(/of \d+ events/).textContent).toBe(total);
  });

  it("opens a session from the overview in the agent monitor", async () => {
    const user = renderApp();
    await heading("Overview");
    await user.click(screen.getByRole("button", { name: "View session" }));
    await heading("Live Agents");
    expect(screen.getByRole("region", { name: /Make refund endpoint idempotent/ })).toBeTruthy();
    expect(screen.getByText(/never approves actions on your behalf/)).toBeTruthy();
  });

  it("marks attention as handled locally", async () => {
    const user = renderApp();
    await heading("Overview");
    await user.click(screen.getByRole("button", { name: "Mark as handled" }));
    await waitFor(() => expect(screen.queryByText(/Claude Code needs your input ·/)).toBeNull());
  });

  it("manages notifications: mark all read, dismiss, unread filter", async () => {
    const user = renderApp("live", "notifications");
    await heading("Notifications");
    expect(screen.getByText("3 unread")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Dismiss: Antigravity tests recovered/ }));
    await waitFor(() => expect(screen.queryByText("Antigravity tests recovered")).toBeNull());
    expect(screen.getByText("2 unread")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Mark all read/ }));
    expect(screen.getByText("You’re all caught up")).toBeTruthy();
    await user.click(screen.getByRole("radio", { name: "Unread" }));
    expect(screen.getByText("No unread notifications")).toBeTruthy();
  });

  it.each<[PreviewScenario, string]>([
    ["empty", "No active sessions"],
    ["disconnected", "Disconnected from the Monarch event service"],
    ["error", "Couldn’t load activity"],
  ])("renders the %s state", async (scenario, text) => {
    renderApp(scenario);
    expect(await screen.findByText(text)).toBeTruthy();
  });

  it("shows a loading skeleton while data loads", () => {
    renderApp("loading");
    expect(screen.getByRole("status", { name: "Loading" })).toBeTruthy();
  });

  it("keeps settings usable when activity fails to load", async () => {
    renderApp("error", "settings");
    await heading("Settings");
    // Outside the desktop runtime the backend-backed switches are unavailable.
    expect(screen.getByText("Settings are available in the Monarch desktop app.")).toBeTruthy();
    expect(screen.getByText("Alerts, sound & voice")).toBeTruthy();
  });

  it("explains that alert and AI settings need the desktop app", async () => {
    renderApp("live", "settings");
    await heading("Settings");
    expect(
      screen.getByText("Alert settings are available in the Monarch desktop app."),
    ).toBeTruthy();
    expect(screen.getByText("AI summaries are available in the Monarch desktop app.")).toBeTruthy();
  });

  it("shows real insights only in the desktop app", async () => {
    renderApp("live", "insights");
    await heading("AI Insights");
    expect(screen.getByText("Available in the desktop app")).toBeTruthy();
  });

  it("previews all three widget states in settings", async () => {
    renderApp("live", "settings");
    await heading("Settings");
    expect(await screen.findByText("Attention required")).toBeTruthy();
    expect(screen.getByText("Compact")).toBeTruthy();
    expect(screen.getByText("Expanded")).toBeTruthy();
  });
});
