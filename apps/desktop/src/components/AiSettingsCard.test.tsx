// @vitest-environment jsdom
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { SettingsState } from "../hooks/useDesktopSettings";
import type { InsightPreferences } from "../lib/insights";
import { DEFAULT_PREFERENCES } from "../test/fakeNotificationClient";
import { DEFAULT_INSIGHT_PREFERENCES, fakeInsightsClient } from "../test/fakeInsightsClient";
import { AiSettingsCard } from "./AiSettingsCard";

function ready(insights: InsightPreferences = DEFAULT_INSIGHT_PREFERENCES): SettingsState {
  return {
    status: "ready",
    actionError: null,
    settings: {
      widgetVisible: true,
      widgetAlwaysOnTop: true,
      widgetExpanded: false,
      notificationsEnabled: true,
      launchOnStartup: false,
      notifications: DEFAULT_PREFERENCES,
      insights,
    },
  };
}

const last = (onChange: ReturnType<typeof vi.fn>) =>
  onChange.mock.calls.at(-1)?.[0] as InsightPreferences;

describe("AiSettingsCard", () => {
  it("is off by default and turns AI on", async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(<AiSettingsCard state={ready()} client={fakeInsightsClient()} onChange={onChange} />);
    const toggle = screen.getByRole("switch", { name: "Generate AI summaries" });
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    expect(
      screen
        .getByRole("switch", { name: "AI context for important alerts" })
        .hasAttribute("disabled"),
    ).toBe(true);
    await user.click(toggle);
    expect(last(onChange).aiEnabled).toBe(true);
  });

  it("saves a key for the selected provider without keeping it in the form", async () => {
    const client = fakeInsightsClient();
    const user = userEvent.setup();
    render(<AiSettingsCard state={ready()} client={client} onChange={vi.fn()} />);
    const input = await screen.findByLabelText("Google AI API key");
    await user.type(input, "AIzaTEST");
    await user.click(screen.getByRole("button", { name: "Save key" }));
    expect(client.setKey).toHaveBeenCalledWith("google", "AIzaTEST");
    await waitFor(() => expect((input as HTMLInputElement).value).toBe(""));
    expect(await screen.findByText("Key saved in Windows Credential Manager.")).toBeTruthy();
    expect(screen.getByText("Ready")).toBeTruthy();
  });

  it("switches provider and rejects invalid model names", async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(<AiSettingsCard state={ready()} client={fakeInsightsClient()} onChange={onChange} />);
    await user.click(screen.getByRole("radio", { name: "Groq" }));
    expect(last(onChange).provider).toBe("groq");

    const model = screen.getByLabelText("Model");
    await user.clear(model);
    await user.type(model, "bad model{Enter}");
    expect(onChange).toHaveBeenCalledTimes(1);
    await user.clear(model);
    await user.type(model, "gemini-3.8-flash{Enter}");
    expect(last(onChange).models.google).toBe("gemini-3.8-flash");
  });

  it("explains that AI needs the desktop app", () => {
    render(<AiSettingsCard state={{ status: "unavailable" }} client={null} onChange={vi.fn()} />);
    expect(screen.getByText(/available in the Monarch desktop app/)).toBeTruthy();
  });
});
