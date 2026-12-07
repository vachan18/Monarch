import { AGENT_KINDS } from "@monarch/event-schema";
import { Play, TriangleAlert } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useNotificationCenter } from "../data/NotificationCenter";
import { AGENT_META } from "../domain/agents";
import type { SettingsState } from "../hooks/useDesktopSettings";
import {
  AGENT_PREFERENCE_KEY,
  CATEGORIES,
  CATEGORY_META,
  DEFAULT_ELEVENLABS_VOICE_ID,
  DEFAULT_ELEVENLABS_VOICE_NAME,
  isValidVoiceId,
  PRIORITIES,
  PRIORITY_LABEL,
  minutesToTime,
  priorityFor,
  timeToMinutes,
  withPriority,
  type AlertStyle,
  type NotificationClient,
  type NotificationPreferences,
  type NotificationSystemStatus,
  type Priority,
  type VoiceInfo,
  type VoiceServiceStatus,
} from "../lib/notifications";
import { errorMessage } from "../lib/settings";
import { SettingList, SettingRow } from "./SettingRow";
import { Button } from "./ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "./ui/card";
import { Segmented } from "./ui/segmented";
import { Select } from "./ui/select";
import { Switch } from "./ui/switch";

type OnChange = (preferences: NotificationPreferences) => void;

const STYLE_OPTIONS: { value: AlertStyle; label: string }[] = [
  { value: "voice", label: "Sound & voice" },
  { value: "sound", label: "Sound only" },
  { value: "silent", label: "Silent" },
];

/** Shared loading, error and desktop-only states for the alert preference cards. */
function PreferencesCard({
  title,
  description,
  state,
  children,
}: {
  title: string;
  description: string;
  state: SettingsState;
  children: (preferences: NotificationPreferences) => ReactNode;
}) {
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>{title}</CardTitle>
          <CardDescription>{description}</CardDescription>
        </div>
      </CardHeader>
      <CardContent>
        {state.status === "ready" ? (
          children(state.settings.notifications)
        ) : state.status === "error" ? (
          <p role="alert" className="text-sm text-error-ink">
            Could not load settings: {state.message}
          </p>
        ) : (
          <p className="text-sm text-muted">
            {state.status === "loading"
              ? "Loading settings…"
              : "Alert settings are available in the Monarch desktop app."}
          </p>
        )}
      </CardContent>
    </Card>
  );
}

/** Which agent events reach the user: priorities, quiet hours and per-agent rules. */
export function NotificationSettingsCard({
  state,
  onChange,
}: {
  state: SettingsState;
  onChange: OnChange;
}) {
  const { client } = useNotificationCenter();
  return (
    <PreferencesCard
      title="Notification rules"
      description="Which agent events interrupt you, and when"
      state={state}
    >
      {(preferences) => (
        <NotificationRulesForm preferences={preferences} client={client} onChange={onChange} />
      )}
    </PreferencesCard>
  );
}

/** How alerts sound: alert style, sound, voice engine and voices. */
export function SoundVoiceSettingsCard({
  state,
  onChange,
}: {
  state: SettingsState;
  onChange: OnChange;
}) {
  const { client } = useNotificationCenter();
  return (
    <PreferencesCard
      title="Audio alerts"
      description="How alerts sound, and what is spoken"
      state={state}
    >
      {(preferences) => (
        <SoundVoiceForm preferences={preferences} client={client} onChange={onChange} />
      )}
    </PreferencesCard>
  );
}

interface FormProps {
  preferences: NotificationPreferences;
  client: NotificationClient | null;
  onChange: OnChange;
}

function NotificationRulesForm({ preferences: p, client, onChange }: FormProps) {
  const set = <K extends keyof NotificationPreferences>(
    key: K,
    value: NotificationPreferences[K],
  ) => onChange({ ...p, [key]: value });
  const setQuiet = <K extends keyof NotificationPreferences["quietHours"]>(
    key: K,
    value: NotificationPreferences["quietHours"][K],
  ) => onChange({ ...p, quietHours: { ...p.quietHours, [key]: value } });

  return (
    <div className="flex flex-col gap-5">
      <SystemStatusNote client={client} />
      <Section title="Delivery">
        <PrioritySetting
          label="Desktop notifications"
          description="Windows notifications at or above this priority."
          value={p.toastMinPriority}
          onChange={(value) => set("toastMinPriority", value)}
        />
        <PrioritySetting
          label="Notification history"
          description="Kept on the Notifications page. Anything shown or announced is always kept."
          value={p.historyMinPriority}
          onChange={(value) => set("historyMinPriority", value)}
        />
      </Section>

      <Section title="Quiet hours">
        <SettingRow
          label="Quiet hours"
          description="No notifications, sounds or speech in this daily window. History is still kept."
        >
          {(labelId) => (
            <Switch
              aria-labelledby={labelId}
              checked={p.quietHours.enabled}
              onCheckedChange={(value) => setQuiet("enabled", value)}
            />
          )}
        </SettingRow>
        {p.quietHours.enabled && (
          <>
            <SettingRow label="From">
              {(labelId) => (
                <TimeInput
                  labelId={labelId}
                  minutes={p.quietHours.startMinute}
                  onChange={(value) => setQuiet("startMinute", value)}
                />
              )}
            </SettingRow>
            <SettingRow label="Until">
              {(labelId) => (
                <TimeInput
                  labelId={labelId}
                  minutes={p.quietHours.endMinute}
                  onChange={(value) => setQuiet("endMinute", value)}
                />
              )}
            </SettingRow>
            <SettingRow
              label="Allow critical alerts"
              description="Permission requests and agent errors still get through."
            >
              {(labelId) => (
                <Switch
                  aria-labelledby={labelId}
                  checked={p.quietHours.allowCritical}
                  onCheckedChange={(value) => setQuiet("allowCritical", value)}
                />
              )}
            </SettingRow>
          </>
        )}
      </Section>

      <Section title="Agents">
        {AGENT_KINDS.map((agent) => {
          const key = AGENT_PREFERENCE_KEY[agent];
          const current = p.agents[key];
          const update = (next: Partial<typeof current>) =>
            onChange({ ...p, agents: { ...p.agents, [key]: { ...current, ...next } } });
          const label = AGENT_META[agent].label;
          return (
            <SettingRow key={agent} label={label}>
              {(labelId) => (
                <div className="flex items-center gap-3">
                  <Select
                    aria-label={`${label}: lowest priority`}
                    value={current.minPriority}
                    disabled={!current.enabled}
                    onChange={(e) => update({ minPriority: e.target.value as Priority })}
                    className="w-40"
                  >
                    {PRIORITIES.map((priority) => (
                      <option key={priority} value={priority}>
                        {priority === "low"
                          ? "Everything"
                          : `${PRIORITY_LABEL[priority]} and above`}
                      </option>
                    ))}
                  </Select>
                  <Switch
                    aria-labelledby={labelId}
                    checked={current.enabled}
                    onCheckedChange={(enabled) => update({ enabled })}
                  />
                </div>
              )}
            </SettingRow>
          );
        })}
      </Section>

      <details className="group">
        <summary className="cursor-pointer text-sm font-medium text-muted hover:text-fg">
          Customize priorities
        </summary>
        <div className="mt-3">
          <SettingList>
            {CATEGORIES.map((category) => (
              <SettingRow key={category} label={CATEGORY_META[category].label}>
                {(labelId) => (
                  <Select
                    aria-labelledby={labelId}
                    value={priorityFor(p, category)}
                    onChange={(e) =>
                      onChange(withPriority(p, category, e.target.value as Priority))
                    }
                    className="w-32"
                  >
                    {PRIORITIES.map((priority) => (
                      <option key={priority} value={priority}>
                        {PRIORITY_LABEL[priority]}
                        {priority === CATEGORY_META[category].defaultPriority ? " (default)" : ""}
                      </option>
                    ))}
                  </Select>
                )}
              </SettingRow>
            ))}
          </SettingList>
        </div>
      </details>
    </div>
  );
}

function SoundVoiceForm({ preferences: p, client, onChange }: FormProps) {
  const set = <K extends keyof NotificationPreferences>(
    key: K,
    value: NotificationPreferences[K],
  ) => onChange({ ...p, [key]: value });

  const [testError, setTestError] = useState<string | null>(null);
  const test = (priority: Priority) => {
    setTestError(null);
    client?.test(priority).catch((error: unknown) => setTestError(errorMessage(error)));
  };

  return (
    <div className="flex flex-col gap-5">
      <SystemStatusNote client={client} />

      <Segmented
        label="Alert style"
        value={p.alertStyle}
        onChange={(value) => set("alertStyle", value)}
        options={STYLE_OPTIONS}
        className="self-start"
      />
      {p.alertStyle !== "silent" && (
        <Section title="Sound">
          <PrioritySetting
            label="Play a sound for"
            description="Permission requests have their own sound; other alerts use the notification sounds."
            value={p.soundMinPriority}
            onChange={(value) => set("soundMinPriority", value)}
          />
          <SettingRow label="Sound volume">
            {(labelId) => (
              <Slider
                labelId={labelId}
                value={p.soundVolume}
                min={0}
                max={100}
                step={5}
                format={(v) => `${v}%`}
                onCommit={(value) => set("soundVolume", value)}
              />
            )}
          </SettingRow>
        </Section>
      )}

      {p.alertStyle === "voice" && (
        <Section title="Voice">
          <SettingRow
            label="Speech engine"
            description="ElevenLabs uses your own API key; the Windows voice works offline."
          >
            {() => (
              <Segmented
                label="Speech engine"
                value={p.voiceProvider}
                onChange={(value) => set("voiceProvider", value)}
                options={[
                  { value: "eleven_labs", label: "ElevenLabs" },
                  { value: "windows", label: "Windows" },
                ]}
                className="shrink-0"
              />
            )}
          </SettingRow>
          {p.voiceProvider === "eleven_labs" && (
            <ElevenLabsSettings
              client={client}
              voiceId={p.elevenlabsVoiceId}
              onVoiceIdChange={(value) => set("elevenlabsVoiceId", value)}
            />
          )}
          <VoiceSetting
            client={client}
            label={p.voiceProvider === "eleven_labs" ? "Fallback Windows voice" : "Voice"}
            value={p.voiceName}
            onChange={(v) => set("voiceName", v)}
          />
          <PrioritySetting
            label="Speak alerts for"
            value={p.voiceMinPriority}
            onChange={(value) => set("voiceMinPriority", value)}
          />
          <SettingRow label="Voice volume">
            {(labelId) => (
              <Slider
                labelId={labelId}
                value={p.voiceVolume}
                min={0}
                max={100}
                step={5}
                format={(v) => `${v}%`}
                onCommit={(value) => set("voiceVolume", value)}
              />
            )}
          </SettingRow>
          <SettingRow label="Speaking rate">
            {(labelId) => (
              <Slider
                labelId={labelId}
                value={p.voiceRate}
                min={50}
                max={200}
                step={10}
                format={(v) => `${(v / 100).toFixed(1)}×`}
                onCommit={(value) => set("voiceRate", value)}
              />
            )}
          </SettingRow>
        </Section>
      )}

      {p.alertStyle !== "silent" && client && (
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" onClick={() => test("high")}>
            <Play aria-hidden="true" /> Test alert
          </Button>
          <Button size="sm" variant="outline" onClick={() => test("critical")}>
            <Play aria-hidden="true" /> Test critical alert
          </Button>
          {testError && (
            <span role="alert" className="text-xs text-error-ink">
              {testError}
            </span>
          )}
        </div>
      )}

      {p.alertStyle === "silent" && (
        <p className="text-sm text-muted">
          Silent: Windows notifications still follow your notification rules, without sound or
          speech.
        </p>
      )}
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="flex flex-col gap-1">
      <h3 className="text-[11px] font-medium tracking-wide text-subtle uppercase">{title}</h3>
      <SettingList>{children}</SettingList>
    </section>
  );
}

function PrioritySetting({
  label,
  description,
  value,
  onChange,
}: {
  label: string;
  description?: string;
  value: Priority;
  onChange: (value: Priority) => void;
}) {
  return (
    <SettingRow label={label} description={description}>
      {(labelId) => (
        <Select
          aria-labelledby={labelId}
          value={value}
          onChange={(e) => onChange(e.target.value as Priority)}
          className="w-44 shrink-0"
        >
          {PRIORITIES.map((priority) => (
            <option key={priority} value={priority}>
              {priority === "critical"
                ? "Critical only"
                : priority === "low"
                  ? "Everything"
                  : `${PRIORITY_LABEL[priority]} and above`}
            </option>
          ))}
        </Select>
      )}
    </SettingRow>
  );
}

/** Range input that saves when the user lets go, not on every step while dragging. */
function Slider({
  labelId,
  value,
  min,
  max,
  step,
  format,
  onCommit,
}: {
  labelId: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onCommit: (value: number) => void;
}) {
  const [draft, setDraft] = useState<number | null>(null);
  const shown = draft ?? value;
  const commit = () => {
    if (draft !== null && draft !== value) onCommit(draft);
    setDraft(null);
  };
  return (
    <div className="flex w-48 shrink-0 items-center gap-3">
      <input
        type="range"
        aria-labelledby={labelId}
        aria-valuetext={format(shown)}
        min={min}
        max={max}
        step={step}
        value={shown}
        onChange={(e) => setDraft(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
        onBlur={commit}
        className="h-1.5 flex-1 cursor-pointer accent-[var(--color-accent)]"
      />
      <span className="w-10 text-right text-xs text-muted tabular-nums">{format(shown)}</span>
    </div>
  );
}

function TimeInput({
  labelId,
  minutes,
  onChange,
}: {
  labelId: string;
  minutes: number;
  onChange: (minutes: number) => void;
}) {
  return (
    <input
      type="time"
      aria-labelledby={labelId}
      value={minutesToTime(minutes)}
      onChange={(e) => {
        const value = timeToMinutes(e.target.value);
        if (value !== null) onChange(value);
      }}
      className="h-9 rounded-lg border border-line bg-canvas/60 px-3 text-sm text-fg [color-scheme:dark] focus-visible:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/30 focus-visible:outline-none"
    />
  );
}

function VoiceSetting({
  client,
  label,
  value,
  onChange,
}: {
  client: NotificationClient | null;
  label: string;
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const [voices, setVoices] = useState<VoiceInfo[] | null>(null);
  useEffect(() => {
    if (!client) return;
    let disposed = false;
    client
      .voices()
      .then((list) => !disposed && setVoices(list))
      .catch(() => !disposed && setVoices([]));
    return () => {
      disposed = true;
    };
  }, [client]);

  const missing = value !== null && voices !== null && !voices.some((v) => v.name === value);
  return (
    <SettingRow
      label={label}
      description={
        voices?.length === 0 ? "No Windows voices found; the system default is used." : undefined
      }
    >
      {(labelId) => (
        <Select
          aria-labelledby={labelId}
          value={value ?? ""}
          disabled={voices === null}
          onChange={(e) => onChange(e.target.value || null)}
          className="w-56 shrink-0"
        >
          <option value="">System default</option>
          {missing && <option value={value}>{value} (not installed)</option>}
          {voices?.map((voice) => (
            <option key={voice.name} value={voice.name}>
              {voice.name} ({voice.language})
            </option>
          ))}
        </Select>
      )}
    </SettingRow>
  );
}

/** Explains when Windows settings keep Monarch from showing or sounding alerts. */
function SystemStatusNote({ client }: { client: NotificationClient | null }) {
  const [status, setStatus] = useState<NotificationSystemStatus | null>(null);
  useEffect(() => {
    if (!client) return;
    let disposed = false;
    const check = () => {
      client
        .systemStatus()
        .then((next) => !disposed && setStatus(next))
        .catch(() => {});
    };
    check();
    // The user may change Windows settings and come back.
    window.addEventListener("focus", check);
    return () => {
      disposed = true;
      window.removeEventListener("focus", check);
    };
  }, [client]);

  const message = !status
    ? null
    : !status.supported
      ? "Notifications, sounds and voice are available on Windows. Alerts are still kept in the history."
      : !status.notificationsEnabled
        ? "Windows notifications are turned off for Monarch (Settings › System › Notifications), so Monarch also stays silent."
        : status.doNotDisturb
          ? "Do not disturb is on. Windows keeps Monarch's notifications in the notification center, and Monarch plays no sounds or speech until it is off."
          : null;
  if (!message) return null;
  return (
    <p
      role="status"
      className="flex items-start gap-2 rounded-lg border border-warning/25 bg-warning/[0.06] px-3 py-2 text-xs text-amber-200"
    >
      <TriangleAlert aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
      {message}
    </p>
  );
}

/**
 * ElevenLabs API key and voice. The key goes straight to Windows Credential Manager through
 * the backend and is never shown again or kept in this component after saving.
 */
function ElevenLabsSettings({
  client,
  voiceId,
  onVoiceIdChange,
}: {
  client: NotificationClient | null;
  voiceId: string;
  onVoiceIdChange: (value: string) => void;
}) {
  const [status, setStatus] = useState<VoiceServiceStatus | null>(null);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [keyError, setKeyError] = useState<string | null>(null);
  const [draftId, setDraftId] = useState<string | null>(null);

  useEffect(() => {
    if (!client) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const refresh = () => {
      client
        .voiceStatus()
        .then((next) => !disposed && setStatus(next))
        .catch(() => {});
    };
    client
      .onVoiceStatusChanged(refresh)
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});
    refresh();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [client]);

  const run = (action: () => Promise<VoiceServiceStatus>) => {
    setBusy(true);
    setKeyError(null);
    action()
      .then((next) => {
        setStatus(next);
        setKey("");
      })
      .catch((error: unknown) => setKeyError(errorMessage(error)))
      .finally(() => setBusy(false));
  };

  const shownId = draftId ?? voiceId;
  const idValid = isValidVoiceId(shownId.trim());
  const commitId = () => {
    if (draftId === null) return;
    const next = draftId.trim();
    if (isValidVoiceId(next) && next !== voiceId) onVoiceIdChange(next);
    setDraftId(null);
  };

  return (
    <li className="flex flex-col gap-3 py-3">
      {status && !status.supported ? (
        <p className="text-xs text-muted">ElevenLabs voices are available on Windows.</p>
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-2">
            <label className="flex min-w-56 flex-1 flex-col gap-1.5 text-sm font-medium">
              ElevenLabs API key
              <input
                type="password"
                autoComplete="off"
                spellCheck={false}
                value={key}
                placeholder={
                  status?.keyConfigured
                    ? "Saved — paste a new key to replace it"
                    : "Paste your API key"
                }
                onChange={(e) => setKey(e.target.value)}
                className="h-9 rounded-lg border border-line bg-canvas/60 px-3 font-mono text-sm text-fg placeholder:font-sans placeholder:text-subtle focus-visible:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/30 focus-visible:outline-none"
              />
            </label>
            <Button
              size="sm"
              disabled={!client || busy || !key.trim()}
              onClick={() => client && run(() => client.setElevenLabsKey(key))}
            >
              Save key
            </Button>
            {status?.keyConfigured && (
              <Button
                size="sm"
                variant="ghost"
                disabled={!client || busy}
                onClick={() => client && run(() => client.removeElevenLabsKey())}
              >
                Remove key
              </Button>
            )}
          </div>
          <p className="text-xs text-muted">
            {status === null
              ? "Checking for a saved key…"
              : status.keyConfigured
                ? "Key saved in Windows Credential Manager."
                : "No key saved — announcements use the Windows voice until you add one."}
          </p>
          {keyError && (
            <p role="alert" className="text-xs text-error-ink">
              {keyError}
            </p>
          )}
          {status?.lastError && (
            <p
              role="alert"
              className="rounded-lg border border-warning/25 bg-warning/[0.06] px-3 py-2 text-xs text-amber-200"
            >
              {status.lastError}. The Windows voice was used instead.
            </p>
          )}

          <div className="flex flex-wrap items-end gap-2">
            <label className="flex min-w-56 flex-1 flex-col gap-1.5 text-sm font-medium">
              ElevenLabs voice ID
              <input
                type="text"
                spellCheck={false}
                value={shownId}
                aria-invalid={!idValid}
                onChange={(e) => setDraftId(e.target.value)}
                onBlur={commitId}
                onKeyDown={(e) => e.key === "Enter" && commitId()}
                className="h-9 rounded-lg border border-line bg-canvas/60 px-3 font-mono text-sm text-fg focus-visible:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/30 focus-visible:outline-none aria-[invalid=true]:border-error/60"
              />
            </label>
            {voiceId !== DEFAULT_ELEVENLABS_VOICE_ID && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  setDraftId(null);
                  onVoiceIdChange(DEFAULT_ELEVENLABS_VOICE_ID);
                }}
              >
                Use Bunty
              </Button>
            )}
          </div>
          <p className="text-xs text-muted">
            {voiceId === DEFAULT_ELEVENLABS_VOICE_ID ? `${DEFAULT_ELEVENLABS_VOICE_NAME}. ` : ""}
            {idValid ? "" : "Use letters and digits only. "}
            Each announcement phrase (for example “Claude Code has completed its task.”) is sent to
            ElevenLabs once, then played from a cache on this PC. Summaries, paths and code are
            never sent. ElevenLabs only allows Voice Library voices through the API on paid plans.
          </p>
        </>
      )}
    </li>
  );
}
