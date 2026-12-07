import { ArrowRight, Hand } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { AGENT_META } from "../domain/agents";
import { eventLabel } from "../domain/events";
import type { AgentSummary } from "../domain/selectors";
import type { ConnectionStatus, SessionStatus } from "../domain/types";
import { formatRelative } from "../lib/format";
import { cn } from "../lib/utils";
import { AgentIcon } from "./AgentBadge";
import { EventRow } from "./EventRow";
import { ConnectionBadge, connectionLabel, StatusDot } from "./StatusIndicator";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Card } from "./ui/card";

const IDLE_LINE: Record<ConnectionStatus, string> = {
  connected: "Session open",
  idle: "No live session",
  disconnected: "Stopped reporting",
  not_seen: "No events received yet",
  not_configured: "Integration not set up",
};

/** What the agent is doing now, from reported facts only. */
export function agentStatusLine(summary: AgentSummary): {
  text: string;
  status: SessionStatus | null;
} {
  const { focus, connection } = summary;
  if (!focus) return { text: IDLE_LINE[connection.status], status: null };
  switch (focus.status) {
    case "waiting":
      return { text: "Waiting for your input", status: "waiting" };
    case "running":
      return {
        text: focus.currentTool ? `Running ${focus.currentTool}` : "Working",
        status: "running",
      };
    default:
      return { text: "Session open, idle", status: focus.status };
  }
}

interface AgentMonitorCardProps {
  summary: AgentSummary;
  nowMs: number;
  /** The event service link is down: values are the last known state. */
  stale?: boolean;
  projectName: (id: string) => string;
  onOpenSession: (sessionId: string) => void;
  onViewSessions: () => void;
}

/** Full monitoring card for one integration (Live Agents). */
export function AgentMonitorCard({
  summary,
  nowMs,
  stale = false,
  projectName,
  onOpenSession,
  onViewSessions,
}: AgentMonitorCardProps) {
  const { connection, focus } = summary;
  const meta = AGENT_META[connection.agent];
  const line = agentStatusLine(summary);
  const waitingSession = focus?.status === "waiting" ? focus : undefined;
  return (
    <Card
      role="region"
      aria-label={`${meta.label} monitor`}
      className={cn(
        "relative flex h-full flex-col overflow-hidden transition-[border-color,transform] duration-200 ease-snappy hover:-translate-y-px hover:border-line-strong",
        waitingSession && "border-warning/35",
      )}
    >
      <div
        aria-hidden="true"
        className={cn(
          "pointer-events-none absolute inset-x-0 top-0 h-24 bg-linear-to-b to-transparent",
          meta.glow,
        )}
      />
      <div aria-hidden="true" className={cn("absolute inset-x-0 top-0 h-px", meta.dot)} />

      <div className="relative flex items-start gap-3 p-5 pb-4">
        <AgentIcon agent={connection.agent} size="lg" />
        <div className="min-w-0 flex-1">
          <h2 className="text-sm font-semibold tracking-tight">{meta.label}</h2>
          <p className="truncate text-xs text-muted">{connection.integration}</p>
        </div>
        <div className="flex flex-col items-end gap-1">
          <ConnectionBadge status={connection.status} />
          {stale && <Badge>Last known</Badge>}
        </div>
      </div>

      <div className="relative px-5" aria-live="polite">
        <AnimatePresence mode="wait" initial={false}>
          <motion.p
            key={line.text}
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -3 }}
            transition={{ duration: 0.15 }}
            className="flex items-center gap-2 text-sm font-medium text-fg"
          >
            {line.status ? (
              <StatusDot status={line.status} />
            ) : (
              <span aria-hidden="true" className="size-2 rounded-full bg-subtle/60" />
            )}
            <span className="truncate">{line.text}</span>
          </motion.p>
        </AnimatePresence>
      </div>

      <dl className="relative mx-5 mt-4 grid grid-cols-3 gap-px overflow-hidden rounded-lg border border-line bg-line">
        <Metric label="Active" value={summary.active} />
        <Metric label="Needs input" value={summary.waiting} warn={summary.waiting > 0} />
        <Metric
          label="Last seen"
          value={connection.lastSeenMs ? formatRelative(connection.lastSeenMs, nowMs) : "—"}
        />
      </dl>

      {waitingSession?.attention && (
        <div className="relative mx-5 mt-4 rounded-lg border border-warning/25 bg-warning/[0.06] p-3">
          <p className="flex items-start gap-2 text-xs leading-5 text-warning-ink">
            <Hand aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
            <span className="min-w-0">{waitingSession.attention.reason}</span>
          </p>
          <Button
            size="sm"
            variant="outline"
            className="mt-2"
            onClick={() => onOpenSession(waitingSession.id)}
          >
            Open session
          </Button>
        </div>
      )}

      <div className="relative mt-4 flex-1 border-t border-line px-5 pt-3">
        <h3 className="text-eyebrow">Recent events</h3>
        {summary.recentEvents.length ? (
          <ul className="mt-1">
            {summary.recentEvents.map((event) => (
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
          <p className="py-4 text-xs text-muted">
            Nothing reported yet. Events appear here as soon as {meta.label} sends them.
          </p>
        )}
      </div>

      <div className="relative flex items-center justify-between gap-2 border-t border-line px-5 py-3">
        <span className="text-xs text-subtle tabular">
          {summary.total} {summary.total === 1 ? "session" : "sessions"} recorded
        </span>
        <Button variant="ghost" size="sm" onClick={onViewSessions}>
          View sessions <ArrowRight aria-hidden="true" />
        </Button>
      </div>
    </Card>
  );
}

function Metric({
  label,
  value,
  warn = false,
}: {
  label: string;
  value: string | number;
  warn?: boolean;
}) {
  return (
    <div className="bg-surface/90 px-3 py-2.5">
      <dt className="text-2xs text-subtle">{label}</dt>
      <dd
        className={cn("mt-0.5 truncate text-sm font-semibold tabular", warn && "text-warning-ink")}
      >
        {value}
      </dd>
    </div>
  );
}

interface AgentTileProps {
  summary: AgentSummary;
  nowMs: number;
  onSelect: () => void;
}

/** Compact, clickable agent summary for the overview. */
export function AgentTile({ summary, nowMs, onSelect }: AgentTileProps) {
  const { connection, latestEvent } = summary;
  const meta = AGENT_META[connection.agent];
  const line = agentStatusLine(summary);
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-label={`${meta.label}: ${line.text}. ${connectionLabel(connection.status)}. Open Live Agents`}
      className={cn(
        "surface-card group relative flex w-full flex-col gap-3 overflow-hidden rounded-[var(--radius-card)] p-4 text-left transition-[border-color,transform] duration-200 ease-snappy hover:-translate-y-px hover:border-line-strong",
        summary.waiting > 0 && "border-warning/35",
      )}
    >
      <span
        aria-hidden="true"
        className={cn(
          "pointer-events-none absolute inset-x-0 top-0 h-16 bg-linear-to-b to-transparent",
          meta.glow,
        )}
      />
      <span className="relative flex items-center gap-3">
        <AgentIcon agent={connection.agent} />
        <span className="min-w-0 flex-1 truncate text-sm font-semibold">{meta.label}</span>
        {/* Narrow tiles keep the name readable; the state is also in the status line. */}
        <span className="hidden xl:inline-flex">
          <ConnectionBadge status={connection.status} />
        </span>
      </span>
      <span className="relative flex items-center gap-2 text-xs text-muted">
        {line.status ? (
          <StatusDot status={line.status} />
        ) : (
          <span aria-hidden="true" className="size-2 rounded-full bg-subtle/60" />
        )}
        <span className="truncate">{line.text}</span>
      </span>
      <span className="relative flex items-end justify-between gap-3 border-t border-line pt-3">
        <span>
          <span className="block text-2xs text-subtle">Active sessions</span>
          <span className="text-lg font-semibold tabular">{summary.active}</span>
        </span>
        <span className="min-w-0 text-right text-xs text-muted">
          {latestEvent ? (
            <>
              <span className="block truncate">{eventLabel(latestEvent)}</span>
              <span className="text-subtle">{formatRelative(latestEvent.occurredAtMs, nowMs)}</span>
            </>
          ) : (
            <span className="text-subtle">No activity yet</span>
          )}
        </span>
      </span>
    </button>
  );
}
