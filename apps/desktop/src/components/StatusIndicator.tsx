import { STATUS_LABEL } from "../domain/agents";
import type { ConnectionStatus, SessionStatus } from "../domain/types";
import { cn } from "../lib/utils";
import { Badge } from "./ui/badge";

const DOT: Record<SessionStatus, string> = {
  running: "bg-success",
  waiting: "bg-warning",
  idle: "bg-subtle",
  completed: "bg-accent-strong",
  failed: "bg-error",
  interrupted: "bg-warning",
  disconnected: "bg-subtle",
};

/**
 * Small status dot. Live states pulse a few times when they appear or change, then rest: an
 * endless pulse keeps the GPU busy, even while the window is hidden in the tray. Decorative:
 * pair with a text label.
 */
export function StatusDot({ status, className }: { status: SessionStatus; className?: string }) {
  const live = status === "running" || status === "waiting";
  return (
    <span aria-hidden="true" className={cn("relative inline-flex size-2 shrink-0", className)}>
      {live && (
        <span
          key={status}
          className={cn(
            "absolute inset-0 animate-ping rounded-full opacity-40 [animation-iteration-count:3] motion-reduce:hidden",
            DOT[status],
          )}
          style={{ animationDuration: "2s" }}
        />
      )}
      <span className={cn("relative inline-flex size-2 rounded-full", DOT[status])} />
    </span>
  );
}

const TONE = {
  running: "success",
  waiting: "warning",
  idle: "neutral",
  completed: "accent",
  failed: "error",
  interrupted: "neutral",
  disconnected: "neutral",
} as const;

export function StatusBadge({ status }: { status: SessionStatus }) {
  return (
    <Badge tone={TONE[status]}>
      <StatusDot status={status} />
      {STATUS_LABEL[status]}
    </Badge>
  );
}

const CONNECTION: Record<
  ConnectionStatus,
  { label: string; tone: "success" | "error" | "neutral" }
> = {
  connected: { label: "Connected", tone: "success" },
  disconnected: { label: "Disconnected", tone: "error" },
  idle: { label: "Idle", tone: "neutral" },
  not_seen: { label: "No events yet", tone: "neutral" },
  not_configured: { label: "Not set up", tone: "neutral" },
};

export function connectionLabel(status: ConnectionStatus): string {
  return CONNECTION[status].label;
}

export function ConnectionBadge({ status }: { status: ConnectionStatus }) {
  const { label, tone } = CONNECTION[status];
  return (
    <Badge tone={tone}>
      <span
        aria-hidden="true"
        className={cn(
          "size-1.5 rounded-full",
          tone === "success" ? "bg-success" : tone === "error" ? "bg-error" : "bg-subtle",
        )}
      />
      {label}
    </Badge>
  );
}
