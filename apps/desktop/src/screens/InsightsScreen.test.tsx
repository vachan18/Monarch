// @vitest-environment jsdom
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DataProvider } from "../data/DataProvider";
import { InsightsProvider } from "../data/InsightsContext";
import type { DataSource } from "../data/source";
import type { Snapshot } from "../domain/types";
import { createMockSource } from "../mocks/mockSource";
import { fakeInsightsClient, SAMPLE_ANALYTICS } from "../test/fakeInsightsClient";
import { InsightsScreen, reportDayLabel } from "./InsightsScreen";

/** A live-like source with one session the backend knows by its agent session id. */
function liveSource(): DataSource {
  const snapshot: Snapshot = {
    agents: [],
    sessions: [
      {
        id: "claude_code:abc-123",
        sourceId: "abc-123",
        agent: "claude_code",
        projectId: "1",
        title: "Session abc123",
        status: "completed",
        startedAtMs: Date.now() - 600_000,
        endedAtMs: Date.now() - 60_000,
        lastActivityMs: Date.now() - 60_000,
      },
    ],
    events: [],
    projects: [],
    notifications: [],
    daily: [],
  };
  return {
    kind: "live",
    subscribe: (_signal, onUpdate) => onUpdate({ status: "ready", snapshot, link: "online" }),
  };
}

function renderScreen(
  client: ReturnType<typeof fakeInsightsClient> | null,
  source: DataSource = createMockSource("live", { latencyMs: 0 }),
) {
  const navigate = vi.fn();
  const user = userEvent.setup();
  render(
    <DataProvider source={source}>
      <InsightsProvider client={client}>
        <InsightsScreen navigate={navigate} />
      </InsightsProvider>
    </DataProvider>,
  );
  return { navigate, user };
}

const summaryScopes = (client: ReturnType<typeof fakeInsightsClient>) =>
  client.summary.mock.calls.map(([scope]) => scope);

describe("InsightsScreen", () => {
  it("shows the provider status without making any AI request", async () => {
    const client = fakeInsightsClient();
    const { navigate, user } = renderScreen(client);
    const status = await screen.findByRole("region", { name: "AI provider status" });
    expect(await within(status).findByText("No Google AI API key")).toBeTruthy();
    expect(within(status).getByRole("meter", { name: "AI requests used today" })).toBeTruthy();
    await user.click(within(status).getByRole("button", { name: "AI settings" }));
    expect(navigate).toHaveBeenCalledWith("settings", { settingsSection: "ai" });
    await waitFor(() => expect(client.summary).toHaveBeenCalled());
    for (const call of client.summary.mock.calls) expect(call[1]).toBe(false);
  });

  it("reports provider status errors", async () => {
    const client = fakeInsightsClient();
    client.status.mockRejectedValue("credential store unavailable");
    renderScreen(client);
    expect(await screen.findByText("Couldn’t read the AI provider status")).toBeTruthy();
    expect(screen.getByText("credential store unavailable")).toBeTruthy();
  });

  it("steps through historical daily reports", async () => {
    const client = fakeInsightsClient();
    const { user } = renderScreen(client);
    const day = await screen.findByRole("group", { name: "Report day" });
    expect(within(day).getByText("Today")).toBeTruthy();
    expect(
      (within(day).getByRole("button", { name: "Next day" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    await user.click(within(day).getByRole("button", { name: "Previous day" }));
    expect(within(day).getByText("Yesterday")).toBeTruthy();
    await user.click(within(day).getByRole("button", { name: "Previous day" }));
    await waitFor(() =>
      expect(summaryScopes(client)).toContainEqual({ kind: "daily", daysAgo: 2 }),
    );
    await user.click(within(day).getByRole("button", { name: "Today" }));
    expect(within(day).getByText("Today")).toBeTruthy();
  });

  it("summarizes failures for the chosen period and the last hours", async () => {
    const client = fakeInsightsClient();
    const { user } = renderScreen(client);
    await waitFor(() => expect(summaryScopes(client)).toContainEqual({ kind: "errors", days: 7 }));
    await user.click(screen.getByRole("radio", { name: "30 days" }));
    expect(client.analytics).toHaveBeenLastCalledWith(30);
    await waitFor(() => expect(summaryScopes(client)).toContainEqual({ kind: "errors", days: 30 }));
    await user.click(screen.getByRole("radio", { name: "Last 4 hours" }));
    await waitFor(() => expect(summaryScopes(client)).toContainEqual({ kind: "recent", hours: 4 }));
  });

  it("summarizes a recorded project", async () => {
    const client = fakeInsightsClient();
    renderScreen(client);
    expect(await screen.findByRole("combobox", { name: "Project" })).toBeTruthy();
    await waitFor(() =>
      expect(summaryScopes(client)).toContainEqual({ kind: "project", projectId: 1, days: 7 }),
    );
  });

  it("summarizes a session using the agent's own session id", async () => {
    const client = fakeInsightsClient();
    renderScreen(client, liveSource());
    expect(await screen.findByRole("combobox", { name: "Session" })).toBeTruthy();
    await waitFor(() =>
      expect(summaryScopes(client)).toContainEqual({
        kind: "session",
        agent: "claude_code",
        sessionId: "abc-123",
      }),
    );
  });

  it("explains when there is no session to summarize", async () => {
    renderScreen(fakeInsightsClient());
    // Preview sessions are not stored by the backend, so none can be summarized.
    expect(await screen.findByText("No sessions to summarize")).toBeTruthy();
  });

  it("shows rule-based suggestions with their basis", async () => {
    const client = fakeInsightsClient();
    const { navigate, user } = renderScreen(client);
    const list = await screen.findByRole("list", { name: "Suggestions" });
    expect(within(list).getByText("Review the failed tasks")).toBeTruthy();
    expect(
      within(list).getByText("1 task ended with an agent error in the last 7 days."),
    ).toBeTruthy();
    await user.click(within(list).getByRole("button", { name: "Open activity" }));
    expect(navigate).toHaveBeenCalledWith("timeline");
  });

  it("says when nothing stands out", async () => {
    const client = fakeInsightsClient();
    client.analytics.mockResolvedValue({
      ...SAMPLE_ANALYTICS,
      totals: { ...SAMPLE_ANALYTICS.totals, tasksFailed: 0 },
    });
    renderScreen(client);
    expect(
      await screen.findByText("Nothing stands out in the recorded counts for this period."),
    ).toBeTruthy();
  });

  it("retries when analytics cannot be read", async () => {
    const client = fakeInsightsClient();
    client.analytics.mockRejectedValueOnce("database is locked");
    const { user } = renderScreen(client);
    const errors = await screen.findAllByText("database is locked");
    expect(errors.length).toBeGreaterThan(0);
    await user.click(screen.getAllByRole("button", { name: "Retry" })[0] as HTMLElement);
    expect(await screen.findByRole("list", { name: "Suggestions" })).toBeTruthy();
  });

  it("explains that insights need the desktop app", () => {
    renderScreen(null);
    expect(screen.getByText("Available in the desktop app")).toBeTruthy();
  });

  it("labels report days", () => {
    const now = new Date(2026, 11, 7, 15).getTime();
    expect(reportDayLabel(0, now)).toBe("Today");
    expect(reportDayLabel(1, now)).toBe("Yesterday");
    expect(reportDayLabel(2, now)).toMatch(/5/);
  });
});
