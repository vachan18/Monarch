// @vitest-environment jsdom
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { NotificationCenterProvider } from "../data/NotificationCenter";
import type { NotificationPreferences, NotificationSystemStatus } from "../lib/notifications";
import { DEFAULT_PREFERENCES, fakeNotificationClient } from "../test/fakeNotificationClient";
import { NotificationSettingsCard, SoundVoiceSettingsCard } from "./NotificationSettingsCard";
import { DEFAULT_INSIGHT_PREFERENCES } from "../test/fakeInsightsClient";

function renderCard(
  preferences: NotificationPreferences = DEFAULT_PREFERENCES,
  status?: NotificationSystemStatus,
) {
  const backend = fakeNotificationClient([], status);
  const onChange = vi.fn();
  const user = userEvent.setup();
  const view = render(
    <NotificationCenterProvider client={backend.client}>
      <>
        <NotificationSettingsCard
          state={{
            status: "ready",
            actionError: null,
            settings: {
              widgetVisible: true,
              widgetAlwaysOnTop: true,
              widgetExpanded: false,
              notificationsEnabled: true,
              launchOnStartup: false,
              notifications: preferences,
              insights: DEFAULT_INSIGHT_PREFERENCES,
            },
          }}
          onChange={onChange}
        />
        <SoundVoiceSettingsCard
          state={{
            status: "ready",
            actionError: null,
            settings: {
              widgetVisible: true,
              widgetAlwaysOnTop: true,
              widgetExpanded: false,
              notificationsEnabled: true,
              launchOnStartup: false,
              notifications: preferences,
              insights: DEFAULT_INSIGHT_PREFERENCES,
            },
          }}
          onChange={onChange}
        />
      </>
    </NotificationCenterProvider>,
  );
  return { backend, onChange, user, view };
}

const lastChange = (onChange: ReturnType<typeof vi.fn>) =>
  onChange.mock.calls.at(-1)?.[0] as NotificationPreferences;

describe("alert settings (notification rules and sound & voice)", () => {
  it("switches between voice, sound-only and silent", async () => {
    const { onChange, user } = renderCard();
    const style = screen.getByRole("radiogroup", { name: "Alert style" });
    expect(
      within(style).getByRole("radio", { name: "Sound only" }).getAttribute("aria-checked"),
    ).toBe("true");
    expect(screen.queryByRole("region", { name: "Voice" })).toBeNull();

    await user.click(within(style).getByRole("radio", { name: "Sound & voice" }));
    expect(lastChange(onChange).alertStyle).toBe("voice");
    await user.click(within(style).getByRole("radio", { name: "Silent" }));
    expect(lastChange(onChange).alertStyle).toBe("silent");
  });

  it("offers installed voices, volume, rate and a test button in voice mode", async () => {
    const { backend, onChange, user } = renderCard({
      ...DEFAULT_PREFERENCES,
      alertStyle: "voice",
      voiceProvider: "windows",
    });
    const voice = screen.getByRole("combobox", { name: "Voice" });
    await waitFor(() => expect((voice as HTMLSelectElement).disabled).toBe(false));
    await user.selectOptions(voice, "Microsoft Zira");
    expect(lastChange(onChange).voiceName).toBe("Microsoft Zira");
    await user.selectOptions(voice, "");
    expect(lastChange(onChange).voiceName).toBeNull();

    // Sliders save when released, not on every step.
    const volume = screen.getByRole("slider", { name: "Voice volume" });
    fireEvent.change(volume, { target: { value: "40" } });
    expect(onChange.mock.calls.some(([p]) => p.voiceVolume === 40)).toBe(false);
    fireEvent.blur(volume);
    expect(lastChange(onChange).voiceVolume).toBe(40);

    const rate = screen.getByRole("slider", { name: "Speaking rate" });
    fireEvent.change(rate, { target: { value: "150" } });
    fireEvent.keyUp(rate);
    expect(lastChange(onChange).voiceRate).toBe(150);

    await user.click(screen.getByRole("button", { name: "Test critical alert" }));
    expect(backend.client.test).toHaveBeenCalledWith("critical");
  });

  it("keeps a selected voice that is no longer installed visible", async () => {
    renderCard({ ...DEFAULT_PREFERENCES, alertStyle: "voice", voiceName: "Old Voice" });
    expect(await screen.findByRole("option", { name: "Old Voice (not installed)" })).toBeTruthy();
  });

  it("configures thresholds, quiet hours, agents and priorities", async () => {
    const { onChange, user, view } = renderCard();
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Desktop notifications" }),
      "critical",
    );
    expect(lastChange(onChange).toastMinPriority).toBe("critical");

    await user.click(screen.getByRole("switch", { name: "Quiet hours" }));
    expect(lastChange(onChange).quietHours.enabled).toBe(true);

    view.rerender(
      <NotificationCenterProvider client={fakeNotificationClient().client}>
        <NotificationSettingsCard
          state={{
            status: "ready",
            actionError: null,
            settings: {
              widgetVisible: true,
              widgetAlwaysOnTop: true,
              widgetExpanded: false,
              notificationsEnabled: true,
              launchOnStartup: false,
              notifications: {
                ...DEFAULT_PREFERENCES,
                quietHours: { ...DEFAULT_PREFERENCES.quietHours, enabled: true },
              },
              insights: DEFAULT_INSIGHT_PREFERENCES,
            },
          }}
          onChange={onChange}
        />
      </NotificationCenterProvider>,
    );
    const from = screen.getByLabelText("From") as HTMLInputElement;
    expect(from.value).toBe("22:00");
    fireEvent.change(from, { target: { value: "23:30" } });
    expect(lastChange(onChange).quietHours.startMinute).toBe(23 * 60 + 30);
    await user.click(screen.getByRole("switch", { name: "Allow critical alerts" }));
    expect(lastChange(onChange).quietHours.allowCritical).toBe(false);

    await user.click(screen.getByRole("switch", { name: "VS Code" }));
    expect(lastChange(onChange).agents.vscode.enabled).toBe(false);
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Antigravity: lowest priority" }),
      "high",
    );
    expect(lastChange(onChange).agents.antigravity.minPriority).toBe("high");

    await user.click(screen.getByText("Customize priorities"));
    await user.selectOptions(screen.getByRole("combobox", { name: "Tests passed" }), "high");
    expect(lastChange(onChange).priorities).toEqual({ tests_completed: "high" });
  });

  it("explains when Windows keeps Monarch silent", async () => {
    renderCard(DEFAULT_PREFERENCES, {
      supported: true,
      notificationsEnabled: true,
      doNotDisturb: true,
    });
    // Both cards explain it, since either may be the only one on screen.
    const notes = await screen.findAllByRole("status");
    expect(notes).toHaveLength(2);
    for (const note of notes) expect(note.textContent).toMatch(/Do not disturb is on/);
  });

  it("says nothing when Windows allows alerts", async () => {
    const { backend } = renderCard();
    await waitFor(() => expect(backend.client.systemStatus).toHaveBeenCalled());
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("uses the Bunty ElevenLabs voice by default and saves the key without echoing it", async () => {
    const { backend, onChange, user } = renderCard({ ...DEFAULT_PREFERENCES, alertStyle: "voice" });
    const engine = screen.getByRole("radiogroup", { name: "Speech engine" });
    expect(
      within(engine).getByRole("radio", { name: "ElevenLabs" }).getAttribute("aria-checked"),
    ).toBe("true");
    expect((screen.getByLabelText("ElevenLabs voice ID") as HTMLInputElement).value).toBe(
      "ibbx9zDYGvLgtYzRbqqG",
    );
    expect(screen.getByText(/Bunty – Smart Friendly Assistant/)).toBeTruthy();
    expect(await screen.findByText(/No key saved/)).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "Fallback Windows voice" })).toBeTruthy();

    const keyInput = screen.getByLabelText("ElevenLabs API key") as HTMLInputElement;
    expect(keyInput.type).toBe("password");
    await user.type(keyInput, "sk_live_123");
    await user.click(screen.getByRole("button", { name: "Save key" }));
    expect(backend.client.setElevenLabsKey).toHaveBeenCalledWith("sk_live_123");
    expect(await screen.findByText("Key saved in Windows Credential Manager.")).toBeTruthy();
    expect(keyInput.value).toBe("");

    await user.click(screen.getByRole("button", { name: "Remove key" }));
    expect(backend.client.removeElevenLabsKey).toHaveBeenCalledOnce();
    expect(await screen.findByText(/No key saved/)).toBeTruthy();

    await user.click(within(engine).getByRole("radio", { name: "Windows" }));
    expect(lastChange(onChange).voiceProvider).toBe("windows");
  });

  it("validates the voice ID and shows ElevenLabs errors as they happen", async () => {
    const { backend, onChange, user } = renderCard({ ...DEFAULT_PREFERENCES, alertStyle: "voice" });
    const id = screen.getByLabelText("ElevenLabs voice ID");
    await user.clear(id);
    await user.type(id, "bad id!");
    fireEvent.blur(id);
    expect(onChange.mock.calls.some(([p]) => p.elevenlabsVoiceId === "bad id!")).toBe(false);

    await user.clear(id);
    await user.type(id, "21m00Tcm4TlvDq8ikWAM{Enter}");
    expect(lastChange(onChange).elevenlabsVoiceId).toBe("21m00Tcm4TlvDq8ikWAM");

    await waitFor(() => expect(backend.client.onVoiceStatusChanged).toHaveBeenCalled());
    act(() => backend.voiceError("ElevenLabs rejected the API key (HTTP 401)"));
    expect(
      await screen.findByText(/ElevenLabs rejected the API key \(HTTP 401\)\. The Windows voice/),
    ).toBeTruthy();
  });

  it("does not offer ElevenLabs settings for the Windows engine", () => {
    renderCard({ ...DEFAULT_PREFERENCES, alertStyle: "voice", voiceProvider: "windows" });
    expect(screen.queryByLabelText("ElevenLabs API key")).toBeNull();
    expect(screen.getByRole("combobox", { name: "Voice" })).toBeTruthy();
  });
});
