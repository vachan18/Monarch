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
import type { ActivityEvent, EventKind, Severity } from "../domain/types";
import { formatClock, formatRelative } from "../lib/format";
import { cn } from "../lib/utils";

export const EVENT_LABEL: Record<EventKind, string> = {
  session_started: "Session started",
  activity_started: "Activity started",
  activity_completed: "Activity finished",
  permission_required: "Permission required",
  task_completed: "Task completed",
  agent_error: "Agent error",
  session_ended: "Session ended",
  build_completed: "Build finished",
  test_completed: "Tests finished",
  activity_noted: "Activity",
};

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
  success: "text-green-300 border-success/20 bg-success/[0.08]",
  warning: "text-amber-300 border-warning/25 bg-warning/[0.08]",
  error: "text-red-300 border-error/25 bg-error/[0.08]",
};

interface EventRowProps {
  event: ActivityEvent;
  nowMs: number;
  projectName?: string;
  /** Show the connecting rail used in the timeline. */
  rail?: boolean;
  compact?: boolean;
}

export function EventRow({
  event,
  nowMs,
  projectName,
  rail = false,
  compact = false,
}: EventRowProps) {
  const Icon = EVENT_ICON[event.kind];
  const agent = AGENT_META[event.agent];
  return (
    <li className={cn("group relative flex gap-3", compact ? "py-2" : "py-2.5")}>
      {rail && (
        <span
          aria-hidden="true"
          className="absolute top-9 bottom-[-10px] left-[13px] w-px bg-line group-last:hidden"
        />
      )}
      <span
        aria-hidden="true"
        className={cn(
          "grid size-7 shrink-0 place-items-center rounded-lg border [&_svg]:size-3.5",
          SEVERITY[event.severity],
        )}
      >
        <Icon />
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
          <span>{EVENT_LABEL[event.kind]}</span>
        </p>
      </div>
      <time
        dateTime={new Date(event.occurredAtMs).toISOString()}
        title={new Date(event.occurredAtMs).toLocaleString()}
        className="shrink-0 pt-0.5 text-xs text-subtle tabular"
      >
        {compact ? formatRelative(event.occurredAtMs, nowMs) : formatClock(event.occurredAtMs)}
      </time>
    </li>
  );
}
