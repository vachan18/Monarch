import { ArrowRight, Bot, Clock, Hand, Wrench } from "lucide-react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { StackedBarChart } from "../components/charts/StackedBarChart";
import { EventRow } from "../components/EventRow";
import { PageHeader } from "../components/PageHeader";
import { SessionCard } from "../components/SessionCard";
import { EmptyState } from "../components/StateViews";
import { ConnectionBadge } from "../components/StatusIndicator";
import { StatCard } from "../components/StatCard";
import { Button } from "../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { useData } from "../data/DataProvider";
import { AGENT_META } from "../domain/agents";
import { activeSessions, sessionsNeedingAttention, totalMinutes } from "../domain/selectors";
import { formatMinutes, formatRelative, startOfDay } from "../lib/format";

export function OverviewScreen({ snapshot, nowMs, navigate }: ScreenProps) {
  const { acknowledgeAttention } = useData();
  const live = activeSessions(snapshot.sessions);
  const waiting = sessionsNeedingAttention(snapshot.sessions);
  const projectName = (id: string) =>
    snapshot.projects.find((p) => p.id === id)?.name ?? "Unknown project";
  const today = startOfDay(nowMs);
  const todayActivity = snapshot.daily.find((day) => day.dayMs === today);
  const toolCallsToday = snapshot.events.filter(
    (e) => e.kind === "activity_started" && !!e.toolName && e.occurredAtMs >= today,
  ).length;
  const recent = [...snapshot.events].sort((a, b) => b.occurredAtMs - a.occurredAtMs).slice(0, 8);
  const busyProjects = new Set(live.map((s) => s.projectId)).size;

  return (
    <>
      <PageHeader
        title="Overview"
        description={
          live.length
            ? `${live.length} active ${live.length === 1 ? "session" : "sessions"} across ${busyProjects} ${busyProjects === 1 ? "project" : "projects"}`
            : "No active sessions right now"
        }
      />

      {waiting.length > 0 && (
        <section aria-label="Needs your input" className="flex flex-col gap-2">
          {waiting.map((session) => (
            <div
              key={session.id}
              className="flex flex-wrap items-center gap-3 rounded-xl border border-warning/30 bg-warning/[0.06] px-4 py-3"
            >
              <span className="grid size-8 place-items-center rounded-lg bg-warning/15 text-warning">
                <Hand aria-hidden="true" className="size-4" />
              </span>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium text-fg">
                  {AGENT_META[session.agent].label} needs your input ·{" "}
                  {projectName(session.projectId)}
                </p>
                <p className="truncate text-xs text-amber-200/80">{session.attention?.reason}</p>
              </div>
              <Button size="sm" variant="ghost" onClick={() => acknowledgeAttention(session.id)}>
                Mark as handled
              </Button>
              <Button size="sm" onClick={() => navigate("agents", { sessionId: session.id })}>
                View session
              </Button>
            </div>
          ))}
        </section>
      )}

      <section aria-label="Today at a glance" className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        <StatCard
          label="Active sessions"
          value={live.length}
          icon={Bot}
          hint={`${live.filter((s) => s.status === "running").length} running now`}
        />
        <StatCard
          label="Needs input"
          value={waiting.length}
          icon={Hand}
          tone={waiting.length ? "warning" : "default"}
          hint={waiting.length ? "Waiting on you" : "Nothing waiting"}
        />
        <StatCard
          label="Active time today"
          value={todayActivity ? formatMinutes(totalMinutes(todayActivity)) : "—"}
          icon={Clock}
          hint="Across all agents"
        />
        <StatCard
          label="Tool calls today"
          value={toolCallsToday}
          icon={Wrench}
          hint="Reported by agents"
        />
      </section>

      <div className="grid gap-4 xl:grid-cols-[1.5fr_1fr]">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>Live sessions</CardTitle>
              <CardDescription>Sessions that are running, idle or waiting on you</CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("agents")}>
              Agent monitor <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            {live.length ? (
              live.map((session) => (
                <SessionCard
                  key={session.id}
                  session={session}
                  projectName={projectName(session.projectId)}
                  nowMs={nowMs}
                  onSelect={(id) => navigate("agents", { sessionId: id })}
                />
              ))
            ) : (
              <EmptyState
                icon={Bot}
                title="No active sessions"
                description="Start Claude Code, Antigravity or a Copilot chat in VS Code and its session appears here."
              />
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div>
              <CardTitle>Recent activity</CardTitle>
              <CardDescription>Latest events from every agent</CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("timeline")}>
              Timeline <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent>
            {recent.length ? (
              <ul className="-my-1 divide-y divide-line">
                {recent.map((event) => (
                  <EventRow
                    key={event.id}
                    event={event}
                    nowMs={nowMs}
                    projectName={projectName(event.projectId)}
                    compact
                  />
                ))}
              </ul>
            ) : (
              <EmptyState title="No events yet" description="Agent events will stream in here." />
            )}
          </CardContent>
        </Card>
      </div>

      <div className="grid gap-4 xl:grid-cols-[1.5fr_1fr]">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>This week</CardTitle>
              <CardDescription>Active minutes per day, by agent</CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("analytics")}>
              Analytics <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent>
            {snapshot.daily.length ? (
              <StackedBarChart
                days={snapshot.daily.slice(-7)}
                label="Active minutes per day this week"
                height={160}
              />
            ) : (
              <EmptyState
                title="Not enough data yet"
                description="Charts appear after your first sessions."
              />
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div>
              <CardTitle>Integrations</CardTitle>
              <CardDescription>How DevPulse receives agent events</CardDescription>
            </div>
          </CardHeader>
          <CardContent>
            <ul className="flex flex-col gap-2">
              {snapshot.agents.map((connection) => (
                <li
                  key={connection.agent}
                  className="flex items-center gap-3 rounded-lg border border-line bg-white/[0.02] px-3 py-2.5"
                >
                  <AgentIcon agent={connection.agent} />
                  <div className="min-w-0 flex-1">
                    <p className="text-sm font-medium">{AGENT_META[connection.agent].label}</p>
                    <p className="text-xs text-muted">
                      {connection.integration}
                      {connection.lastSeenMs &&
                        ` · seen ${formatRelative(connection.lastSeenMs, nowMs)}`}
                    </p>
                  </div>
                  <ConnectionBadge status={connection.status} />
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
      </div>
    </>
  );
}
