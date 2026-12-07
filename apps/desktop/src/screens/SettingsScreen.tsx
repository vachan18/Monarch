import { AGENT_KINDS } from "@monarch/event-schema";
import {
  Bell,
  Database,
  KeyRound,
  Lock,
  Palette,
  PictureInPicture2,
  Plug,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Volume2,
  type LucideIcon,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { AgentIcon } from "../components/AgentBadge";
import { AiSettingsCard } from "../components/AiSettingsCard";
import { AntigravityConnectorCard } from "../components/AntigravityConnectorCard";
import { ClaudeCodeConnectorCard } from "../components/ClaudeCodeConnectorCard";
import {
  NotificationSettingsCard,
  SoundVoiceSettingsCard,
} from "../components/NotificationSettingsCard";
import { PageHeader } from "../components/PageHeader";
import { SettingList, SettingRow } from "../components/SettingRow";
import { ConnectionBadge } from "../components/StatusIndicator";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { Dialog, DialogClose, DialogContent } from "../components/ui/dialog";
import { Kbd } from "../components/ui/kbd";
import { Segmented } from "../components/ui/segmented";
import { Switch } from "../components/ui/switch";
import { useData } from "../data/DataProvider";
import { useNotificationCenter } from "../data/NotificationCenter";
import { AGENT_META } from "../domain/agents";
import type { SettingsState } from "../hooks/useDesktopSettings";
import {
  AI_PROVIDERS,
  PROVIDER_META,
  type AiStatus,
  type InsightPreferences,
  type InsightsClient,
} from "../lib/insights";
import type { NotificationPreferences, VoiceServiceStatus } from "../lib/notifications";
import { errorMessage, type DesktopSettings } from "../lib/settings";
import { cn } from "../lib/utils";
import { WidgetGallery } from "../widget/WidgetGallery";

/** Desktop on/off switches stored by the backend. */
export type SettingKey = {
  [K in keyof DesktopSettings]: DesktopSettings[K] extends boolean ? K : never;
}[keyof DesktopSettings];

export const SETTINGS_SECTIONS = [
  "general",
  "integrations",
  "notifications",
  "sound",
  "ai",
  "privacy",
  "widget",
  "appearance",
] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];

const SECTION_META: Record<
  SettingsSection,
  { label: string; icon: LucideIcon; description: string }
> = {
  general: {
    label: "General",
    icon: SlidersHorizontal,
    description: "Startup and application behaviour",
  },
  integrations: {
    label: "Integrations",
    icon: Plug,
    description:
      "Connect coding agents. Monarch adds to existing hook settings and never replaces them.",
  },
  notifications: {
    label: "Notifications",
    icon: Bell,
    description: "Which agent events reach you, and when",
  },
  sound: {
    label: "Sound & voice",
    icon: Volume2,
    description: "Alert sounds and spoken announcements",
  },
  ai: {
    label: "AI providers",
    icon: Sparkles,
    description: "Optional AI interpretations with your own API key",
  },
  privacy: {
    label: "Privacy & security",
    icon: ShieldCheck,
    description: "What is stored on this PC, what leaves it, and saved credentials",
  },
  widget: {
    label: "Floating widget",
    icon: PictureInPicture2,
    description: "The compact activity window on your desktop",
  },
  appearance: {
    label: "Appearance",
    icon: Palette,
    description: "Theme and display",
  },
};

export function isSettingsSection(value: string | undefined): value is SettingsSection {
  return (SETTINGS_SECTIONS as readonly string[]).includes(value ?? "");
}

const SWITCH_META: Record<SettingKey, { label: string; description: string }> = {
  launchOnStartup: {
    label: "Launch on Windows startup",
    description: "Start Monarch in the system tray when you sign in.",
  },
  notificationsEnabled: {
    label: "Desktop notifications",
    description: "Master switch for Windows notifications, sounds and voice from Monarch.",
  },
  widgetVisible: {
    label: "Show floating widget",
    description: "Show the compact activity widget on your desktop.",
  },
  widgetAlwaysOnTop: {
    label: "Keep widget on top",
    description: "Keep the widget above other windows.",
  },
  widgetExpanded: {
    label: "Expanded widget",
    description: "Show more detail in the widget.",
  },
};

interface SettingsScreenProps {
  desktop: SettingsState;
  onDesktopChange: (key: SettingKey, value: boolean) => void;
  onNotificationPreferencesChange: (preferences: NotificationPreferences) => void;
  onInsightPreferencesChange: (preferences: InsightPreferences) => void;
  insightsClient: InsightsClient | null;
  initialSection?: string;
}

export function SettingsScreen({
  desktop,
  onDesktopChange,
  onNotificationPreferencesChange,
  onInsightPreferencesChange,
  insightsClient,
  initialSection,
}: SettingsScreenProps) {
  const [section, setSection] = useState<SettingsSection>(
    isSettingsSection(initialSection) ? initialSection : "general",
  );
  const meta = SECTION_META[section];

  return (
    <>
      <PageHeader
        title="Settings"
        description="Changes save immediately. Closing the dashboard keeps Monarch running in the system tray."
      />
      <div className="grid items-start gap-6 lg:grid-cols-[220px_minmax(0,1fr)]">
        <SectionNav current={section} onSelect={setSection} />
        <AnimatePresence mode="wait" initial={false}>
          <motion.section
            key={section}
            aria-labelledby="settings-section-title"
            initial={{ opacity: 0, x: 6 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.14, ease: "easeOut" }}
            className="flex min-w-0 flex-col gap-4"
          >
            <div>
              <h2 id="settings-section-title" className="text-lg font-semibold tracking-tight">
                {meta.label}
              </h2>
              <p className="mt-0.5 text-sm text-muted">{meta.description}</p>
            </div>
            {desktop.status === "ready" && desktop.actionError && (
              <p
                role="alert"
                className="rounded-lg border border-error/25 bg-error/[0.06] px-3 py-2 text-sm text-error-ink"
              >
                {desktop.actionError}
              </p>
            )}
            <SectionBody
              section={section}
              desktop={desktop}
              onDesktopChange={onDesktopChange}
              onNotificationPreferencesChange={onNotificationPreferencesChange}
              onInsightPreferencesChange={onInsightPreferencesChange}
              insightsClient={insightsClient}
              onNavigate={setSection}
            />
          </motion.section>
        </AnimatePresence>
      </div>
    </>
  );
}

function SectionNav({
  current,
  onSelect,
}: {
  current: SettingsSection;
  onSelect: (section: SettingsSection) => void;
}) {
  return (
    <nav
      aria-label="Settings sections"
      className="-mx-1 overflow-x-auto px-1 lg:sticky lg:top-20 lg:mx-0 lg:overflow-visible lg:px-0"
    >
      <ul className="flex gap-1 lg:flex-col">
        {SETTINGS_SECTIONS.map((id) => {
          const { label, icon: Icon } = SECTION_META[id];
          const active = id === current;
          return (
            <li key={id} className="shrink-0">
              <button
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => onSelect(id)}
                className={cn(
                  "relative flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-sm whitespace-nowrap transition-colors",
                  active ? "text-fg" : "text-muted hover:bg-white/[0.04] hover:text-fg",
                )}
              >
                {active && (
                  <motion.span
                    layoutId="settings-nav-active"
                    aria-hidden="true"
                    transition={{ type: "spring", stiffness: 500, damping: 40 }}
                    className="absolute inset-0 rounded-lg border border-line-strong bg-white/[0.06]"
                  />
                )}
                <Icon
                  aria-hidden="true"
                  className={cn("relative size-4", active ? "text-accent-strong" : "text-subtle")}
                />
                <span className="relative">{label}</span>
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}

function SectionBody({
  section,
  desktop,
  onDesktopChange,
  onNotificationPreferencesChange,
  onInsightPreferencesChange,
  insightsClient,
  onNavigate,
}: Omit<SettingsScreenProps, "initialSection"> & {
  section: SettingsSection;
  onNavigate: (section: SettingsSection) => void;
}) {
  switch (section) {
    case "general":
      return (
        <>
          <SimpleCard title="Startup">
            <DesktopSwitches
              state={desktop}
              keys={["launchOnStartup"]}
              onChange={onDesktopChange}
            />
          </SimpleCard>
          <SimpleCard title="Application">
            <InfoList>
              <InfoRow label="Closing the dashboard">
                Monarch keeps running in the system tray and keeps monitoring. Use{" "}
                <span className="text-fg">Exit Monarch</span> in the tray menu to quit.
              </InfoRow>
              <InfoRow label="Quick navigation">
                <Kbd>Ctrl</Kbd> + <Kbd>K</Kbd> opens the command palette.
              </InfoRow>
              <InfoRow label="Screen shortcuts">
                <Kbd>Ctrl</Kbd> + <Kbd>1</Kbd>–<Kbd>9</Kbd> jump between screens in sidebar order.
              </InfoRow>
            </InfoList>
          </SimpleCard>
        </>
      );
    case "integrations":
      return (
        <>
          <IntegrationStatusCard />
          <ClaudeCodeConnectorCard />
          <AntigravityConnectorCard />
          <VsCodeCard />
        </>
      );
    case "notifications":
      return (
        <>
          <SimpleCard title="Desktop notifications">
            <DesktopSwitches
              state={desktop}
              keys={["notificationsEnabled"]}
              onChange={onDesktopChange}
            />
          </SimpleCard>
          <NotificationSettingsCard state={desktop} onChange={onNotificationPreferencesChange} />
        </>
      );
    case "sound":
      return <SoundVoiceSettingsCard state={desktop} onChange={onNotificationPreferencesChange} />;
    case "ai":
      return (
        <AiSettingsCard
          state={desktop}
          client={insightsClient}
          onChange={onInsightPreferencesChange}
        />
      );
    case "privacy":
      return (
        <>
          <LocalDataCard onNavigate={onNavigate} />
          <CredentialsCard insightsClient={insightsClient} />
          <StoredDataCard insightsClient={insightsClient} />
        </>
      );
    case "widget":
      return (
        <>
          <SimpleCard title="Behaviour">
            <DesktopSwitches
              state={desktop}
              keys={["widgetVisible", "widgetAlwaysOnTop"]}
              onChange={onDesktopChange}
            >
              {(settings) => (
                <SettingRow
                  label="Size"
                  description="Compact shows the current state; expanded adds sessions and recent events. You can also switch from the widget."
                >
                  {() => (
                    <Segmented
                      label="Widget size"
                      value={settings.widgetExpanded ? "expanded" : "compact"}
                      onChange={(value) => onDesktopChange("widgetExpanded", value === "expanded")}
                      options={[
                        { value: "compact", label: "Compact" },
                        { value: "expanded", label: "Expanded" },
                      ]}
                      className="shrink-0"
                    />
                  )}
                </SettingRow>
              )}
            </DesktopSwitches>
          </SimpleCard>
          <SimpleCard
            title="Preview"
            description="The widget switches state automatically as agents work"
          >
            <WidgetGallery />
          </SimpleCard>
        </>
      );
    case "appearance":
      return (
        <SimpleCard title="Display">
          <InfoList>
            <InfoRow label="Theme" badge={<Badge tone="accent">Dark</Badge>}>
              Monarch uses a dark theme designed for long sessions.
            </InfoRow>
            <InfoRow label="Light theme" badge={<Badge tone="neutral">Planned</Badge>}>
              Not available yet.
            </InfoRow>
            <InfoRow label="Motion">
              Follows the Windows <span className="text-fg">Animation effects</span> setting: when
              it is off, Monarch reduces motion.
            </InfoRow>
            <InfoRow label="Sidebar">
              Collapse or expand it from the sidebar; the choice is remembered on this PC.
            </InfoRow>
          </InfoList>
        </SimpleCard>
      );
  }
}

/* ── Building blocks ─────────────────────────────────────────────────────────── */

function SimpleCard({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>{title}</CardTitle>
          {description && <CardDescription>{description}</CardDescription>}
        </div>
      </CardHeader>
      <CardContent>{children}</CardContent>
    </Card>
  );
}

function InfoList({ children }: { children: ReactNode }) {
  return <dl className="-my-3 divide-y divide-line">{children}</dl>;
}

function InfoRow({
  label,
  badge,
  children,
}: {
  label: string;
  badge?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-1 py-3 sm:flex-row sm:items-baseline sm:gap-6">
      <dt className="flex w-44 shrink-0 items-center gap-2 text-sm font-medium">
        {label}
        {badge}
      </dt>
      <dd className="text-sm text-muted">{children}</dd>
    </div>
  );
}

/** Backend-backed switches; `children` adds rows that need the loaded settings. */
export function DesktopSwitches({
  state,
  keys,
  onChange,
  children,
}: {
  state: SettingsState;
  keys: readonly SettingKey[];
  onChange: SettingsScreenProps["onDesktopChange"];
  children?: (settings: DesktopSettings) => ReactNode;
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
        <p role="alert" className="text-sm text-error-ink">
          Could not load settings: {state.message}
        </p>
      );
    case "ready":
      return (
        <SettingList>
          {keys.map((key) => (
            <SettingRow
              key={key}
              label={SWITCH_META[key].label}
              description={SWITCH_META[key].description}
            >
              {(labelId) => (
                <Switch
                  aria-labelledby={labelId}
                  checked={state.settings[key]}
                  onCheckedChange={(value) => onChange(key, value)}
                />
              )}
            </SettingRow>
          ))}
          {children?.(state.settings)}
        </SettingList>
      );
  }
}

/* ── Integrations ────────────────────────────────────────────────────────────── */

function IntegrationStatusCard() {
  const { state } = useData();
  const agents = state.status === "ready" ? state.snapshot.agents : null;
  return (
    <SimpleCard title="Status" description="Connection as reported by the live event stream">
      <ul className="-my-3 divide-y divide-line">
        {AGENT_KINDS.map((agent) => {
          const connection = agents?.find((a) => a.agent === agent);
          return (
            <li key={agent} className="flex items-center gap-3 py-3">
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
    </SimpleCard>
  );
}

function VsCodeCard() {
  return (
    <SimpleCard
      title="VS Code"
      description="Installed separately as the Monarch Connector extension"
    >
      <InfoList>
        <InfoRow label="How it connects">
          The extension uses documented VS Code extension APIs and sends events only to Monarch on
          this computer (127.0.0.1), authenticated with Monarch’s local token.
        </InfoRow>
        <InfoRow label="What it reports">
          Window sessions, tasks, terminal commands (with shell integration), builds, tests and file
          saves (file name only). Each kind can be turned off in the extension’s settings.
        </InfoRow>
        <InfoRow label="GitHub Copilot" badge={<Badge tone="neutral">Opt-in</Badge>}>
          VS Code has no supported API for watching Copilot chats. The extension offers Copilot a
          status tool instead, which you turn on in the extension’s settings.
        </InfoRow>
      </InfoList>
    </SimpleCard>
  );
}

/* ── Privacy & security ──────────────────────────────────────────────────────── */

function LocalDataCard({ onNavigate }: { onNavigate: (section: SettingsSection) => void }) {
  return (
    <SimpleCard title="Local data">
      <InfoList>
        <InfoRow label="Stored on this PC">
          Sessions, events, notification history and settings are kept in a local SQLite database in
          your Windows profile (%APPDATA%\com.monarch.desktop).
        </InfoRow>
        <InfoRow label="Event service">
          Listens on 127.0.0.1 only. Agents must present a per-install token; requests from other
          hosts are rejected.
        </InfoRow>
        <InfoRow label="What leaves this PC">
          Nothing, unless you turn on AI interpretations or the ElevenLabs voice. AI requests carry
          redacted facts only: never source code, prompts, tool output or full file paths.{" "}
          <button
            type="button"
            onClick={() => onNavigate("ai")}
            className="text-accent-strong underline-offset-2 hover:underline"
          >
            Choose what is shared
          </button>
        </InfoRow>
      </InfoList>
    </SimpleCard>
  );
}

type Credential = {
  id: string;
  label: string;
  configured: boolean;
  remove: () => Promise<unknown>;
};

/** Saved API keys. Keys live in Windows Credential Manager and are never sent to this UI. */
function CredentialsCard({ insightsClient }: { insightsClient: InsightsClient | null }) {
  const { client: notificationClient } = useNotificationCenter();
  const [ai, setAi] = useState<AiStatus | null>(null);
  const [voice, setVoice] = useState<VoiceServiceStatus | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => {
    insightsClient
      ?.status()
      .then(setAi)
      .catch((e: unknown) => setError(errorMessage(e)));
    notificationClient
      ?.voiceStatus()
      .then(setVoice)
      .catch((e: unknown) => setError(errorMessage(e)));
  }, [insightsClient, notificationClient]);
  useEffect(() => refresh(), [refresh]);

  if (!insightsClient && !notificationClient) {
    return (
      <SimpleCard title="Saved credentials">
        <p className="text-sm text-muted">Credentials are managed in the Monarch desktop app.</p>
      </SimpleCard>
    );
  }

  const credentials: Credential[] = [];
  if (insightsClient && ai) {
    for (const provider of AI_PROVIDERS) {
      credentials.push({
        id: provider,
        label: `${PROVIDER_META[provider].label} API key`,
        configured: ai.providers.find((p) => p.provider === provider)?.keyConfigured ?? false,
        remove: () => insightsClient.removeKey(provider).then(setAi),
      });
    }
  }
  if (notificationClient && voice?.supported) {
    credentials.push({
      id: "elevenlabs",
      label: "ElevenLabs API key",
      configured: voice.keyConfigured,
      remove: () => notificationClient.removeElevenLabsKey().then(setVoice),
    });
  }

  const remove = (credential: Credential) => {
    setBusy(credential.id);
    setError(null);
    credential
      .remove()
      .catch((e: unknown) => setError(errorMessage(e)))
      .finally(() => setBusy(null));
  };

  return (
    <SimpleCard
      title="Saved credentials"
      description="Stored in Windows Credential Manager. Monarch never shows a saved key again."
    >
      {credentials.length ? (
        <ul aria-label="Saved credentials" className="-my-3 divide-y divide-line">
          {credentials.map((c) => (
            <li key={c.id} className="flex items-center gap-3 py-3">
              <span
                aria-hidden="true"
                className="grid size-8 place-items-center rounded-lg border border-line bg-white/[0.03] text-subtle"
              >
                <KeyRound className="size-4" />
              </span>
              <span className="min-w-0 flex-1 text-sm font-medium">{c.label}</span>
              {c.configured ? (
                <>
                  <Badge tone="success">
                    <Lock aria-hidden="true" /> Saved
                  </Badge>
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={busy !== null}
                    aria-label={`Remove ${c.label}`}
                    onClick={() => remove(c)}
                  >
                    Remove
                  </Button>
                </>
              ) : (
                <Badge tone="neutral">Not saved</Badge>
              )}
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-sm text-muted">Checking saved credentials…</p>
      )}
      {error && (
        <p role="alert" className="mt-3 text-xs text-error-ink">
          {error}
        </p>
      )}
    </SimpleCard>
  );
}

function StoredDataCard({ insightsClient }: { insightsClient: InsightsClient | null }) {
  const center = useNotificationCenter();
  const [message, setMessage] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [confirm, setConfirm] = useState(false);

  const clearCache = () => {
    setMessage(null);
    insightsClient
      ?.clearCache()
      .then((removed) =>
        setMessage({
          tone: "ok",
          text: removed
            ? `Removed ${removed} cached ${removed === 1 ? "summary" : "summaries"}.`
            : "There were no cached summaries.",
        }),
      )
      .catch((e: unknown) => setMessage({ tone: "error", text: errorMessage(e) }));
  };

  return (
    <SimpleCard title="Stored data" description="Remove data Monarch keeps on this PC">
      <ul className="-my-3 divide-y divide-line">
        <li className="flex flex-wrap items-center gap-3 py-3">
          <Database aria-hidden="true" className="size-4 text-subtle" />
          <div className="min-w-0 flex-1">
            <p className="text-sm font-medium">Cached AI summaries</p>
            <p className="text-xs text-muted">
              Identical requests are answered from this cache instead of calling the provider.
            </p>
          </div>
          <Button size="sm" variant="ghost" disabled={!insightsClient} onClick={clearCache}>
            Clear cache
          </Button>
        </li>
        <li className="flex flex-wrap items-center gap-3 py-3">
          <Bell aria-hidden="true" className="size-4 text-subtle" />
          <div className="min-w-0 flex-1">
            <p className="text-sm font-medium">Notification history</p>
            <p className="text-xs text-muted">
              {center.live
                ? `${center.items.length} ${center.items.length === 1 ? "notification" : "notifications"} stored.`
                : "Available in the Monarch desktop app."}
            </p>
          </div>
          <Button
            size="sm"
            variant="ghost"
            disabled={!center.clear || !center.items.length}
            onClick={() => setConfirm(true)}
          >
            <Trash2 aria-hidden="true" /> Clear history
          </Button>
        </li>
      </ul>
      {message && (
        <p
          role={message.tone === "error" ? "alert" : "status"}
          className={cn("mt-3 text-xs", message.tone === "error" ? "text-error-ink" : "text-muted")}
        >
          {message.text}
        </p>
      )}
      <Dialog open={confirm} onOpenChange={setConfirm}>
        <DialogContent
          title="Clear notification history?"
          description="This permanently deletes every notification stored on this PC. Your agents and their sessions are not affected."
        >
          <div className="mt-5 flex justify-end gap-2">
            <DialogClose asChild>
              <Button size="sm" variant="ghost">
                Cancel
              </Button>
            </DialogClose>
            <Button
              size="sm"
              variant="danger"
              onClick={() => {
                setConfirm(false);
                center.clear?.();
              }}
            >
              <Trash2 aria-hidden="true" /> Clear history
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </SimpleCard>
  );
}
