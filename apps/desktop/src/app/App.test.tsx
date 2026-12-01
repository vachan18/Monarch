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
    await user.click(within(nav).getByRole("button", { name: /Activity timeline/ }));
    await heading("Activity timeline");
    expect(
      within(nav)
        .getByRole("button", { name: /Activity timeline/ })
        .getAttribute("aria-current"),
    ).toBe("page");
  });

  it("supports Ctrl+number shortcuts", async () => {
    const user = renderApp();
    await heading("Overview");
    await user.keyboard("{Control>}5{/Control}");
    await heading("Analytics");
    await user.keyboard("{Control>}7{/Control}");
    await heading("Settings");
  });

  it("filters the timeline and clears filters", async () => {
    const user = renderApp("live", "timeline");
    await heading("Activity timeline");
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
    await heading("Agent monitor");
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
    ["disconnected", "Disconnected from the DevPulse event service"],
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
    expect(screen.getByText("Settings are available in the DevPulse desktop app.")).toBeTruthy();
    expect(screen.getByText("Alerts, sound & voice")).toBeTruthy();
  });

  it("toggles local preferences and enables AI summaries only with a provider", async () => {
    const user = renderApp("live", "settings");
    await heading("Settings");
    const voice = screen.getByRole("switch", { name: "Voice announcements" });
    expect(voice.getAttribute("aria-checked")).toBe("false");
    await user.click(voice);
    expect(voice.getAttribute("aria-checked")).toBe("true");

    const summaries = screen.getByRole("switch", { name: "Summarize completed sessions" });
    expect((summaries as HTMLButtonElement).disabled).toBe(true);
    await user.selectOptions(screen.getByRole("combobox", { name: "Provider" }), "anthropic");
    expect((summaries as HTMLButtonElement).disabled).toBe(false);
  });

  it("previews all three widget states in settings", async () => {
    renderApp("live", "settings");
    await heading("Settings");
    expect(await screen.findByText("Attention required")).toBeTruthy();
    expect(screen.getByText("Compact")).toBeTruthy();
    expect(screen.getByText("Expanded")).toBeTruthy();
  });
});
