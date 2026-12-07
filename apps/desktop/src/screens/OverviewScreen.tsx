import {
  Activity,
  ArrowRight,
  Bell,
  CircleCheck,
  CircleX,
  FolderGit2,
  Hand,
  Play,
  PlugZap,
  Sparkles,
  type LucideIcon,
} from "lucide-react";
import type { ReactNode } from "react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { AgentTile } from "../components/AgentMonitorCard";
import { EventRow } from "../components/EventRow";
import { PageHeader } from "../components/PageHeader";
import { SessionCard } from "../components/SessionCard";
import { EmptyState } from "../components/StateViews";
import { StatCard } from "../components/StatCard";
import { SummaryPanel } from "../components/SummaryPanel";
import { Button } from "../components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { useData } from "../data/DataProvider";
import { useInsightsClient } from "../data/InsightsContext";
import { useNotificationCenter } from "../data/NotificationCenter";
import { AGENT_META } from "../domain/agents";
import { newestFirst } from "../domain/events";
import {
  activeSessions,
  agentSummaries,
  importantNotifications,
  projectNamer,
  sessionsNeedingAttention,
  summarizeProjects,
  todayStats,
} from "../domain/selectors";
import type { NotificationKind } from "../domain/types";
import { formatRelative } from "../lib/format";
import { cn } from "../lib/utils";

const RECENT_SUMMARY_HOURS = 4;

export function OverviewScreen({ snapshot, nowMs, navigate }: ScreenProps) {
  const { acknowledgeAttention } = useData();
  const notifications = useNotificationCenter();
  const insights = useInsightsClient();

  const projectName = projectNamer(snapshot.projects);
  const live = activeSessions(snapshot.sessions);
  const waiting = sessionsNeedingAttention(snapshot.sessions);
  const running = live.filter((s) => s.status === "running").length;
  const agents = agentSummaries(snapshot, 1);
  const connected = agents.filter((a) => a.connection.status === "connected").length;
  const today = todayStats(snapshot.events, nowMs);
  const recentEvents = newestFirst(snapshot.events).slice(0, 7);
  // Live sessions lead; when nothing is live, the most recently active ones show instead.
  const latestSessions = (
    live.length ? live : [...snapshot.sessions].sort((a, b) => b.lastActivityMs - a.lastActivityMs)
  ).slice(0, 4);
  const important = importantNotifications(notifications.items);
  const projects = summarizeProjects(snapshot, 0).slice(0, 4);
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
              className="flex flex-wrap items-center gap-3 rounded-[var(--radius-card)] border border-warning/35 bg-linear-to-r from-warning/[0.1] to-warning/[0.03] px-4 py-3 shadow-[0_0_24px_-12px_rgb(245_158_11/0.5)]"
            >
              <span className="grid size-9 place-items-center rounded-lg border border-warning/30 bg-warning/15 text-warning">
                <Hand aria-hidden="true" className="size-4" />
              </span>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium text-fg">
                  {AGENT_META[session.agent].label} needs your input ·{" "}
                  {projectName(session.projectId)}
                </p>
                <p className="truncate text-xs text-warning-ink/85">{session.attention?.reason}</p>
              </div>
              <Button size="sm" variant="ghost" onClick={() => acknowledgeAttention(session.id)}>
                Mark as handled
              </Button>
              <Button size="sm" onClick={() => navigate("sessions", { sessionId: session.id })}>
                View session
              </Button>
            </div>
          ))}
        </section>
      )}

      <section
        aria-label="Today at a glance"
        className="grid grid-cols-2 gap-4 md:grid-cols-6 xl:grid-cols-5"
      >
        <StatCard
          label="Active agents"
          className="md:col-span-2 xl:col-span-1"
          value={`${connected}/${agents.length}`}
          icon={PlugZap}
          tone="accent"
          hint="Integrations with a live session"
        />
        <StatCard
          label="Running sessions"
          className="md:col-span-2 xl:col-span-1"
          value={running}
          icon={Play}
          tone="cyan"
          hint={`${live.length} open in total`}
        />
        <StatCard
          label="Waiting for you"
          className="md:col-span-2 xl:col-span-1"
          value={waiting.length}
          icon={Hand}
          tone={waiting.length ? "warning" : "default"}
          hint={waiting.length ? "Needs your input" : "Nothing waiting"}
        />
        <StatCard
          label="Completed tasks"
          className="md:col-span-3 xl:col-span-1"
          value={today.tasksCompleted}
          icon={CircleCheck}
          tone="success"
          hint="Reported today"
        />
        <StatCard
          label="Today’s activity"
          className="md:col-span-3 xl:col-span-1"
          value={today.events}
          icon={Activity}
          hint={`Events · ${today.toolCalls} tool ${today.toolCalls === 1 ? "call" : "calls"}`}
        />
      </section>

      <section aria-labelledby="overview-agents" className="flex flex-col gap-3">
        <SectionHeading
          id="overview-agents"
          title="Agents"
          action={
            <Button variant="ghost" size="sm" onClick={() => navigate("agents")}>
              Live Agents <ArrowRight aria-hidden="true" />
            </Button>
          }
        />
        <div className="grid gap-4 md:grid-cols-3">
          {agents.map((summary) => (
            <AgentTile
              key={summary.connection.agent}
              summary={summary}
              nowMs={nowMs}
              onSelect={() => navigate("agents")}
            />
          ))}
        </div>
      </section>

      <div className="grid gap-4 xl:grid-cols-[1.4fr_1fr]">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>{live.length ? "Live sessions" : "Latest sessions"}</CardTitle>
              <CardDescription>
                {live.length
                  ? "Running, idle or waiting on you"
                  : "Nothing is live; these were active most recently"}
              </CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("sessions")}>
              Sessions <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            {latestSessions.length ? (
              latestSessions.map((session) => (
                <SessionCard
                  key={session.id}
                  session={session}
                  projectName={projectName(session.projectId)}
                  nowMs={nowMs}
                  onSelect={(id) => navigate("sessions", { sessionId: id })}
                />
              ))
            ) : (
              <EmptyState
                icon={Play}
                title="No active sessions"
                description="Start Claude Code, Antigravity or a Copilot chat in VS Code and its session appears here."
              />
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div>
              <CardTitle>Recent events</CardTitle>
              <CardDescription>Latest from every agent</CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("timeline")}>
              Activity <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent>
            {recentEvents.length ? (
              <ul className="-my-1 divide-y divide-line">
                {recentEvents.map((event) => (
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

      <div className="grid gap-4 lg:grid-cols-2 2xl:grid-cols-3">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>Important notifications</CardTitle>
              <CardDescription>Unread alerts that need you or report a failure</CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("notifications")}>
              All <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent>
            {important.length ? (
              <ul className="flex flex-col gap-1">
                {important.map((n) => {
                  const Icon = NOTIFICATION_ICON[n.kind];
                  return (
                    <li key={n.id}>
                      <button
                        type="button"
                        onClick={() => navigate("notifications", { notificationId: n.id })}
                        className="flex w-full items-start gap-3 rounded-lg px-2 py-2 text-left transition-colors hover:bg-white/[0.04]"
                      >
                        <span
                          aria-hidden="true"
                          className={cn(
                            "grid size-7 shrink-0 place-items-center rounded-lg border",
                            n.kind === "failed"
                              ? "border-error/25 bg-error/10 text-error-ink"
                              : "border-warning/25 bg-warning/10 text-warning-ink",
                          )}
                        >
                          <Icon className="size-3.5" />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-sm text-fg">{n.title}</span>
                          <span className="block truncate text-xs text-muted">{n.body}</span>
                        </span>
                        <span className="shrink-0 text-xs text-subtle">
                          {formatRelative(n.createdAtMs, nowMs)}
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            ) : (
              <EmptyState
                icon={Bell}
                title="Nothing needs you"
                description="Permission requests and failures that you haven’t read appear here."
                className="py-8"
              />
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div>
              <CardTitle>Project activity</CardTitle>
              <CardDescription>Most recently active workspaces</CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("projects")}>
              Projects <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent>
            {projects.length ? (
              <ul className="flex flex-col gap-1">
                {projects.map(({ project, agents: used, activeSessions: activeCount }) => (
                  <li key={project.id}>
                    <button
                      type="button"
                      onClick={() => navigate("timeline", { projectId: project.id })}
                      className="flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left transition-colors hover:bg-white/[0.04]"
                    >
                      <FolderGit2 aria-hidden="true" className="size-4 shrink-0 text-subtle" />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-sm text-fg">{project.name}</span>
                        <span className="block text-xs text-muted">
                          {activeCount ? `${activeCount} active` : "Quiet"} ·{" "}
                          {formatRelative(project.lastActivityMs, nowMs)}
                        </span>
                      </span>
                      <span className="flex -space-x-1">
                        {used.map((agent) => (
                          <AgentIcon
                            key={agent}
                            agent={agent}
                            size="sm"
                            className="size-5 rounded-md ring-2 ring-surface"
                          />
                        ))}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            ) : (
              <EmptyState
                icon={FolderGit2}
                title="No projects yet"
                description="Projects are detected from the workspace each session runs in."
                className="py-8"
              />
            )}
          </CardContent>
        </Card>

        <Card className="lg:col-span-2 2xl:col-span-1">
          <CardHeader>
            <div>
              <CardTitle className="flex items-center gap-2">
                <Sparkles aria-hidden="true" className="size-4 text-accent-strong" />
                Recent summary
              </CardTitle>
              <CardDescription>
                Last {RECENT_SUMMARY_HOURS} hours of recorded activity
              </CardDescription>
            </div>
            <Button variant="ghost" size="sm" onClick={() => navigate("insights")}>
              AI Insights <ArrowRight aria-hidden="true" />
            </Button>
          </CardHeader>
          <CardContent>
            {insights ? (
              <SummaryPanel
                client={insights}
                scope={{ kind: "recent", hours: RECENT_SUMMARY_HOURS }}
                onOpenSettings={() => navigate("settings")}
              />
            ) : (
              <EmptyState
                icon={Sparkles}
                title="Available in the desktop app"
                description="Summaries are built from recorded events by the Monarch desktop app."
                className="py-8"
              />
            )}
          </CardContent>
        </Card>
      </div>
    </>
  );
}

const NOTIFICATION_ICON: Record<NotificationKind, LucideIcon> = {
  attention: Hand,
  failed: CircleX,
  completed: CircleCheck,
  info: Bell,
};

function SectionHeading({ id, title, action }: { id: string; title: string; action?: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-3">
      <h2 id={id} className="text-eyebrow">
        {title}
      </h2>
      {action}
    </div>
  );
}
