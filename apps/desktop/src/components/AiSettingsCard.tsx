import { ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { SettingsState } from "../hooks/useDesktopSettings";
import {
  AI_PROVIDERS,
  PROVIDER_META,
  isValidModelId,
  type AiProvider,
  type AiStatus,
  type InsightPreferences,
  type InsightsClient,
} from "../lib/insights";
import { errorMessage } from "../lib/settings";
import { SettingList, SettingRow } from "./SettingRow";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "./ui/card";
import { Segmented } from "./ui/segmented";
import { Switch } from "./ui/switch";

const INPUT =
  "h-9 rounded-lg border border-line bg-canvas/60 px-3 font-mono text-sm text-fg placeholder:font-sans placeholder:text-subtle focus-visible:border-accent/60 focus-visible:ring-2 focus-visible:ring-accent/30 focus-visible:outline-none aria-[invalid=true]:border-error/60 disabled:opacity-50";

/**
 * AI summaries: provider, model, API key, what is shared and request limits. Keys go straight
 * to Windows Credential Manager through the backend and are never shown again.
 */
export function AiSettingsCard({
  state,
  client,
  onChange,
}: {
  state: SettingsState;
  client: InsightsClient | null;
  onChange: (preferences: InsightPreferences) => void;
}) {
  const [status, setStatus] = useState<AiStatus | null>(null);
  const prefs = state.status === "ready" ? state.settings.insights : null;

  const refresh = useCallback(() => {
    client
      ?.status()
      .then(setStatus)
      .catch(() => {});
  }, [client]);
  // Re-read when preferences change (provider, limits) so "ready" and usage stay accurate.
  useEffect(() => refresh(), [refresh, prefs]);

  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>AI summaries</CardTitle>
          <CardDescription>
            Optional. Uses your own API key; analytics and notifications work without it
          </CardDescription>
        </div>
        {status?.ready && <Badge tone="success">Ready</Badge>}
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {!prefs || !client ? (
          <p className="text-sm text-muted">
            {state.status === "loading"
              ? "Loading…"
              : "AI summaries are available in the Monarch desktop app."}
          </p>
        ) : (
          <AiSettings
            prefs={prefs}
            status={status}
            client={client}
            onStatus={setStatus}
            onChange={onChange}
          />
        )}
      </CardContent>
    </Card>
  );
}

function AiSettings({
  prefs,
  status,
  client,
  onStatus,
  onChange,
}: {
  prefs: InsightPreferences;
  status: AiStatus | null;
  client: InsightsClient;
  onStatus: (status: AiStatus) => void;
  onChange: (preferences: InsightPreferences) => void;
}) {
  const set = <K extends keyof InsightPreferences>(key: K, value: InsightPreferences[K]) =>
    onChange({ ...prefs, [key]: value });
  const provider = prefs.provider;
  const providerStatus = status?.providers.find((p) => p.provider === provider);

  return (
    <>
      <SettingList>
        <SettingRow
          label="Generate AI summaries"
          description="Send redacted activity facts to the selected provider when you ask for a summary."
        >
          {(labelId) => (
            <Switch
              aria-labelledby={labelId}
              checked={prefs.aiEnabled}
              onCheckedChange={(value) => set("aiEnabled", value)}
            />
          )}
        </SettingRow>
      </SettingList>

      <div className="flex flex-col gap-1.5">
        <span className="text-sm font-medium">Provider</span>
        <Segmented
          label="AI provider"
          value={provider}
          onChange={(value: AiProvider) => set("provider", value)}
          options={AI_PROVIDERS.map((p) => ({ value: p, label: PROVIDER_META[p].label }))}
        />
        <p className="text-xs text-muted">{PROVIDER_META[provider].note}</p>
      </div>

      <ApiKeyField
        key={provider}
        provider={provider}
        configured={providerStatus?.keyConfigured ?? null}
        client={client}
        onStatus={onStatus}
      />

      <ModelField
        key={`model-${provider}`}
        value={prefs.models[provider]}
        defaultModel={providerStatus?.defaultModel ?? null}
        onCommit={(model) => set("models", { ...prefs.models, [provider]: model })}
      />

      <SettingList>
        <SettingRow
          label="Include event descriptions"
          description="Redacted one-line descriptions such as file names and commands. When off, only event types, tool names, outcomes and counts are sent."
        >
          {(labelId) => (
            <Switch
              aria-labelledby={labelId}
              disabled={!prefs.aiEnabled}
              checked={prefs.shareEventDetails}
              onCheckedChange={(value) => set("shareEventDetails", value)}
            />
          )}
        </SettingRow>
        <SettingRow
          label="AI context for important alerts"
          description="After a task, error or failure alert, add a one-sentence AI interpretation to its history entry. Uses one request per alert."
        >
          {(labelId) => (
            <Switch
              aria-labelledby={labelId}
              disabled={!prefs.aiEnabled}
              checked={prefs.aiNotificationContext}
              onCheckedChange={(value) => set("aiNotificationContext", value)}
            />
          )}
        </SettingRow>
      </SettingList>

      <div className="flex flex-wrap items-end gap-3">
        <LimitField
          label="Requests per minute"
          value={prefs.requestsPerMinute}
          max={30}
          onCommit={(value) => set("requestsPerMinute", value)}
        />
        <LimitField
          label="Requests per day"
          value={prefs.requestsPerDay}
          max={1000}
          onCommit={(value) => set("requestsPerDay", value)}
        />
        {status && (
          <p className="pb-2 text-xs text-muted">
            {status.requestsToday} of {status.requestsPerDay} used today
          </p>
        )}
      </div>

      {status?.lastError && (
        <p
          role="alert"
          className="rounded-lg border border-warning/25 bg-warning/[0.06] px-3 py-2 text-xs text-amber-200"
        >
          Last AI request failed: {status.lastError}
        </p>
      )}

      <p className="flex items-start gap-2 text-xs text-muted">
        <ShieldCheck aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
        Never sent: source code, prompts, tool output or full file paths. Secrets, e-mail addresses
        and user names in paths are removed first. Identical requests are answered from a local
        cache.
      </p>
      <div>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => {
            client.clearCache().catch(() => {});
          }}
        >
          Clear cached summaries
        </Button>
      </div>
    </>
  );
}

function ApiKeyField({
  provider,
  configured,
  client,
  onStatus,
}: {
  provider: AiProvider;
  configured: boolean | null;
  client: InsightsClient;
  onStatus: (status: AiStatus) => void;
}) {
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const meta = PROVIDER_META[provider];

  const run = (action: () => Promise<AiStatus>) => {
    setBusy(true);
    setError(null);
    action()
      .then((next) => {
        onStatus(next);
        setKey("");
      })
      .catch((e: unknown) => setError(errorMessage(e)))
      .finally(() => setBusy(false));
  };

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex flex-wrap items-end gap-2">
        <label className="flex min-w-56 flex-1 flex-col gap-1.5 text-sm font-medium">
          {meta.label} API key
          <input
            type="password"
            autoComplete="off"
            spellCheck={false}
            value={key}
            placeholder={
              configured ? "Saved — paste a new key to replace it" : "Paste your API key"
            }
            onChange={(e) => setKey(e.target.value)}
            className={INPUT}
          />
        </label>
        <Button
          size="sm"
          disabled={busy || !key.trim()}
          onClick={() => run(() => client.setKey(provider, key))}
        >
          Save key
        </Button>
        {configured && (
          <Button
            size="sm"
            variant="ghost"
            disabled={busy}
            onClick={() => run(() => client.removeKey(provider))}
          >
            Remove key
          </Button>
        )}
      </div>
      <p className="text-xs text-muted">
        {configured === null
          ? "Checking for a saved key…"
          : configured
            ? "Key saved in Windows Credential Manager."
            : `${meta.keyHint}. Consumer subscriptions do not include API access.`}
      </p>
      {error && (
        <p role="alert" className="text-xs text-error-ink">
          {error}
        </p>
      )}
    </div>
  );
}

function ModelField({
  value,
  defaultModel,
  onCommit,
}: {
  value: string;
  defaultModel: string | null;
  onCommit: (model: string) => void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = draft ?? value;
  const valid = isValidModelId(shown.trim());
  const commit = () => {
    if (draft === null) return;
    const next = draft.trim();
    if (isValidModelId(next) && next !== value) onCommit(next);
    setDraft(null);
  };
  return (
    <div className="flex flex-wrap items-end gap-2">
      <label className="flex min-w-56 flex-1 flex-col gap-1.5 text-sm font-medium">
        Model
        <input
          type="text"
          spellCheck={false}
          value={shown}
          aria-invalid={!valid}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => e.key === "Enter" && commit()}
          className={INPUT}
        />
      </label>
      {defaultModel && value !== defaultModel && (
        <Button
          size="sm"
          variant="ghost"
          onClick={() => {
            setDraft(null);
            onCommit(defaultModel);
          }}
        >
          Use default ({defaultModel})
        </Button>
      )}
    </div>
  );
}

function LimitField({
  label,
  value,
  max,
  onCommit,
}: {
  label: string;
  value: number;
  max: number;
  onCommit: (value: number) => void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    if (draft === null) return;
    const next = Math.trunc(Number(draft));
    if (Number.isFinite(next) && next >= 1 && next <= max && next !== value) onCommit(next);
    setDraft(null);
  };
  return (
    <label className="flex w-36 flex-col gap-1.5 text-sm font-medium">
      {label}
      <input
        type="number"
        min={1}
        max={max}
        value={draft ?? String(value)}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => e.key === "Enter" && commit()}
        className={INPUT}
      />
    </label>
  );
}
