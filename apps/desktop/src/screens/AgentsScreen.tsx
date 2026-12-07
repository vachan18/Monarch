import { AGENT_KINDS } from "@monarch/event-schema";
import {
  Bot,
  Clock,
  FileCode2,
  Hand,
  MessageSquare,
  MousePointerClick,
  Wrench,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { EventRow } from "../components/EventRow";
import { PageHeader } from "../components/PageHeader";
import { SessionCard } from "../components/SessionCard";
import { EmptyState } from "../components/StateViews";
import { ConnectionBadge, StatusBadge } from "../components/StatusIndicator";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { useData } from "../data/DataProvider";
import { AGENT_META, isActive } from "../domain/agents";
import type { AgentKind, Session, Snapshot } from "../domain/types";
import { formatDuration, formatRelative } from "../lib/format";

type AgentFilter = AgentKind | "all";
type Scope = "active" | "all";

const AGENT_OPTIONS = [
  { value: "all", label: "All agents" },
  ...AGENT_KINDS.map((agent) => ({ value: agent, label: AGENT_META[agent].short })),
] as const satisfies readonly { value: AgentFilter; label: string }[];

const VARIANT = {
  live: { title: "Live Agents", description: "Live sessions from every connected coding agent" },
  sessions: {
    title: "Sessions",
    description: "Every recorded session, most recent activity first",
  },
} as const;

interface AgentsScreenProps extends ScreenProps {
  /** "live" opens on active sessions; "sessions" opens on the full session history. */
  variant?: keyof typeof VARIANT;
}

export function AgentsScreen({ snapshot, nowMs, params, variant = "live" }: AgentsScreenProps) {
  const [agent, setAgent] = useState<AgentFilter>("all");
  const [scope, setScope] = useState<Scope>(
    variant === "sessions" || params.sessionId ? "all" : "active",
  );
  const [selectedId, setSelectedId] = useState<string | undefined>(params.sessionId);

  const sessions = snapshot.sessions
    .filter(
      (s) => (agent === "all" || s.agent === agent) && (scope === "all" || isActive(s.status)),
    )
    .sort(
      (a, b) =>
        Number(b.status === "waiting") - Number(a.status === "waiting") ||
        b.lastActivityMs - a.lastActivityMs,
    );
  const selected =
    sessions.find((s) => s.id === selectedId) ?? (selectedId ? undefined : sessions[0]);
  const projectName = (id: string) =>
    snapshot.projects.find((p) => p.id === id)?.name ?? "Unknown project";

  return (
    <>
      <PageHeader
        title={VARIANT[variant].title}
        description={VARIANT[variant].description}
        actions={
          <>
            <Segmented
              label="Filter by agent"
              value={agent}
              options={AGENT_OPTIONS}
              onChange={setAgent}
            />
            <Segmented
              label="Session scope"
              value={scope}
              options={[
                { value: "active", label: "Active" },
                { value: "all", label: "All" },
              ]}
              onChange={setScope}
            />
          </>
        }
      />

      <section aria-label="Agents" className="grid gap-4 md:grid-cols-3">
        {snapshot.agents.map((connection) => {
          const agentSessions = snapshot.sessions.filter((s) => s.agent === connection.agent);
          const live = agentSessions.filter((s) => isActive(s.status)).length;
          return (
            <Card key={connection.agent} className="flex items-center gap-3 p-4">
              <AgentIcon agent={connection.agent} size="lg" />
              <div className="min-w-0 flex-1">
                <p className="text-sm font-semibold">{AGENT_META[connection.agent].label}</p>
                <p className="truncate text-xs text-muted">
                  {live} active · {connection.integration}
                </p>
              </div>
              <ConnectionBadge status={connection.status} />
            </Card>
          );
        })}
      </section>

      <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)]">
        <section aria-label="Sessions" className="flex flex-col gap-3">
          {sessions.length ? (
            <AnimatePresence initial={false}>
              {sessions.map((session) => (
                <SessionCard
                  key={session.id}
                  session={session}
                  projectName={projectName(session.projectId)}
                  nowMs={nowMs}
                  selected={selected?.id === session.id}
                  onSelect={setSelectedId}
                />
              ))}
            </AnimatePresence>
          ) : (
            <Card>
              <EmptyState
                icon={Bot}
                title={scope === "active" ? "No active sessions" : "No sessions"}
                description={
                  scope === "active"
                    ? "Nothing is running for this filter. Switch to All to see finished sessions."
                    : "Sessions appear here as soon as an agent reports activity."
                }
                action={
                  scope === "active" && snapshot.sessions.length > 0 ? (
                    <Button size="sm" onClick={() => setScope("all")}>
                      Show all sessions
                    </Button>
                  ) : undefined
                }
              />
            </Card>
          )}
        </section>

        <Card className="xl:sticky xl:top-4">
          {selected ? (
            <SessionDetail session={selected} snapshot={snapshot} nowMs={nowMs} />
          ) : (
            <EmptyState
              icon={MousePointerClick}
              title="Select a session"
              description="Choose a session to see its details and event stream."
            />
          )}
        </Card>
      </div>
    </>
  );
}

function SessionDetail({
  session,
  snapshot,
  nowMs,
}: {
  session: Session;
  snapshot: Snapshot;
  nowMs: number;
}) {
  const { acknowledgeAttention } = useData();
  const project = snapshot.projects.find((p) => p.id === session.projectId);
  const events = snapshot.events
    .filter((e) => e.sessionId === session.id)
    .sort((a, b) => b.occurredAtMs - a.occurredAtMs);
  const stats = [
    {
      icon: Clock,
      label: "Duration",
      value: formatDuration((session.endedAtMs ?? nowMs) - session.startedAtMs),
    },
    { icon: MessageSquare, label: "Prompts", value: session.promptCount },
    { icon: Wrench, label: "Tool calls", value: session.toolCalls },
    { icon: FileCode2, label: "Files changed", value: session.filesChanged },
  ].filter((stat) => stat.value !== undefined);

  return (
    <motion.div
      key={session.id}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.15 }}
      aria-label={`Session details: ${session.title}`}
      role="region"
    >
      <div className="flex items-start gap-3 border-b border-line p-5">
        <AgentIcon agent={session.agent} size="lg" />
        <div className="min-w-0 flex-1">
          <h2 className="text-base font-semibold tracking-tight">{session.title}</h2>
          <p className="mt-1 text-xs text-muted">
            {AGENT_META[session.agent].label} · {project?.name}
            {session.model && ` · ${session.model}`} · started{" "}
            {formatRelative(session.startedAtMs, nowMs)}
          </p>
          {project && (
            <p className="mt-1 truncate font-mono text-[11px] text-subtle">{project.path}</p>
          )}
        </div>
        <StatusBadge status={session.status} />
      </div>

      {session.status === "waiting" && session.attention && (
        <div className="mx-5 mt-5 rounded-xl border border-warning/30 bg-warning/[0.06] p-4">
          <p className="flex items-center gap-2 text-sm font-medium text-amber-200">
            <Hand aria-hidden="true" className="size-4" /> Waiting for you since{" "}
            {formatRelative(session.attention.sinceMs, nowMs)}
          </p>
          <p className="mt-1.5 font-mono text-xs leading-5 text-fg/90">
            {session.attention.reason}
          </p>
          <p className="mt-2 text-xs text-muted">
            Respond in {AGENT_META[session.agent].label}. Monarch never approves actions on your
            behalf.
          </p>
          <Button
            size="sm"
            variant="outline"
            className="mt-3"
            onClick={() => acknowledgeAttention(session.id)}
          >
            Mark as handled
          </Button>
        </div>
      )}

      <dl className="grid grid-cols-2 gap-px border-b border-line bg-line sm:grid-cols-4">
        {stats.map(({ icon: Icon, label, value }) => (
          <div key={label} className="bg-surface px-5 py-4">
            <dt className="flex items-center gap-1.5 text-xs text-muted">
              <Icon aria-hidden="true" className="size-3.5 text-subtle" />
              {label}
            </dt>
            <dd className="mt-1 text-lg font-semibold tabular">{value}</dd>
          </div>
        ))}
      </dl>

      <div className="p-5">
        <h3 className="mb-2 text-xs font-medium tracking-wide text-subtle uppercase">
          Event stream
        </h3>
        {events.length ? (
          <ul className="max-h-[420px] overflow-y-auto pr-1">
            {events.map((event) => (
              <EventRow key={event.id} event={event} nowMs={nowMs} rail />
            ))}
          </ul>
        ) : (
          <EmptyState title="No events" description="This session has not reported events yet." />
        )}
      </div>
    </motion.div>
  );
}
