import { AGENT_KINDS } from "@monarch/event-schema";
import {
  Activity,
  ChartColumn,
  CheckCircle2,
  CircleX,
  Hand,
  Layers,
  Radio,
  Wrench,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { BarList } from "../components/charts/BarList";
import { ColumnChart, type ColumnPoint, type ColumnSeries } from "../components/charts/ColumnChart";
import { StackedBarChart } from "../components/charts/StackedBarChart";
import { PageHeader } from "../components/PageHeader";
import { EmptyState, ErrorState } from "../components/StateViews";
import { StatCard } from "../components/StatCard";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { Skeleton } from "../components/ui/skeleton";
import { useInsightsClient } from "../data/InsightsContext";
import { AGENT_META } from "../domain/agents";
import { sessionDurationStats, share } from "../domain/analytics";
import { toolUsage } from "../domain/selectors";
import type { AgentKind } from "../domain/types";
import { useAnalytics } from "../hooks/useAnalytics";
import {
  formatDate,
  formatDay,
  formatDuration,
  formatWeekday,
  isoDayToMs,
  startOfDay,
} from "../lib/format";
import { formatRate, type Analytics, type InsightsClient } from "../lib/insights";
import { cn } from "../lib/utils";

type Range = "7" | "14" | "30" | "90";
type Metric = "events" | "sessions" | "outcomes";

const DAY_MS = 86_400_000;
/** Days of per-day session time the live event stream keeps (see `ACTIVITY_DAYS`). */
const LIVE_DAYS = 14;

const RANGE_OPTIONS = [
  { value: "7", label: "7d" },
  { value: "14", label: "14d" },
  { value: "30", label: "30d" },
  { value: "90", label: "90d" },
] as const satisfies readonly { value: Range; label: string }[];

const METRIC_SERIES: Record<Metric, ColumnSeries[]> = {
  events: [{ key: "events", label: "Events", className: "bg-accent" }],
  sessions: [{ key: "sessions", label: "Sessions", className: "bg-cyan/80" }],
  outcomes: [
    { key: "completed", label: "Tasks completed", className: "bg-success/80" },
    { key: "failures", label: "Failures", className: "bg-error/75" },
  ],
};

/**
 * Analytics answers "what happened?": counts measured from recorded events, never estimated.
 * Interpretation lives on AI Insights.
 */
export function AnalyticsScreen({ snapshot, nowMs }: ScreenProps) {
  const client = useInsightsClient();
  const [range, setRange] = useState<Range>("7");
  const days = Number(range);

  return (
    <>
      <PageHeader
        title="Analytics"
        description="What happened across your coding agents, counted from recorded events. Nothing here is estimated."
        actions={
          <Segmented label="Date range" value={range} onChange={setRange} options={RANGE_OPTIONS} />
        }
      />

      {client ? (
        <RecordedAnalytics client={client} days={days} />
      ) : (
        <Card>
          <EmptyState
            icon={ChartColumn}
            title="Recorded history is available in the desktop app"
            description="Event, task, project and outcome history is read from the local Monarch database. The live stream sections below still work."
          />
        </Card>
      )}

      <LiveStreamAnalytics snapshot={snapshot} nowMs={nowMs} days={days} />
    </>
  );
}

function SectionLabel({
  icon: Icon,
  children,
  hint,
}: {
  icon: typeof Radio;
  children: ReactNode;
  hint: string;
}) {
  return (
    <div className="-mb-2 flex flex-wrap items-baseline gap-x-3 gap-y-1">
      <h2 className="text-eyebrow inline-flex items-center gap-1.5">
        <Icon aria-hidden="true" className="size-3.5" />
        {children}
      </h2>
      <p className="text-xs text-subtle">{hint}</p>
    </div>
  );
}

/* ── Recorded history (SQLite, via the intelligence backend) ─────────────────── */

function RecordedAnalytics({ client, days }: { client: InsightsClient; days: number }) {
  const { state, retry } = useAnalytics(client, days);
  return (
    <>
      <SectionLabel icon={ChartColumn} hint="Stored on this PC; covers every recorded session.">
        Recorded history
      </SectionLabel>
      {state.status === "loading" ? (
        <AnalyticsSkeleton />
      ) : state.status === "error" ? (
        <Card>
          <ErrorState message={state.message} onRetry={retry} />
        </Card>
      ) : state.analytics.totals.events === 0 ? (
        <Card>
          <EmptyState
            icon={ChartColumn}
            title="No recorded activity in this period"
            description={`Nothing was recorded in the last ${days} days. Try a longer range, or check back after your agents have worked.`}
          />
        </Card>
      ) : (
        <RecordedBody analytics={state.analytics} />
      )}
    </>
  );
}

function AnalyticsSkeleton() {
  return (
    <div role="status" aria-label="Loading analytics" className="flex flex-col gap-4">
      <div className="grid grid-cols-2 gap-4 md:grid-cols-3 xl:grid-cols-6">
        {Array.from({ length: 6 }, (_, i) => (
          <Skeleton key={i} className="h-[104px] rounded-[var(--radius-card)]" />
        ))}
      </div>
      <Skeleton className="h-72 rounded-[var(--radius-card)]" />
    </div>
  );
}

function RecordedBody({ analytics: a }: { analytics: Analytics }) {
  const t = a.totals;
  const known = t.stepsSucceeded + t.stepsFailed;
  return (
    <>
      <section
        aria-label="Summary"
        className="grid grid-cols-2 gap-4 md:grid-cols-3 xl:grid-cols-6"
      >
        <StatCard
          label="Events"
          value={t.events.toLocaleString()}
          icon={Activity}
          hint={`Last ${a.days} days`}
        />
        <StatCard
          label="Sessions"
          value={a.sessions}
          icon={Layers}
          hint={a.activeSessions ? `${a.activeSessions} active now` : "With activity in range"}
        />
        <StatCard
          label="Tasks completed"
          value={t.tasksCompleted}
          icon={CheckCircle2}
          tone={t.tasksCompleted ? "success" : "default"}
          hint="Reported finished by agents"
        />
        <StatCard
          label="Failed tasks"
          value={t.tasksFailed}
          icon={CircleX}
          tone={t.tasksFailed ? "warning" : "default"}
          hint="Agent stopped with an error"
        />
        <StatCard
          label="Step success"
          value={formatRate(a.stepSuccessRate)}
          icon={Wrench}
          hint={known ? `${known} steps with a known outcome` : "No step outcomes reported"}
        />
        <StatCard
          label="Approvals asked"
          value={t.permissionRequests}
          icon={Hand}
          hint="Permission or input requests"
        />
      </section>

      <DailyActivityCard analytics={a} />

      <div className="grid items-start gap-4 xl:grid-cols-[1.25fr_1fr]">
        <AgentActivityCard analytics={a} />
        <OutcomesCard analytics={a} />
      </div>

      <ProjectsCard analytics={a} />
      <HistoryCard analytics={a} />
    </>
  );
}

function dayPoints(analytics: Analytics, metric: Metric): ColumnPoint[] {
  const short = analytics.daily.length <= 14;
  return analytics.daily.map((d) => {
    const ms = isoDayToMs(d.day);
    const valid = !Number.isNaN(ms);
    return {
      key: d.day,
      short: valid ? (short ? formatWeekday(ms).slice(0, 2) : formatDate(ms)) : d.day,
      label: formatDay(d.day),
      values:
        metric === "events"
          ? [d.events]
          : metric === "sessions"
            ? [d.sessions]
            : [d.tasksCompleted, d.failures],
    };
  });
}

function DailyActivityCard({ analytics }: { analytics: Analytics }) {
  const [metric, setMetric] = useState<Metric>("events");
  return (
    <Card>
      <CardHeader className="flex-wrap">
        <div>
          <CardTitle>Daily activity</CardTitle>
          <CardDescription>
            {formatDay(analytics.firstDay)} – {formatDay(analytics.lastDay)}
          </CardDescription>
        </div>
        <Segmented
          label="Daily metric"
          value={metric}
          onChange={setMetric}
          options={[
            { value: "events", label: "Events" },
            { value: "sessions", label: "Sessions" },
            { value: "outcomes", label: "Outcomes" },
          ]}
        />
      </CardHeader>
      <CardContent>
        <ColumnChart
          label={`${METRIC_SERIES[metric].map((s) => s.label).join(" and ")} per day, last ${analytics.days} days`}
          points={dayPoints(analytics, metric)}
          series={METRIC_SERIES[metric]}
          height={220}
        />
      </CardContent>
    </Card>
  );
}

/** One horizontal bar split by agent share, with a legend that carries the numbers. */
function ShareBar({
  label,
  values,
  format = (v) => v.toLocaleString(),
}: {
  label: string;
  values: Record<AgentKind, number>;
  format?: (value: number) => string;
}) {
  const total = AGENT_KINDS.reduce((sum, agent) => sum + values[agent], 0);
  return (
    <div className="flex flex-col gap-2">
      <div
        role="img"
        aria-label={`${label}: ${AGENT_KINDS.map((agent) => `${AGENT_META[agent].label} ${format(values[agent])}`).join(", ")}`}
        className="flex h-2.5 gap-0.5 overflow-hidden rounded-full bg-white/[0.04]"
      >
        {AGENT_KINDS.map((agent) =>
          values[agent] > 0 ? (
            <span
              key={agent}
              className={cn(
                "h-full transition-[width] duration-500 ease-snappy",
                AGENT_META[agent].dot,
              )}
              style={{ width: `${share(values[agent], total)}%` }}
            />
          ) : null,
        )}
      </div>
      <ul aria-hidden="true" className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted">
        {AGENT_KINDS.map((agent) => (
          <li key={agent} className="inline-flex items-center gap-1.5">
            <span className={cn("size-2 rounded-[2px]", AGENT_META[agent].dot)} />
            {AGENT_META[agent].short}
            <span className="text-fg tabular">{format(values[agent])}</span>
            <span className="text-subtle tabular">{Math.round(share(values[agent], total))}%</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function AgentActivityCard({ analytics }: { analytics: Analytics }) {
  const byAgent = (pick: (a: Analytics["agents"][number]) => number) =>
    Object.fromEntries(
      AGENT_KINDS.map((agent) => {
        const stats = analytics.agents.find((a) => a.agent === agent);
        return [agent, stats ? pick(stats) : 0];
      }),
    ) as Record<AgentKind, number>;
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>Agent activity</CardTitle>
          <CardDescription>Session distribution and per-agent counts</CardDescription>
        </div>
      </CardHeader>
      <CardContent className="flex flex-col gap-5">
        <ShareBar label="Sessions by agent" values={byAgent((a) => a.sessions)} />
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <caption className="sr-only">Activity per agent, last {analytics.days} days</caption>
            <thead className="text-xs text-subtle">
              <tr>
                <th scope="col" className="pb-2 pr-4 font-medium">
                  Agent
                </th>
                <NumHead>Sessions</NumHead>
                <NumHead>Events</NumHead>
                <NumHead>Tasks done</NumHead>
                <NumHead>Failed</NumHead>
                <NumHead>Step success</NumHead>
                <NumHead>Approvals</NumHead>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {analytics.agents.map((a) => (
                <tr key={a.agent}>
                  <th scope="row" className="py-2.5 pr-4 font-normal">
                    <span className="inline-flex items-center gap-2">
                      <AgentIcon agent={a.agent} size="sm" />
                      {AGENT_META[a.agent].label}
                    </span>
                  </th>
                  <Num>{a.sessions}</Num>
                  <Num>{a.events.toLocaleString()}</Num>
                  <Num>{a.tasksCompleted}</Num>
                  <Num tone={a.tasksFailed ? "error" : undefined}>{a.tasksFailed}</Num>
                  <Num>{formatRate(a.stepSuccessRate)}</Num>
                  <Num>{a.permissionRequests}</Num>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </CardContent>
    </Card>
  );
}

function OutcomeRow({
  label,
  ok,
  failed,
  okLabel,
  failedLabel,
  note,
}: {
  label: string;
  ok: number;
  failed: number;
  okLabel: string;
  failedLabel: string;
  note?: string;
}) {
  const total = ok + failed;
  return (
    <li className="flex flex-col gap-1.5">
      <div className="flex items-baseline justify-between gap-3 text-sm">
        <span className="font-medium text-fg">{label}</span>
        <span className="text-xs text-muted tabular">
          {total ? (
            <>
              <span className="text-success-ink">{ok}</span> {okLabel} ·{" "}
              <span className={failed ? "text-error-ink" : undefined}>{failed}</span> {failedLabel}
            </>
          ) : (
            "None reported"
          )}
        </span>
      </div>
      <div
        role="img"
        aria-label={`${label}: ${ok} ${okLabel}, ${failed} ${failedLabel}`}
        className="flex h-1.5 gap-0.5 overflow-hidden rounded-full bg-white/[0.04]"
      >
        {ok > 0 && <span className="bg-success/80" style={{ width: `${share(ok, total)}%` }} />}
        {failed > 0 && (
          <span className="bg-error/75" style={{ width: `${share(failed, total)}%` }} />
        )}
      </div>
      {note && <p className="text-[11px] text-subtle">{note}</p>}
    </li>
  );
}

function OutcomesCard({ analytics }: { analytics: Analytics }) {
  const t = analytics.totals;
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>Outcomes</CardTitle>
          <CardDescription>Only outcomes the agents reported are counted</CardDescription>
        </div>
      </CardHeader>
      <CardContent>
        <ul className="flex flex-col gap-4">
          <OutcomeRow
            label="Tasks"
            ok={t.tasksCompleted}
            failed={t.tasksFailed}
            okLabel="completed"
            failedLabel="failed"
          />
          <OutcomeRow
            label="Agent steps"
            ok={t.stepsSucceeded}
            failed={t.stepsFailed}
            okLabel="succeeded"
            failedLabel="failed"
            note={t.stepsUnknown ? `${t.stepsUnknown} more without a reported outcome` : undefined}
          />
          <OutcomeRow
            label="Builds"
            ok={t.buildsPassed}
            failed={t.buildsFailed}
            okLabel="passed"
            failedLabel="failed"
          />
          <OutcomeRow
            label="Test runs"
            ok={t.testsPassed}
            failed={t.testsFailed}
            okLabel="passed"
            failedLabel="failed"
          />
        </ul>
      </CardContent>
    </Card>
  );
}

function ProjectsCard({ analytics }: { analytics: Analytics }) {
  const projects = [...analytics.projects].sort((a, b) => b.events - a.events);
  const max = Math.max(1, ...projects.map((p) => p.events));
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>Project activity</CardTitle>
          <CardDescription>
            Projects ranked by recorded events, last {analytics.days} days
          </CardDescription>
        </div>
      </CardHeader>
      <CardContent className="overflow-x-auto">
        {projects.length ? (
          <table className="w-full text-left text-sm">
            <caption className="sr-only">Activity per project</caption>
            <thead className="text-xs text-subtle">
              <tr>
                <th scope="col" className="pb-2 pr-4 font-medium">
                  Project
                </th>
                <th scope="col" className="w-[38%] pb-2 pr-4 font-medium">
                  Events
                </th>
                <NumHead>Sessions</NumHead>
                <NumHead>Tasks done</NumHead>
                <NumHead>Failures</NumHead>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {projects.map((p) => (
                <tr key={p.projectId ?? "none"}>
                  <th
                    scope="row"
                    className={cn("py-2.5 pr-4 font-normal", p.projectId === null && "text-muted")}
                  >
                    {p.name}
                  </th>
                  <td className="py-2.5 pr-4">
                    <span className="flex items-center gap-3">
                      <span className="relative h-1.5 flex-1 overflow-hidden rounded-full bg-white/[0.04]">
                        <span
                          className="absolute inset-y-0 left-0 rounded-full bg-accent transition-[width] duration-500 ease-snappy"
                          style={{ width: `${(p.events / max) * 100}%` }}
                        />
                      </span>
                      <span className="w-12 text-right text-xs tabular">
                        {p.events.toLocaleString()}
                      </span>
                    </span>
                  </td>
                  <Num>{p.sessions}</Num>
                  <Num>{p.tasksCompleted}</Num>
                  <Num tone={p.failures ? "error" : undefined}>{p.failures}</Num>
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <EmptyState title="No project activity in this period" className="py-8" />
        )}
      </CardContent>
    </Card>
  );
}

function HistoryCard({ analytics }: { analytics: Analytics }) {
  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle>Historical activity</CardTitle>
          <CardDescription>Totals per week, most recent first</CardDescription>
        </div>
      </CardHeader>
      <CardContent className="overflow-x-auto">
        <table className="w-full text-left text-sm">
          <caption className="sr-only">Weekly totals</caption>
          <thead className="text-xs text-subtle">
            <tr>
              <th scope="col" className="pb-2 pr-4 font-medium">
                Week
              </th>
              <NumHead>Events</NumHead>
              <NumHead>Tasks done</NumHead>
              <NumHead>Failed tasks</NumHead>
              <NumHead>Failures</NumHead>
            </tr>
          </thead>
          <tbody className="divide-y divide-line">
            {[...analytics.weekly].reverse().map((w) => (
              <tr key={w.firstDay}>
                <th scope="row" className="py-2.5 pr-4 font-normal text-muted">
                  {formatDay(w.firstDay)} – {formatDay(w.lastDay)}
                </th>
                <Num>{w.events.toLocaleString()}</Num>
                <Num>{w.tasksCompleted}</Num>
                <Num tone={w.tasksFailed ? "error" : undefined}>{w.tasksFailed}</Num>
                <Num>{w.failures}</Num>
              </tr>
            ))}
          </tbody>
        </table>
      </CardContent>
    </Card>
  );
}

function Num({ children, tone }: { children: ReactNode; tone?: "error" }) {
  return (
    <td
      className={cn(
        "py-2.5 pr-4 text-right tabular last:pr-0",
        tone === "error" && "text-error-ink",
      )}
    >
      {children}
    </td>
  );
}

function NumHead({ children }: { children: ReactNode }) {
  return (
    <th scope="col" className="pb-2 pr-4 text-right font-medium last:pr-0">
      {children}
    </th>
  );
}

/* ── Live event stream (sessions and events held in memory) ──────────────────── */

function LiveStreamAnalytics({
  snapshot,
  nowMs,
  days,
}: Pick<ScreenProps, "snapshot" | "nowMs"> & { days: number }) {
  const liveDays = Math.min(days, LIVE_DAYS);
  const daily = snapshot.daily.slice(-liveDays);
  const since = startOfDay(nowMs) - (days - 1) * DAY_MS;
  const durations = sessionDurationStats(snapshot.sessions, since);
  const tools = toolUsage(snapshot.events, 8);

  return (
    <>
      <SectionLabel
        icon={Radio}
        hint="Sessions and recent events currently held by the live event stream."
      >
        Live event stream
      </SectionLabel>

      <Card>
        <CardHeader>
          <div>
            <CardTitle>Session time by agent</CardTitle>
            <CardDescription>
              Time from each session’s start to its last event, per day
              {days > LIVE_DAYS ? ` · the live stream keeps the last ${LIVE_DAYS} days` : ""}
            </CardDescription>
          </div>
        </CardHeader>
        <CardContent>
          {daily.length ? (
            <StackedBarChart
              days={daily}
              label={`Session time per day, last ${liveDays} days`}
              height={200}
            />
          ) : (
            <EmptyState
              title="No sessions yet"
              description="Session time appears once an agent starts working."
              className="py-8"
            />
          )}
        </CardContent>
      </Card>

      <div className="grid items-start gap-4 xl:grid-cols-2">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>Session duration</CardTitle>
              <CardDescription>Ended sessions that started in the last {days} days</CardDescription>
            </div>
          </CardHeader>
          <CardContent>
            {durations ? (
              <div className="flex flex-col gap-5">
                <dl className="grid grid-cols-3 gap-3">
                  <Figure label="Median">{formatDuration(durations.medianMs)}</Figure>
                  <Figure label="Longest">{formatDuration(durations.longestMs)}</Figure>
                  <Figure label="Ended sessions">{durations.count}</Figure>
                </dl>
                <BarList
                  label="Sessions per duration"
                  items={durations.buckets.map((b) => ({
                    key: b.label,
                    label: b.label,
                    value: b.count,
                    barClass: "bg-cyan/70",
                  }))}
                />
              </div>
            ) : (
              <EmptyState
                title="No ended sessions in this period"
                description="Durations are measured once a session ends; live sessions are not counted."
                className="py-8"
              />
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div>
              <CardTitle>Tool usage</CardTitle>
              <CardDescription>
                Tool calls in the most recent events of the live stream
              </CardDescription>
            </div>
          </CardHeader>
          <CardContent>
            {tools.length ? (
              <BarList
                label="Tool calls per tool"
                monoLabels
                items={tools.map((t) => ({ key: t.tool, label: t.tool, value: t.count }))}
              />
            ) : (
              <EmptyState
                title="No tool calls yet"
                description="Agents report tools as they use them."
                className="py-8"
              />
            )}
          </CardContent>
        </Card>
      </div>
    </>
  );
}

function Figure({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="rounded-lg border border-line bg-white/[0.02] px-3 py-2.5">
      <dt className="text-[11px] text-subtle">{label}</dt>
      <dd className="mt-0.5 text-lg font-semibold text-fg tabular">{children}</dd>
    </div>
  );
}
