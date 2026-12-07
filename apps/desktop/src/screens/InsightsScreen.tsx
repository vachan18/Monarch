import {
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  Eye,
  Lightbulb,
  RefreshCw,
  Settings2,
  Sparkles,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import type { Navigate } from "../app/navigation";
import { PageHeader } from "../components/PageHeader";
import { EmptyState } from "../components/StateViews";
import { SummaryPanel } from "../components/SummaryPanel";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { Select } from "../components/ui/select";
import { Skeleton } from "../components/ui/skeleton";
import { useData } from "../data/DataProvider";
import { useInsightsClient } from "../data/InsightsContext";
import { AGENT_META } from "../domain/agents";
import { useAnalytics, type AnalyticsLoad } from "../hooks/useAnalytics";
import { useNow } from "../hooks/useNow";
import { formatDate, formatRelative, formatWeekday, startOfDay } from "../lib/format";
import { PROVIDER_META, type AiStatus, type InsightsClient } from "../lib/insights";
import { recommendations, type RecommendationTarget } from "../lib/recommendations";
import { errorMessage } from "../lib/settings";
import { cn } from "../lib/utils";

type Range = "7" | "30";

/** How far back the daily report can go (`MAX_DAYS_AGO` in the backend). */
export const MAX_DAYS_AGO = 90;

/** "Today", "Yesterday" or "Mon, Nov 30" for a report `daysAgo` days before `nowMs`. */
export function reportDayLabel(daysAgo: number, nowMs: number): string {
  if (daysAgo === 0) return "Today";
  if (daysAgo === 1) return "Yesterday";
  const today = new Date(startOfDay(nowMs));
  const day = new Date(today.getFullYear(), today.getMonth(), today.getDate() - daysAgo).getTime();
  return `${formatWeekday(day)}, ${formatDate(day)}`;
}

/**
 * AI Insights answers "what does the activity mean?": summaries built from observed facts, an
 * optional AI interpretation the user asks for, and rule-based suggestions that cite their
 * basis. Counts and charts live on Analytics.
 */
export function InsightsScreen({ navigate }: { navigate: Navigate }) {
  const client = useInsightsClient();
  if (!client) {
    return (
      <>
        <PageHeader title="AI Insights" description="What your recorded agent activity means" />
        <Card>
          <EmptyState
            icon={Sparkles}
            title="Available in the desktop app"
            description="Insights are built from the activity Monarch records on this computer."
          />
        </Card>
      </>
    );
  }
  return <LiveInsights client={client} navigate={navigate} />;
}

function LiveInsights({ client, navigate }: { client: InsightsClient; navigate: Navigate }) {
  const [range, setRange] = useState<Range>("7");
  const days = Number(range);
  const analytics = useAnalytics(client, days);
  const nowMs = useNow();
  const openSettings = useCallback(
    () => navigate("settings", { settingsSection: "ai" }),
    [navigate],
  );

  return (
    <>
      <PageHeader
        title="AI Insights"
        description="What your agents’ activity means. Facts come first, AI interpretations only when you ask, and every suggestion shows what it is based on."
        actions={
          <Segmented
            label="Period"
            value={range}
            onChange={setRange}
            options={[
              { value: "7", label: "7 days" },
              { value: "30", label: "30 days" },
            ]}
          />
        }
      />

      <ProviderStatusCard client={client} onOpenSettings={openSettings} />
      <KindLegend />

      <div className="grid items-start gap-4 xl:grid-cols-2">
        <DailyReportCard client={client} nowMs={nowMs} onOpenSettings={openSettings} />
        <ImportantEventsCard client={client} days={days} onOpenSettings={openSettings} />
      </div>

      <div className="grid items-start gap-4 xl:grid-cols-2">
        <SessionSummaryCard client={client} nowMs={nowMs} onOpenSettings={openSettings} />
        <ProjectSummaryCard
          client={client}
          days={days}
          analytics={analytics.state}
          onRetry={analytics.retry}
          onOpenSettings={openSettings}
        />
      </div>

      <RecommendationsCard
        analytics={analytics.state}
        onRetry={analytics.retry}
        navigate={navigate}
      />
    </>
  );
}

/* ── Provider status ─────────────────────────────────────────────────────────── */

type StatusLoad =
  { status: "loading" } | { status: "error"; message: string } | { status: "ready"; ai: AiStatus };

function ProviderStatusCard({
  client,
  onOpenSettings,
}: {
  client: InsightsClient;
  onOpenSettings: () => void;
}) {
  const [state, setState] = useState<StatusLoad>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let disposed = false;
    client
      .status()
      .then((ai) => !disposed && setState({ status: "ready", ai }))
      .catch(
        (error: unknown) =>
          !disposed && setState({ status: "error", message: errorMessage(error) }),
      );
    return () => {
      disposed = true;
    };
  }, [client, attempt]);

  let body: ReactNode;
  if (state.status === "loading") {
    body = <Skeleton className="h-9 w-full max-w-md" />;
  } else if (state.status === "error") {
    body = (
      <StatusLine
        tone="error"
        title="Couldn’t read the AI provider status"
        detail={state.message}
        action={
          <Button size="sm" variant="ghost" onClick={() => setAttempt((n) => n + 1)}>
            <RefreshCw aria-hidden="true" /> Retry
          </Button>
        }
      />
    );
  } else {
    const ai = state.ai;
    const provider = PROVIDER_META[ai.provider].label;
    const keyConfigured = ai.providers.find((p) => p.provider === ai.provider)?.keyConfigured;
    const [tone, title, detail]: [Tone, string, string] = !ai.enabled
      ? [
          "neutral",
          "AI interpretations are off",
          "Observed facts and suggestions still work. Turn AI on in Settings to add interpretations.",
        ]
      : !keyConfigured
        ? [
            "warning",
            `No ${provider} API key`,
            "Add a key in Settings to generate interpretations.",
          ]
        : ai.ready
          ? ["success", `Ready · ${provider}`, `Model ${ai.model}`]
          : ["warning", `${provider} is not ready`, "Check the provider settings."];
    body = (
      <>
        <StatusLine tone={tone} title={title} detail={detail} />
        {ai.enabled && (
          <UsageMeter
            used={ai.requestsToday}
            limit={ai.requestsPerDay}
            perMinute={ai.requestsPerMinute}
          />
        )}
        {ai.lastError && (
          <p
            role="alert"
            className="flex w-full items-start gap-2 rounded-lg border border-warning/25 bg-warning/[0.06] px-3 py-2 text-xs text-warning-ink"
          >
            <CircleAlert aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
            Last AI request failed: {ai.lastError}
          </p>
        )}
      </>
    );
  }

  return (
    <Card aria-label="AI provider status" role="region" className="px-5 py-4">
      <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
        {body}
        <Button size="sm" variant="ghost" className="ml-auto" onClick={onOpenSettings}>
          <Settings2 aria-hidden="true" /> AI settings
        </Button>
      </div>
    </Card>
  );
}

type Tone = "success" | "warning" | "error" | "neutral";

const TONE_DOT: Record<Tone, string> = {
  success: "bg-success shadow-[0_0_0_4px_rgb(16_185_129/0.15)]",
  warning: "bg-warning shadow-[0_0_0_4px_rgb(245_158_11/0.15)]",
  error: "bg-error shadow-[0_0_0_4px_rgb(229_72_77/0.15)]",
  neutral: "bg-subtle shadow-[0_0_0_4px_rgb(103_114_143/0.15)]",
};

function StatusLine({
  tone,
  title,
  detail,
  action,
}: {
  tone: Tone;
  title: string;
  detail: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex min-w-0 items-center gap-3">
      <span aria-hidden="true" className={cn("size-2 shrink-0 rounded-full", TONE_DOT[tone])} />
      <div className="min-w-0">
        <p className="text-sm font-medium text-fg">{title}</p>
        <p className="truncate text-xs text-muted">{detail}</p>
      </div>
      {action}
    </div>
  );
}

function UsageMeter({
  used,
  limit,
  perMinute,
}: {
  used: number;
  limit: number;
  perMinute: number;
}) {
  const ratio = limit > 0 ? Math.min(1, used / limit) : 0;
  return (
    <div className="flex w-48 flex-col gap-1.5">
      <div className="flex justify-between text-xs text-muted">
        <span>Requests today</span>
        <span className="text-fg tabular">
          {used} / {limit}
        </span>
      </div>
      <div
        role="meter"
        aria-label="AI requests used today"
        aria-valuemin={0}
        aria-valuemax={limit}
        aria-valuenow={used}
        className="h-1 overflow-hidden rounded-full bg-white/[0.06]"
      >
        <span
          className={cn("block h-full rounded-full", ratio >= 0.9 ? "bg-warning" : "bg-accent")}
          style={{ width: `${ratio * 100}%` }}
        />
      </div>
      <span className="text-[11px] text-subtle">Up to {perMinute} per minute</span>
    </div>
  );
}

/* ── Legend: facts vs interpretation vs suggestions ──────────────────────────── */

const KINDS: { icon: LucideIcon; label: string; text: string; className: string }[] = [
  {
    icon: Eye,
    label: "Observed",
    text: "Counted from recorded events. Authoritative.",
    className: "text-muted",
  },
  {
    icon: Sparkles,
    label: "AI interpretation",
    text: "Generated on request from the observed facts. May be wrong.",
    className: "text-accent-strong",
  },
  {
    icon: Lightbulb,
    label: "Suggestion",
    text: "Rule-based next step, with the counts it is based on.",
    className: "text-warning-ink",
  },
];

function KindLegend() {
  return (
    <ul
      aria-label="How to read insights"
      className="grid gap-x-6 gap-y-2 text-xs text-muted sm:grid-cols-3"
    >
      {KINDS.map(({ icon: Icon, label, text, className }) => (
        <li key={label} className="flex items-start gap-2">
          <Icon aria-hidden="true" className={cn("mt-0.5 size-3.5 shrink-0", className)} />
          <span>
            <span className={cn("font-medium", className)}>{label}.</span> {text}
          </span>
        </li>
      ))}
    </ul>
  );
}

/* ── Summaries ───────────────────────────────────────────────────────────────── */

function DailyReportCard({
  client,
  nowMs,
  onOpenSettings,
}: {
  client: InsightsClient;
  nowMs: number;
  onOpenSettings: () => void;
}) {
  const [daysAgo, setDaysAgo] = useState(0);
  const label = reportDayLabel(daysAgo, nowMs);
  return (
    <Card>
      <CardHeader className="flex-wrap">
        <div>
          <CardTitle>Daily development summary</CardTitle>
          <CardDescription>What the agents did, completed and failed on one day</CardDescription>
        </div>
        <div role="group" aria-label="Report day" className="flex items-center gap-1">
          <Button
            size="icon-sm"
            variant="ghost"
            aria-label="Previous day"
            disabled={daysAgo >= MAX_DAYS_AGO}
            onClick={() => setDaysAgo((d) => Math.min(MAX_DAYS_AGO, d + 1))}
          >
            <ChevronLeft aria-hidden="true" />
          </Button>
          <span aria-live="polite" className="min-w-28 text-center text-xs font-medium text-fg">
            {label}
          </span>
          <Button
            size="icon-sm"
            variant="ghost"
            aria-label="Next day"
            disabled={daysAgo === 0}
            onClick={() => setDaysAgo((d) => Math.max(0, d - 1))}
          >
            <ChevronRight aria-hidden="true" />
          </Button>
          {daysAgo > 1 && (
            <Button size="sm" variant="ghost" onClick={() => setDaysAgo(0)}>
              Today
            </Button>
          )}
        </div>
      </CardHeader>
      <CardContent>
        <SummaryPanel
          client={client}
          scope={{ kind: "daily", daysAgo }}
          onOpenSettings={onOpenSettings}
        />
      </CardContent>
    </Card>
  );
}

function ImportantEventsCard({
  client,
  days,
  onOpenSettings,
}: {
  client: InsightsClient;
  days: number;
  onOpenSettings: () => void;
}) {
  const [view, setView] = useState<"errors" | "recent">("errors");
  return (
    <Card>
      <CardHeader className="flex-wrap">
        <div>
          <CardTitle>Important events</CardTitle>
          <CardDescription>
            {view === "errors"
              ? `Agent errors and failed steps, builds and tests, last ${days} days`
              : "Everything recorded in the last 4 hours"}
          </CardDescription>
        </div>
        <Segmented
          label="Important events"
          value={view}
          onChange={setView}
          options={[
            { value: "errors", label: "Failures" },
            { value: "recent", label: "Last 4 hours" },
          ]}
        />
      </CardHeader>
      <CardContent>
        <SummaryPanel
          client={client}
          scope={view === "errors" ? { kind: "errors", days } : { kind: "recent", hours: 4 }}
          onOpenSettings={onOpenSettings}
        />
      </CardContent>
    </Card>
  );
}

function SessionSummaryCard({
  client,
  nowMs,
  onOpenSettings,
}: {
  client: InsightsClient;
  nowMs: number;
  onOpenSettings: () => void;
}) {
  const { state } = useData();
  const sessions =
    state.status === "ready"
      ? [...state.snapshot.sessions]
          .filter((s) => s.sourceId)
          .sort((a, b) => b.lastActivityMs - a.lastActivityMs)
          .slice(0, 25)
      : [];
  const [selected, setSelected] = useState<string | null>(null);
  const session = sessions.find((s) => s.id === selected) ?? sessions[0];

  return (
    <Card>
      <CardHeader className="flex-wrap">
        <div>
          <CardTitle>Session summary</CardTitle>
          <CardDescription>One session from its first to its latest event</CardDescription>
        </div>
        {sessions.length > 0 && (
          <Select
            aria-label="Session"
            value={session?.id ?? ""}
            onChange={(e) => setSelected(e.target.value)}
            className="w-64"
          >
            {sessions.map((s) => (
              <option key={s.id} value={s.id}>
                {AGENT_META[s.agent].short} · {s.title} · {formatRelative(s.lastActivityMs, nowMs)}
              </option>
            ))}
          </Select>
        )}
      </CardHeader>
      <CardContent>
        {session?.sourceId ? (
          <SummaryPanel
            client={client}
            scope={{ kind: "session", agent: session.agent, sessionId: session.sourceId }}
            onOpenSettings={onOpenSettings}
          />
        ) : (
          <EmptyState
            title={state.status === "loading" ? "Loading sessions…" : "No sessions to summarize"}
            description="Sessions appear here once an agent reports activity to the live event stream."
            className="py-8"
          />
        )}
      </CardContent>
    </Card>
  );
}

function ProjectSummaryCard({
  client,
  days,
  analytics,
  onRetry,
  onOpenSettings,
}: {
  client: InsightsClient;
  days: number;
  analytics: AnalyticsLoad;
  onRetry: () => void;
  onOpenSettings: () => void;
}) {
  const projects =
    analytics.status === "ready"
      ? analytics.analytics.projects.flatMap((p) =>
          p.projectId === null ? [] : [{ id: p.projectId, name: p.name }],
        )
      : [];
  const [selected, setSelected] = useState<number | null>(null);
  const project = projects.find((p) => p.id === selected) ?? projects[0];

  return (
    <Card>
      <CardHeader className="flex-wrap">
        <div>
          <CardTitle>Project summary</CardTitle>
          <CardDescription>One project over the last {days} days</CardDescription>
        </div>
        {projects.length > 0 && (
          <Select
            aria-label="Project"
            value={project ? String(project.id) : ""}
            onChange={(e) => setSelected(Number(e.target.value))}
            className="w-56"
          >
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </Select>
        )}
      </CardHeader>
      <CardContent>
        {analytics.status === "loading" ? (
          <p className="text-sm text-muted">Reading recorded projects…</p>
        ) : analytics.status === "error" ? (
          <InlineError message={analytics.message} onRetry={onRetry} />
        ) : project ? (
          <SummaryPanel
            client={client}
            scope={{ kind: "project", projectId: project.id, days }}
            onOpenSettings={onOpenSettings}
          />
        ) : (
          <EmptyState
            title="No project activity in this period"
            description="Projects appear once an agent works inside a recognized workspace."
            className="py-8"
          />
        )}
      </CardContent>
    </Card>
  );
}

/* ── Suggestions ─────────────────────────────────────────────────────────────── */

const TARGET_LABEL: Record<RecommendationTarget, string> = {
  timeline: "Open activity",
  sessions: "Open sessions",
  analytics: "Open analytics",
};

function RecommendationsCard({
  analytics,
  onRetry,
  navigate,
}: {
  analytics: AnalyticsLoad;
  onRetry: () => void;
  navigate: Navigate;
}) {
  const list = analytics.status === "ready" ? recommendations(analytics.analytics) : [];
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle className="flex items-center gap-2">
            <Lightbulb aria-hidden="true" className="size-4 text-warning-ink" />
            Suggestions
          </CardTitle>
          <CardDescription>
            Rule-based next steps from the recorded counts. Not generated by AI.
          </CardDescription>
        </div>
        <Badge tone="neutral">Rule-based</Badge>
      </CardHeader>
      <CardContent>
        {analytics.status === "loading" ? (
          <p className="text-sm text-muted">Reading recorded counts…</p>
        ) : analytics.status === "error" ? (
          <InlineError message={analytics.message} onRetry={onRetry} />
        ) : list.length ? (
          <ul aria-label="Suggestions" className="divide-y divide-line">
            {list.map((r) => (
              <li
                key={r.id}
                className="flex flex-wrap items-center gap-3 py-3 first:pt-0 last:pb-0"
              >
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-medium text-fg">{r.title}</p>
                  <p className="mt-0.5 flex items-start gap-1.5 text-xs text-muted">
                    <Eye aria-hidden="true" className="mt-0.5 size-3 shrink-0 text-subtle" />
                    <span>
                      <span className="text-subtle">Based on: </span>
                      {r.basis}
                    </span>
                  </p>
                </div>
                {r.target && (
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => navigate(r.target as RecommendationTarget)}
                  >
                    {TARGET_LABEL[r.target]}
                  </Button>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-sm text-muted">
            Nothing stands out in the recorded counts for this period.
          </p>
        )}
      </CardContent>
    </Card>
  );
}

function InlineError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div role="alert" className="flex flex-wrap items-center gap-3 text-sm text-error-ink">
      <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
      <span className="min-w-0 flex-1">{message}</span>
      <Button size="sm" variant="ghost" onClick={onRetry}>
        <RefreshCw aria-hidden="true" /> Retry
      </Button>
    </div>
  );
}
