// @vitest-environment jsdom
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { InsightsProvider } from "../data/InsightsContext";
import { fakeInsightsClient } from "../test/fakeInsightsClient";
import { InsightsScreen, formatDay } from "./InsightsScreen";

function renderScreen(client: ReturnType<typeof fakeInsightsClient> | null) {
  const navigate = vi.fn();
  render(
    <InsightsProvider client={client}>
      <InsightsScreen navigate={navigate} />
    </InsightsProvider>,
  );
  return navigate;
}

describe("InsightsScreen", () => {
  it("shows measured analytics from the backend", async () => {
    const client = fakeInsightsClient();
    renderScreen(client);
    const summary = await screen.findByRole("region", { name: "Summary" });
    expect(within(summary).getByText("Tasks completed")).toBeTruthy();
    expect(within(summary).getByText("3")).toBeTruthy();
    expect(within(summary).getByText("90%")).toBeTruthy();
    expect(client.analytics).toHaveBeenCalledWith(7);

    expect(screen.getByRole("cell", { name: "Claude Code" })).toBeTruthy();
    expect(screen.getByRole("cell", { name: "api" })).toBeTruthy();
    // No AI request is made just by opening the screen.
    for (const call of client.summary.mock.calls) expect(call[1]).toBe(false);
  });

  it("changes the period and summarizes a project", async () => {
    const client = fakeInsightsClient();
    const user = userEvent.setup();
    renderScreen(client);
    await screen.findByRole("region", { name: "Summary" });
    await user.click(screen.getByRole("radio", { name: "30 days" }));
    expect(client.analytics).toHaveBeenLastCalledWith(30);

    await user.click(await screen.findByRole("button", { name: "Summarize" }));
    expect(client.summary).toHaveBeenCalledWith({ kind: "project", projectId: 1, days: 30 }, false);
    expect(screen.getByRole("button", { name: "Back to recent activity" })).toBeTruthy();
  });

  it("explains that insights need the desktop app", () => {
    renderScreen(null);
    expect(screen.getByText("Available in the desktop app")).toBeTruthy();
  });

  it("formats day labels", () => {
    expect(formatDay("2026-12-02")).toMatch(/2/);
    expect(formatDay("not-a-day")).toBe("not-a-day");
  });
});
