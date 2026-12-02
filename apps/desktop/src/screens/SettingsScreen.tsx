import { AGENT_KINDS } from "@monarch/event-schema";
import type { ReactNode } from "react";
import { useId } from "react";
import { usePreferences, type Preferences } from "../app/preferences";
import { AgentIcon } from "../components/AgentBadge";
import { AntigravityConnectorCard } from "../components/AntigravityConnectorCard";
import { ClaudeCodeConnectorCard } from "../components/ClaudeCodeConnectorCard";
import { PageHeader } from "../components/PageHeader";
import { ConnectionBadge } from "../components/StatusIndicator";
import { Badge } from "../components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { Select } from "../components/ui/select";
import { Switch } from "../components/ui/switch";
import { useData } from "../data/DataProvider";
import { AGENT_META } from "../domain/agents";
import type { SettingsState } from "../hooks/useDesktopSettings";
import type { DesktopSettings } from "../lib/settings";
import { WidgetGallery } from "../widget/WidgetGallery";

export type SettingKey = Exclude<keyof DesktopSettings, "widgetExpanded">;

const DESKTOP_SETTINGS: { key: SettingKey; label: string; description: string }[] = [
  {
    key: "widgetVisible",
    label: "Floating widget",
    description: "Show the compact activity widget on your desktop.",
  },
  {
    key: "widgetAlwaysOnTop",
    label: "Keep widget on top",
    description: "Keep the widget above other windows.",
  },
  {
    key: "notificationsEnabled",
    label: "Desktop notifications",
    description:
      "Saved preference. Desktop alerts are delivered once agent integrations are available.",
  },
  {
    key: "launchOnStartup",
    label: "Launch on Windows startup",
    description: "Start Monarch in the system tray when you sign in.",
  },
];

interface SettingsScreenProps {
  desktop: SettingsState;
  onDesktopChange: (key: SettingKey, value: boolean) => void;
}

export function SettingsScreen({ desktop, onDesktopChange }: SettingsScreenProps) {
  return (
    <>
      <PageHeader
        title="Settings"
        description="Closing the dashboard keeps Monarch running in the system tray."
      />
      <div className="grid items-start gap-4 xl:grid-cols-2">
        <div className="flex flex-col gap-4">
          <Card>
            <CardHeader>
              <div>
                <CardTitle>Desktop</CardTitle>
                <CardDescription>Window, tray and startup behaviour</CardDescription>
              </div>
            </CardHeader>
            <CardContent>
              <DesktopSettingsBody state={desktop} onChange={onDesktopChange} />
            </CardContent>
          </Card>
          <AlertsCard />
          <AiCard />
        </div>
        <div className="flex flex-col gap-4">
          <Card>
            <CardHeader>
              <div>
                <CardTitle>Floating widget</CardTitle>
                <CardDescription>
                  The widget switches state automatically as agents work
                </CardDescription>
              </div>
            </CardHeader>
            <CardContent>
              <WidgetGallery />
            </CardContent>
          </Card>
          <ClaudeCodeConnectorCard />
          <AntigravityConnectorCard />
          <IntegrationsCard />
        </div>
      </div>
    </>
  );
}

export function DesktopSettingsBody({
  state,
  onChange,
}: {
  state: SettingsState;
  onChange: SettingsScreenProps["onDesktopChange"];
}) {
  switch (state.status) {
    case "loading":
      return <p className="text-sm text-muted">Loading settings…</p>;
    case "unavailable":
      return (
        <p className="text-sm text-muted">Settings are available in the Monarch desktop app.</p>
      );
    case "error":
      return (
        <p role="alert" className="text-sm text-red-300">
          Could not load settings: {state.message}
        </p>
      );
    case "ready":
      return (
        <>
          {state.actionError && (
            <p
              role="alert"
              className="mb-3 rounded-lg border border-error/25 bg-error/[0.06] px-3 py-2 text-sm text-red-300"
            >
              {state.actionError}
            </p>
          )}
          <SettingList>
            {DESKTOP_SETTINGS.map(({ key, label, description }) => (
              <SettingRow key={key} label={label} description={description}>
                {(labelId) => (
                  <Switch
                    aria-labelledby={labelId}
                    checked={state.settings[key]}
                    onCheckedChange={(value) => onChange(key, value)}
                  />
                )}
              </SettingRow>
            ))}
          </SettingList>
        </>
      );
  }
}

type BooleanPreference = {
  [K in keyof Preferences]: Preferences[K] extends boolean ? K : never;
}[keyof Preferences];

function PreferenceSwitch({
  name,
  label,
  description,
  disabled,
}: {
  name: BooleanPreference;
  label: string;
  description: string;
  disabled?: boolean;
}) {
  const { preferences, update } = usePreferences();
  return (
    <SettingRow label={label} description={description}>
      {(labelId) => (
        <Switch
          aria-labelledby={labelId}
          disabled={disabled}
          checked={preferences[name]}
          onCheckedChange={(value) => update(name, value)}
        />
      )}
    </SettingRow>
  );
}

function PreviewNote() {
  return <Badge tone="neutral">Applies in a later release</Badge>;
}

function AlertsCard() {
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>Alerts, sound & voice</CardTitle>
          <CardDescription>Choose which agent events interrupt you</CardDescription>
        </div>
        <PreviewNote />
      </CardHeader>
      <CardContent>
        <SettingList>
          <PreferenceSwitch
            name="notifyAttention"
            label="Needs input"
            description="An agent is waiting for permission or an answer."
          />
          <PreferenceSwitch
            name="notifyCompleted"
            label="Completed"
            description="A session or response finished."
          />
          <PreferenceSwitch
            name="notifyFailed"
            label="Failed"
            description="A session stopped with errors."
          />
          <PreferenceSwitch
            name="soundEnabled"
            label="Sound"
            description="Play a short chime with each alert."
          />
          <PreferenceSwitch
            name="voiceEnabled"
            label="Voice announcements"
            description="Read alerts aloud using Windows speech."
          />
        </SettingList>
      </CardContent>
    </Card>
  );
}

function AiCard() {
  const { preferences, update } = usePreferences();
  const providerId = useId();
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>AI summaries</CardTitle>
          <CardDescription>Summarize finished sessions with your own API key</CardDescription>
        </div>
        <PreviewNote />
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <div className="flex flex-col gap-1.5">
          <label htmlFor={providerId} className="text-sm font-medium">
            Provider
          </label>
          <Select
            id={providerId}
            value={preferences.aiProvider}
            onChange={(e) => update("aiProvider", e.target.value as Preferences["aiProvider"])}
          >
            <option value="off">Off</option>
            <option value="anthropic">Anthropic</option>
            <option value="google">Google AI</option>
          </Select>
          <p className="text-xs text-muted">
            Only short event summaries are sent — never full prompts, code or tool output.
          </p>
        </div>
        <SettingList>
          <PreferenceSwitch
            name="aiSummaries"
            label="Summarize completed sessions"
            description="Generate a short recap when a session ends."
            disabled={preferences.aiProvider === "off"}
          />
        </SettingList>
      </CardContent>
    </Card>
  );
}

function IntegrationsCard() {
  const { state } = useData();
  const agents = state.status === "ready" ? state.snapshot.agents : null;
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>Integrations</CardTitle>
          <CardDescription>
            Monarch adds to existing hook settings and never replaces them
          </CardDescription>
        </div>
      </CardHeader>
      <CardContent>
        <ul className="divide-y divide-line">
          {AGENT_KINDS.map((agent) => {
            const connection = agents?.find((a) => a.agent === agent);
            return (
              <li key={agent} className="flex items-center gap-3 py-3 first:pt-0 last:pb-0">
                <AgentIcon agent={agent} />
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-medium">{AGENT_META[agent].label}</p>
                  <p className="text-xs text-muted">
                    {connection?.integration ?? "Status unavailable"}
                  </p>
                </div>
                {connection && <ConnectionBadge status={connection.status} />}
              </li>
            );
          })}
        </ul>
      </CardContent>
    </Card>
  );
}

function SettingList({ children }: { children: ReactNode }) {
  return <ul className="-my-3 divide-y divide-line">{children}</ul>;
}

function SettingRow({
  label,
  description,
  children,
}: {
  label: string;
  description: string;
  children: (labelId: string) => ReactNode;
}) {
  const id = useId();
  return (
    <li className="flex items-center justify-between gap-6 py-3">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span id={id} className="text-sm font-medium">
          {label}
        </span>
        <span className="text-xs text-muted">{description}</span>
      </div>
      {children(id)}
    </li>
  );
}
