// @vitest-environment jsdom
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { createMockSource, type PreviewScenario } from "../mocks/mockSource";
import { fakeInsightsClient, SAMPLE_ANALYTICS } from "../test/fakeInsightsClient";

function renderAnalytics(
  insightsClient: ReturnType<typeof fakeInsightsClient> | null,
  scenario: PreviewScenario = "live",
) {
  const user = userEvent.setup();
  render(
    <App
      source={createMockSource(scenario, { latencyMs: 0 })}
      insightsClient={insightsClient}
      notificationClient={null}
      initialScreen="analytics"
    />,
  );
  return user;
}

describe("AnalyticsScreen", () => {
  it("shows measured totals, agents, outcomes, projects and weekly history", async () => {
    const client = fakeInsightsClient();
    renderAnalytics(client);
    const summary = await screen.findByRole("region", { name: "Summary" });
    expect(client.analytics).toHaveBeenCalledWith(7);
    expect(within(summary).getByText("Events")).toBeTruthy();
    expect(within(summary).getByText("40")).toBeTruthy();
    expect(within(summary).getByText("90%")).toBeTruthy();
    expect(within(summary).getByText("1 active now")).toBeTruthy();

    expect(screen.getByRole("rowheader", { name: "Claude Code" })).toBeTruthy();
    expect(
      screen.getByRole("img", { name: /^Sessions by agent: Claude Code 3, Antigravity 1/ }),
    ).toBeTruthy();
    expect(screen.getByRole("img", { name: "Tasks: 3 completed, 1 failed" })).toBeTruthy();
    expect(screen.getByRole("rowheader", { name: "api" })).toBeTruthy();
    expect(screen.getByRole("table", { name: "Weekly totals" })).toBeTruthy();
  });

  it("changes the date range and the daily metric", async () => {
    const client = fakeInsightsClient();
    const user = renderAnalytics(client);
    await screen.findByRole("region", { name: "Summary" });
    await user.click(screen.getByRole("radio", { name: "90d" }));
    expect(client.analytics).toHaveBeenLastCalledWith(90);
    await screen.findByRole("region", { name: "Summary" });

    expect(screen.getByRole("table", { name: "Events per day, last 7 days" })).toBeTruthy();
    await user.click(screen.getByRole("radio", { name: "Outcomes" }));
    const table = screen.getByRole("table", {
      name: "Tasks completed and Failures per day, last 7 days",
    });
    // The last day has 3 completed tasks and 2 failures.
    const rows = within(table).getAllByRole("row");
    expect(rows.at(-1)?.textContent).toMatch(/32$/);
  });

  it("shows live stream sections from the activity source", async () => {
    renderAnalytics(fakeInsightsClient());
    await screen.findByRole("region", { name: "Summary" });
    expect(screen.getByText("Session time by agent")).toBeTruthy();
    expect(screen.getByRole("list", { name: "Tool calls per tool" })).toBeTruthy();
    expect(screen.getByText("Session duration")).toBeTruthy();
  });

  it("explains an empty period", async () => {
    const client = fakeInsightsClient();
    client.analytics.mockResolvedValue({
      ...SAMPLE_ANALYTICS,
      totals: { ...SAMPLE_ANALYTICS.totals, events: 0 },
    });
    renderAnalytics(client);
    expect(await screen.findByText("No recorded activity in this period")).toBeTruthy();
  });

  it("shows an error with retry", async () => {
    const client = fakeInsightsClient();
    client.analytics.mockRejectedValueOnce("database is locked");
    const user = renderAnalytics(client);
    expect(await screen.findByText("database is locked")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("region", { name: "Summary" })).toBeTruthy();
    expect(client.analytics).toHaveBeenCalledTimes(2);
  });

  it("keeps live sections and explains recorded history outside the desktop app", async () => {
    renderAnalytics(null);
    expect(
      await screen.findByText("Recorded history is available in the desktop app"),
    ).toBeTruthy();
    expect(screen.getByText("Tool usage")).toBeTruthy();
  });

  it("shows empty live sections when nothing has happened", async () => {
    renderAnalytics(null, "empty");
    await screen.findByText("Recorded history is available in the desktop app");
    await waitFor(() => expect(screen.getByText("No tool calls yet")).toBeTruthy());
    expect(screen.getByText("No ended sessions in this period")).toBeTruthy();
  });
});
