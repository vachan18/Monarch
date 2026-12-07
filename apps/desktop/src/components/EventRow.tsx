import {
  CheckCircle2,
  CircleAlert,
  CircleStop,
  CirclePlay,
  FlaskConical,
  Hammer,
  Info,
  ShieldQuestion,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import { AGENT_META } from "../domain/agents";
import { eventLabel } from "../domain/events";
import type { ActivityEvent, EventKind, Severity } from "../domain/types";
import { formatClock, formatRelative } from "../lib/format";
import { cn } from "../lib/utils";

const EVENT_ICON: Record<EventKind, LucideIcon> = {
  session_started: CirclePlay,
  activity_started: Wrench,
  activity_completed: Wrench,
  permission_required: ShieldQuestion,
  task_completed: CheckCircle2,
  agent_error: CircleAlert,
  session_ended: CircleStop,
  build_completed: Hammer,
  test_completed: FlaskConical,
  activity_noted: Info,
};

const SEVERITY: Record<Severity, string> = {
  info: "text-muted border-line bg-white/[0.03]",
  success: "text-success-ink border-success/20 bg-success/[0.08]",
  warning: "text-warning-ink border-warning/25 bg-warning/[0.08]",
  error: "text-error-ink border-error/25 bg-error/[0.08]",
};

interface EventRowProps {
  event: ActivityEvent;
  nowMs: number;
  projectName?: string;
  /** Show the connecting rail used in the timeline. */
  rail?: boolean;
  compact?: boolean;
  /** Timeline layout: clock time in a leading column instead of at the end. */
  leadingTime?: boolean;
  /** Session reference; with `onOpenSession` it becomes a link to that session. */
  sessionLabel?: string;
  onOpenSession?: (sessionId: string) => void;
}

export function EventRow({
  event,
  nowMs,
  projectName,
  rail = false,
  compact = false,
  leadingTime = false,
  sessionLabel,
  onOpenSession,
}: EventRowProps) {
  const Icon = EVENT_ICON[event.kind];
  const agent = AGENT_META[event.agent];
  const time = (
    <time
      dateTime={new Date(event.occurredAtMs).toISOString()}
      title={new Date(event.occurredAtMs).toLocaleString()}
      className={cn(
        "shrink-0 text-xs text-subtle tabular",
        leadingTime ? "w-16 pt-1 font-mono text-2xs leading-5 whitespace-nowrap" : "pt-0.5",
      )}
    >
      {compact ? formatRelative(event.occurredAtMs, nowMs) : formatClock(event.occurredAtMs)}
    </time>
  );
  return (
    <li className={cn("group relative flex gap-3", compact ? "py-2" : "py-2.5")}>
      {leadingTime && time}
      <span className="relative flex shrink-0 flex-col items-center">
        <span
          aria-hidden="true"
          className={cn(
            "grid size-7 place-items-center rounded-lg border [&_svg]:size-3.5",
            SEVERITY[event.severity],
          )}
        >
          <Icon />
        </span>
        {rail && (
          <span
            aria-hidden="true"
            className="absolute top-8 bottom-[-14px] left-1/2 w-px -translate-x-1/2 bg-line-strong group-last:hidden"
          />
        )}
      </span>
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm text-fg">
          {event.toolName && (
            <span className="mr-1.5 rounded bg-white/[0.06] px-1.5 py-px font-mono text-[11px] text-muted">
              {event.toolName}
            </span>
          )}
          {event.summary}
        </p>
        <p className="mt-0.5 flex flex-wrap items-center gap-x-1.5 text-xs text-muted">
          <span className={cn("font-medium", agent.text)}>{agent.short}</span>
          {projectName && (
            <>
              <span aria-hidden="true">·</span>
              <span>{projectName}</span>
            </>
          )}
          <span aria-hidden="true">·</span>
          <span>{eventLabel(event)}</span>
          {sessionLabel && (
            <>
              <span aria-hidden="true">·</span>
              {onOpenSession ? (
                <button
                  type="button"
                  onClick={() => onOpenSession(event.sessionId)}
                  className="max-w-64 truncate rounded text-accent-strong underline-offset-2 hover:underline"
                >
                  {sessionLabel}
                </button>
              ) : (
                <span className="max-w-64 truncate">{sessionLabel}</span>
              )}
            </>
          )}
        </p>
      </div>
      {!leadingTime && time}
    </li>
  );
}
