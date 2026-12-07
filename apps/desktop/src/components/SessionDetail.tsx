import {
  ArrowUpRight,
  CalendarClock,
  Clock,
  FileCode2,
  Hand,
  History,
  MessageSquare,
  Wrench,
} from "lucide-react";
import { motion } from "motion/react";
import { useData } from "../data/DataProvider";
import { AGENT_META } from "../domain/agents";
import { newestFirst } from "../domain/events";
import type { Session, Snapshot } from "../domain/types";
import { formatClock, formatDate, formatDuration, formatRelative } from "../lib/format";
import { AgentIcon } from "./AgentBadge";
import { EventRow } from "./EventRow";
import { EmptyState } from "./StateViews";
import { StatusBadge } from "./StatusIndicator";
import { Button } from "./ui/button";

interface SessionDetailProps {
  session: Session;
  snapshot: Snapshot;
  nowMs: number;
  projectName: string;
  onOpenActivity?: (sessionId: string) => void;
}

/** Everything known about one session, followed by its event history (newest first). */
export function SessionDetail({
  session,
  snapshot,
  nowMs,
  projectName,
  onOpenActivity,
}: SessionDetailProps) {
  const { acknowledgeAttention } = useData();
  const project = snapshot.projects.find((p) => p.id === session.projectId);
  const events = newestFirst(snapshot.events.filter((e) => e.sessionId === session.id));
  const meta = AGENT_META[session.agent];
  // Counters only appear when the source reported them; the event engine does not.
  const stats = [
    {
      icon: Clock,
      label: session.endedAtMs ? "Duration" : "Running for",
      value: formatDuration((session.endedAtMs ?? nowMs) - session.startedAtMs),
    },
    {
      icon: CalendarClock,
      label: "Started",
      value: `${formatDate(session.startedAtMs)}, ${formatClock(session.startedAtMs)}`,
    },
    { icon: History, label: "Last activity", value: formatRelative(session.lastActivityMs, nowMs) },
    { icon: MessageSquare, label: "Prompts", value: session.promptCount },
    { icon: Wrench, label: "Tool calls", value: session.toolCalls },
    { icon: FileCode2, label: "Files changed", value: session.filesChanged },
  ].filter((stat) => stat.value !== undefined);

  return (
    <motion.div
      key={session.id}
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.16, ease: "easeOut" }}
      aria-label={`Session details: ${session.title}`}
      role="region"
    >
      <div className="relative overflow-hidden rounded-t-[var(--radius-card)] border-b border-line p-5">
        <div
          aria-hidden="true"
          className={`pointer-events-none absolute inset-x-0 top-0 h-20 bg-linear-to-b ${meta.glow} to-transparent`}
        />
        <div className="relative flex items-start gap-3">
          <AgentIcon agent={session.agent} size="lg" />
          <div className="min-w-0 flex-1">
            <h2 className="text-base font-semibold tracking-tight">{session.title}</h2>
            <p className="mt-1 text-xs text-muted">
              {meta.label} · {projectName}
              {session.model && ` · ${session.model}`}
            </p>
            {project && (
              <p className="mt-1 truncate font-mono text-2xs text-subtle" title={project.path}>
                {project.path}
              </p>
            )}
          </div>
          <StatusBadge status={session.status} />
        </div>
      </div>

      {session.status === "waiting" && session.attention && (
        <div className="mx-5 mt-5 rounded-xl border border-warning/30 bg-warning/[0.06] p-4">
          <p className="flex items-center gap-2 text-sm font-medium text-warning-ink">
            <Hand aria-hidden="true" className="size-4" /> Waiting for you since{" "}
            {formatRelative(session.attention.sinceMs, nowMs)}
          </p>
          <p className="mt-1.5 font-mono text-xs leading-5 text-fg/90">
            {session.attention.reason}
          </p>
          <p className="mt-2 text-xs text-muted">
            Respond in {meta.label}. Monarch never approves actions on your behalf.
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

      <dl className="grid grid-cols-2 gap-px border-b border-line bg-line sm:grid-cols-3">
        {stats.map(({ icon: Icon, label, value }) => (
          <div key={label} className="bg-surface px-5 py-3.5">
            <dt className="flex items-center gap-1.5 text-xs text-muted">
              <Icon aria-hidden="true" className="size-3.5 text-subtle" />
              {label}
            </dt>
            <dd className="mt-1 truncate text-sm font-semibold tabular">{value}</dd>
          </div>
        ))}
      </dl>

      <div className="p-5">
        <div className="mb-2 flex items-center justify-between gap-2">
          <h3 className="text-eyebrow">Event history · {events.length}</h3>
          {onOpenActivity && events.length > 0 && (
            <Button variant="ghost" size="sm" onClick={() => onOpenActivity(session.id)}>
              Open in Activity <ArrowUpRight aria-hidden="true" />
            </Button>
          )}
        </div>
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
