import { Bot } from "lucide-react";
import { AnimatePresence } from "motion/react";
import type { ScreenProps } from "../app/AppShell";
import { AgentMonitorCard } from "../components/AgentMonitorCard";
import { PageHeader } from "../components/PageHeader";
import { SessionCard } from "../components/SessionCard";
import { EmptyState } from "../components/StateViews";
import { Badge } from "../components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { useData } from "../data/DataProvider";
import { activeSessions, agentSummaries, projectNamer } from "../domain/selectors";

/** Live Agents: one monitoring card per integration, then every live session. */
export function AgentsScreen({ snapshot, nowMs, navigate }: ScreenProps) {
  const { state } = useData();
  const stale = state.status === "ready" && state.link === "offline";
  const summaries = agentSummaries(snapshot);
  const live = activeSessions(snapshot.sessions);
  const projectName = projectNamer(snapshot.projects);
  const connected = summaries.filter((s) => s.connection.status === "connected").length;
  const openSession = (sessionId: string) => navigate("sessions", { sessionId });

  return (
    <>
      <PageHeader
        title="Live Agents"
        description={`${connected} of ${summaries.length} integrations connected · ${live.length} live ${live.length === 1 ? "session" : "sessions"}`}
      />

      <section aria-label="Agents" className="grid gap-4 lg:grid-cols-2 xl:grid-cols-3">
        {summaries.map((summary) => (
          <AgentMonitorCard
            key={summary.connection.agent}
            summary={summary}
            nowMs={nowMs}
            stale={stale}
            projectName={projectName}
            onOpenSession={openSession}
            onViewSessions={() => navigate("sessions", { agent: summary.connection.agent })}
          />
        ))}
      </section>

      <Card>
        <CardHeader>
          <div>
            <CardTitle>Live sessions</CardTitle>
            <CardDescription>
              Running, idle or waiting on you. Select one for details.
            </CardDescription>
          </div>
          {live.length > 0 && <Badge tone="accent">{live.length} live</Badge>}
        </CardHeader>
        <CardContent>
          {live.length ? (
            <ul className="grid gap-3 lg:grid-cols-2">
              <AnimatePresence initial={false}>
                {live.map((session) => (
                  <li key={session.id}>
                    <SessionCard
                      session={session}
                      projectName={projectName(session.projectId)}
                      nowMs={nowMs}
                      onSelect={openSession}
                    />
                  </li>
                ))}
              </AnimatePresence>
            </ul>
          ) : (
            <EmptyState
              icon={Bot}
              title="No live sessions"
              description="Start Claude Code, Antigravity or a Copilot chat in VS Code and its session appears here."
            />
          )}
        </CardContent>
      </Card>
    </>
  );
}
