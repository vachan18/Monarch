import { Activity, CheckCircle2, CircleX, Layers, Sparkles, Wrench } from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import type { Navigate } from "../app/navigation";
import { PageHeader } from "../components/PageHeader";
import { EmptyState, ErrorState, PageSkeleton } from "../components/StateViews";
import { StatCard } from "../components/StatCard";
import { SummaryPanel } from "../components/SummaryPanel";
import { Button } from "../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { useInsightsClient } from "../data/InsightsContext";
import { AGENT_META } from "../domain/agents";
import {
  formatRate,
  type Analytics,
  type DayStats,
  type InsightsClient,
  type SummaryScope,
} from "../lib/insights";
import { errorMessage } from "../lib/settings";

type Range = "7" | "14" | "30";

type Load =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; analytics: Analytics };

/** "2026-12-02" → "Wed, Dec 2" in the user's locale. */
export function formatDay(day: string): string {
  const date = new Date(`${day}T00:00:00`);
  return Number.isNaN(date.getTime())
    ? day
    : date.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" });
}

/** Analytics, reports and summaries computed from recorded events (real data only). */
export function InsightsScreen({ navigate }: { navigate: Navigate }) {
  const client = useInsightsClient();
  if (!client) {
    return (
      <>
        <PageHeader
          title="AI Insights"
          description="Analytics and summaries of recorded activity"
        />
        <Card>
          <EmptyState
            icon={Sparkles}
            title="Available in the desktop app"
            description="Insights are computed from the activity Monarch records on this computer."
          />
        </Card>
      </>
    );
  }
  return <LiveInsights client={client} navigate={navigate} />;
}

function LiveInsights({ client, navigate }: { client: InsightsClient; navigate: Navigate }) {
  const [range, setRange] = useState<Range>("7");
  const [attempt, setAttempt] = useState(0);
  const [load, setLoad] = useState<{ key: string; state: Load } | null>(null);
  const key = `${range}:${attempt}`;
  const state: Load = load && load.key === key ? load.state : { status: "loading" };
  const openSettings = useCallback(() => navigate("settings"), [navigate]);

  useEffect(() => {
    let disposed = false;
    client
      .analytics(Number(range))
      .then((analytics) => !disposed && setLoad({ key, state: { status: "ready", analytics } }))
      .catch(
        (error: unknown) =>
          !disposed && setLoad({ key, state: { status: "error", message: errorMessage(error) } }),
      );
    return () => {
      disposed = true;
    };
  }, [client, range, key]);

  return (
    <>
      <PageHeader
        title="AI Insights"
        description="Counted from recorded events, never estimated. AI interpretations are optional and labelled."
        actions={
          <Segmented
            label="Date range"
            value={range}
            onChange={setRange}
            options={[
              { value: "7", label: "7 days" },
              { value: "14", label: "14 days" },
              { value: "30", label: "30 days" },
            ]}
          />
        }
      />
      {state.status === "loading" ? (
        <PageSkeleton />
      ) : state.status === "error" ? (
        <ErrorState message={state.message} onRetry={() => setAttempt((n) => n + 1)} />
      ) : (
        <Dashboard
          analytics={state.analytics}
          client={client}
          range={Number(range)}
          onOpenSettings={openSettings}
        />
      )}
    </>
  );
}

function Dashboard({
  analytics,
  client,
  range,
  onOpenSettings,
}: {
  analytics: Analytics;
  client: InsightsClient;
  range: number;
  onOpenSettings: () => void;
}) {
  const [daysAgo, setDaysAgo] = useState<"0" | "1">("0");
  const [summary, setSummary] = useState<{ title: string; scope: SummaryScope } | null>(null);
  const t = analytics.totals;

  return (
    <>
      <section aria-label="Summary" className="grid grid-cols-2 gap-4 xl:grid-cols-5">
        <StatCard
          label="Tasks completed"
          value={t.tasksCompleted}
          icon={CheckCircle2}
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
          label="Active sessions"
          value={analytics.activeSessions}
          icon={Activity}
          hint="Not finished, right now"
        />
        <StatCard
          label="Sessions"
          value={analytics.sessions}
          icon={Layers}
          hint={`With activity, last ${analytics.days} days`}
        />
        <StatCard
          label="Step success"
          value={formatRate(analytics.stepSuccessRate)}
          icon={Wrench}
          hint={`${t.stepsSucceeded} ok · ${t.stepsFailed} failed (known outcomes)`}
        />
      </section>

      <div className="grid items-start gap-4 xl:grid-cols-2">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>Daily report</CardTitle>
              <CardDescription>What the agents did, completed and failed</CardDescription>
            </div>
            <Segmented
              label="Report day"
              value={daysAgo}
              onChange={setDaysAgo}
              options={[
                { value: "0", label: "Today" },
                { value: "1", label: "Yesterday" },
              ]}
            />
          </CardHeader>
          <CardContent>
            <SummaryPanel
              client={client}
              scope={{ kind: "daily", daysAgo: Number(daysAgo) }}
              onOpenSettings={onOpenSettings}
            />
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div>
              <CardTitle>Daily trend</CardTitle>
              <CardDescription>Tasks completed and failures per day</CardDescription>
            </div>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <TrendChart days={analytics.daily} />
            <WeeklyTable analytics={analytics} />
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader>
          <div>
            <CardTitle>Agent performance</CardTitle>
            <CardDescription>
              Last {analytics.days} days. Rates use reported outcomes only.
            </CardDescription>
          </div>
        </CardHeader>
        <CardContent className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="text-xs text-muted">
              <tr>
                <th scope="col" className="py-2 pr-4 font-medium">
                  Agent
                </th>
                <NumHead>Sessions</NumHead>
                <NumHead>Active</NumHead>
                <NumHead>Tasks done</NumHead>
                <NumHead>Failed tasks</NumHead>
                <NumHead>Step success</NumHead>
                <NumHead>Builds ok / failed</NumHead>
                <NumHead>Tests ok / failed</NumHead>
                <NumHead>Approvals asked</NumHead>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {analytics.agents.map((a) => (
                <tr key={a.agent}>
                  <td className="py-2 pr-4">{AGENT_META[a.agent].label}</td>
                  <Num>{a.sessions}</Num>
                  <Num>{a.activeSessions}</Num>
                  <Num>{a.tasksCompleted}</Num>
                  <Num>{a.tasksFailed}</Num>
                  <Num>{formatRate(a.stepSuccessRate)}</Num>
                  <Num>
                    {a.buildsPassed} / {a.buildsFailed}
                  </Num>
                  <Num>
                    {a.testsPassed} / {a.testsFailed}
                  </Num>
                  <Num>{a.permissionRequests}</Num>
                </tr>
              ))}
            </tbody>
          </table>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <div>
            <CardTitle>Projects</CardTitle>
            <CardDescription>Activity per project, last {analytics.days} days</CardDescription>
          </div>
        </CardHeader>
        <CardContent className="overflow-x-auto">
          {analytics.projects.length ? (
            <table className="w-full text-left text-sm">
              <thead className="text-xs text-muted">
                <tr>
                  <th scope="col" className="py-2 pr-4 font-medium">
                    Project
                  </th>
                  <NumHead>Sessions</NumHead>
                  <NumHead>Events</NumHead>
                  <NumHead>Tasks done</NumHead>
                  <NumHead>Failures</NumHead>
                  <th className="py-2 font-medium">
                    <span className="sr-only">Actions</span>
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {analytics.projects.map(({ projectId, ...p }) => (
                  <tr key={projectId ?? "none"}>
                    <td className="py-2 pr-4">{p.name}</td>
                    <Num>{p.sessions}</Num>
                    <Num>{p.events}</Num>
                    <Num>{p.tasksCompleted}</Num>
                    <Num>{p.failures}</Num>
                    <td className="py-1 text-right">
                      {projectId !== null && (
                        <Button
                          size="sm"
                          variant="ghost"
                          onClick={() =>
                            setSummary({
                              title: `${p.name} · last ${range} days`,
                              scope: { kind: "project", projectId, days: range },
                            })
                          }
                        >
                          Summarize
                        </Button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <EmptyState title="No project activity in this period" />
          )}
        </CardContent>
      </Card>

      <div className="grid items-start gap-4 xl:grid-cols-2">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>{summary ? summary.title : "Recent activity"}</CardTitle>
              <CardDescription>
                {summary ? "Project summary" : "Everything recorded in the last 4 hours"}
              </CardDescription>
            </div>
            {summary && (
              <Button size="sm" variant="ghost" onClick={() => setSummary(null)}>
                Back to recent activity
              </Button>
            )}
          </CardHeader>
          <CardContent>
            <SummaryPanel
              client={client}
              scope={summary?.scope ?? { kind: "recent", hours: 4 }}
              onOpenSettings={onOpenSettings}
            />
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <div>
              <CardTitle>Errors and failures</CardTitle>
              <CardDescription>
                Agent errors and failed steps, builds and tests, last {analytics.days} days
              </CardDescription>
            </div>
          </CardHeader>
          <CardContent>
            <SummaryPanel
              client={client}
              scope={{ kind: "errors", days: range }}
              onOpenSettings={onOpenSettings}
            />
          </CardContent>
        </Card>
      </div>
    </>
  );
}

function Num({ children }: { children: ReactNode }) {
  return <td className="py-2 pr-4 text-right tabular-nums">{children}</td>;
}

function NumHead({ children }: { children: ReactNode }) {
  return (
    <th scope="col" className="py-2 pr-4 text-right font-medium">
      {children}
    </th>
  );
}

function TrendChart({ days }: { days: DayStats[] }) {
  const max = Math.max(1, ...days.map((d) => d.tasksCompleted + d.failures));
  const total = days.reduce((sum, d) => sum + d.tasksCompleted + d.failures, 0);
  if (total === 0) {
    return <p className="text-sm text-muted">No completed tasks or failures in this period.</p>;
  }
  return (
    <figure className="flex flex-col gap-2">
      <div
        role="img"
        aria-label={`Tasks completed and failures per day, ${days.length} days`}
        className="flex h-32 items-end gap-1"
      >
        {days.map((d) => (
          <div
            key={d.day}
            title={`${formatDay(d.day)}: ${d.tasksCompleted} completed, ${d.failures} failures`}
            className="flex h-full min-w-0 flex-1 flex-col justify-end"
          >
            <div
              className="rounded-t-sm bg-error/60"
              style={{ height: `${(d.failures / max) * 100}%` }}
            />
            <div
              className="bg-success/70"
              style={{ height: `${(d.tasksCompleted / max) * 100}%` }}
            />
          </div>
        ))}
      </div>
      <figcaption className="flex justify-between text-xs text-muted">
        <span>{formatDay(days[0]?.day ?? "")}</span>
        <span className="flex gap-3">
          <span className="flex items-center gap-1">
            <span aria-hidden="true" className="size-2 rounded-sm bg-success/70" /> Completed
          </span>
          <span className="flex items-center gap-1">
            <span aria-hidden="true" className="size-2 rounded-sm bg-error/60" /> Failures
          </span>
        </span>
        <span>{formatDay(days.at(-1)?.day ?? "")}</span>
      </figcaption>
    </figure>
  );
}

function WeeklyTable({ analytics }: { analytics: Analytics }) {
  return (
    <table className="w-full text-left text-sm">
      <caption className="sr-only">Weekly totals</caption>
      <thead className="text-xs text-muted">
        <tr>
          <th scope="col" className="py-1 pr-4 font-medium">
            Week
          </th>
          <NumHead>Events</NumHead>
          <NumHead>Tasks done</NumHead>
          <NumHead>Failed tasks</NumHead>
          <NumHead>Failures</NumHead>
        </tr>
      </thead>
      <tbody className="divide-y divide-line">
        {analytics.weekly.map((w) => (
          <tr key={w.firstDay}>
            <td className="py-1.5 pr-4 text-muted">
              {formatDay(w.firstDay)} – {formatDay(w.lastDay)}
            </td>
            <Num>{w.events}</Num>
            <Num>{w.tasksCompleted}</Num>
            <Num>{w.tasksFailed}</Num>
            <Num>{w.failures}</Num>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
