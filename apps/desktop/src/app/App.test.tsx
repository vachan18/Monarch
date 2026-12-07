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
    expect(screen.getByText(/Claude Code needs your input · payments-api/)).toBeTruthy();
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

  it("shows a monitoring card per integration on Live Agents", async () => {
    const user = renderApp("live", "agents");
    await heading("Live Agents");
    for (const name of ["Claude Code", "Antigravity", "VS Code"]) {
      expect(screen.getByRole("region", { name: `${name} monitor` })).toBeTruthy();
    }
    const claude = screen.getByRole("region", { name: "Claude Code monitor" });
    expect(within(claude).getByText("Waiting for your input")).toBeTruthy();
    await user.click(within(claude).getByRole("button", { name: "Open session" }));
    await heading("Sessions");
    expect(screen.getByRole("region", { name: /Make refund endpoint idempotent/ })).toBeTruthy();
  });

  it("opens Sessions filtered to one agent from its card", async () => {
    const user = renderApp("live", "agents");
    await heading("Live Agents");
    const vscode = screen.getByRole("region", { name: "VS Code monitor" });
    await user.click(within(vscode).getByRole("button", { name: /View sessions/ }));
    await heading("Sessions");
    expect((screen.getByLabelText("Agent") as HTMLSelectElement).value).toBe("vscode");
    expect(screen.queryByText("Make refund endpoint idempotent")).toBeNull();
  });

  it("filters, searches and selects sessions", async () => {
    const user = renderApp("live", "sessions");
    await heading("Sessions");
    expect(screen.getByRole("region", { name: "Active sessions" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "History sessions" })).toBeTruthy();
    await user.click(screen.getByRole("radio", { name: "Ended" }));
    expect(screen.queryByRole("region", { name: "Active sessions" })).toBeNull();
    expect(screen.queryByText("Broadcast session updates over WebSocket")).toBeNull();
    await user.click(screen.getByRole("button", { name: /Migrate search index to Pagefind/ }));
    expect(
      screen.getByRole("region", { name: "Session details: Migrate search index to Pagefind" }),
    ).toBeTruthy();
    await user.type(screen.getByRole("searchbox", { name: "Search sessions" }), "zzz-no-match");
    expect(screen.getByText("No sessions match these filters")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Clear filters" }));
    expect(screen.getByText("Broadcast session updates over WebSocket")).toBeTruthy();
  });

  it("opens a session's events in Activity and links back", async () => {
    const user = renderApp("live", "sessions");
    await heading("Sessions");
    await user.click(
      screen.getByRole("button", { name: /Broadcast session updates over WebSocket/ }),
    );
    await user.click(screen.getByRole("button", { name: /Open in Activity/ }));
    await heading("Activity");
    // Filtered to that session: every row links back to it.
    const links = screen.getAllByRole("button", {
      name: "Broadcast session updates over WebSocket",
    });
    expect(links.length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Show all sessions" }));
    expect(
      screen.getAllByRole("button", { name: "Make refund endpoint idempotent" }).length,
    ).toBeGreaterThan(0);
  });

  it("filters Activity by event category", async () => {
    const user = renderApp("live", "timeline");
    await heading("Activity");
    const total = screen.getByText(/of \d+ events/).textContent;
    await user.click(screen.getByRole("radio", { name: /^Waiting & permissions/ }));
    expect(screen.getByText(/of \d+ events/).textContent).not.toBe(total);
    expect(screen.getAllByText("Permission required").length).toBeGreaterThan(0);
    expect(screen.queryByText("Tool started")).toBeNull();
  });

  it("opens a project's sessions from its card", async () => {
    const user = renderApp("live", "projects");
    await heading("Projects");
    const docs = screen.getByRole("region", { name: "docs-site" });
    await user.click(within(docs).getByRole("button", { name: /Sessions/ }));
    await heading("Sessions");
    expect((screen.getByLabelText("Project") as HTMLSelectElement).value).toBe("p-docs");
    expect(screen.queryByText("Make refund endpoint idempotent")).toBeNull();
  });

  it("shows agents, notifications and projects on the overview", async () => {
    const user = renderApp();
    await heading("Overview");
    expect(
      screen.getByRole("button", { name: /Claude Code: Waiting for your input/ }),
    ).toBeTruthy();
    expect(screen.getByText("Important notifications")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Claude Code needs your input/ })).toBeTruthy();
    expect(screen.getByText("Available in the desktop app")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Antigravity: .*Open Live Agents/ }));
    await heading("Live Agents");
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
    expect(await screen.findByRole("heading", { level: 2, name: "Integrations" })).toBeTruthy();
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

  it("opens a session from the overview in Sessions", async () => {
    const user = renderApp();
    await heading("Overview");
    await user.click(screen.getByRole("button", { name: "View session" }));
    await heading("Sessions");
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
    await user.click(screen.getByRole("radio", { name: /^Unread/ }));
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

  it.each<[Screen, string, string]>([
    ["agents", "Live Agents", "No live sessions"],
    ["sessions", "Sessions", "No sessions yet"],
    ["projects", "Projects", "No projects yet"],
    ["timeline", "Activity", "No activity yet"],
  ])("shows the empty state on %s", async (initial, title, text) => {
    renderApp("empty", initial);
    await heading(title);
    expect(screen.getByText(text)).toBeTruthy();
  });

  it("marks agent values as last known while the service is offline", async () => {
    renderApp("disconnected", "agents");
    await heading("Live Agents");
    expect(screen.getByText("Disconnected from the Monarch event service")).toBeTruthy();
    expect(screen.getAllByText("Last known")).toHaveLength(3);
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
    expect(screen.getByRole("navigation", { name: "Settings sections" })).toBeTruthy();
  });

  it("navigates settings sections and explains desktop-only settings", async () => {
    const user = renderApp("live", "settings");
    await heading("Settings");
    const nav = screen.getByRole("navigation", { name: "Settings sections" });
    expect(within(nav).getByRole("button", { name: "General" }).getAttribute("aria-current")).toBe(
      "page",
    );
    const open = async (name: string) => {
      await user.click(within(nav).getByRole("button", { name }));
      await screen.findByRole("heading", { level: 2, name });
    };
    await open("Notifications");
    expect(
      await screen.findByText("Alert settings are available in the Monarch desktop app."),
    ).toBeTruthy();
    await open("Sound & voice");
    expect(
      await screen.findByText("Alert settings are available in the Monarch desktop app."),
    ).toBeTruthy();
    await open("AI providers");
    expect(
      await screen.findByText("AI summaries are available in the Monarch desktop app."),
    ).toBeTruthy();
    await open("Privacy & security");
    expect(
      await screen.findByText("Credentials are managed in the Monarch desktop app."),
    ).toBeTruthy();
    await open("Appearance");
    expect(await screen.findByText("Planned")).toBeTruthy();
    await open("Integrations");
    expect(
      await screen.findByText("Installed separately as the Monarch Connector extension"),
    ).toBeTruthy();
  });

  it("shows real insights only in the desktop app", async () => {
    renderApp("live", "insights");
    await heading("AI Insights");
    expect(screen.getByText("Available in the desktop app")).toBeTruthy();
  });

  it("previews all three widget states in settings", async () => {
    const user = renderApp("live", "settings");
    await heading("Settings");
    await user.click(screen.getByRole("button", { name: "Floating widget" }));
    expect(await screen.findByText("Attention required")).toBeTruthy();
    expect(screen.getByText("Compact")).toBeTruthy();
    expect(screen.getByText("Expanded")).toBeTruthy();
  });
});
