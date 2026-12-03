import { Clock, FileCode2, GitBranch, Hand, Wrench } from "lucide-react";
import { motion } from "motion/react";
import { AGENT_META } from "../domain/agents";
import type { Session } from "../domain/types";
import { formatDuration, formatRelative } from "../lib/format";
import { cn } from "../lib/utils";
import { AgentIcon } from "./AgentBadge";
import { StatusBadge } from "./StatusIndicator";

interface SessionCardProps {
  session: Session;
  projectName: string;
  nowMs: number;
  selected?: boolean;
  onSelect?: (id: string) => void;
}

/** Live session summary. Clicking (or Enter/Space) selects it. */
export function SessionCard({ session, projectName, nowMs, selected, onSelect }: SessionCardProps) {
  const end = session.endedAtMs ?? nowMs;
  const waiting = session.status === "waiting";
  return (
    <motion.button
      layout="position"
      type="button"
      aria-pressed={onSelect ? selected : undefined}
      onClick={() => onSelect?.(session.id)}
      className={cn(
        "flex w-full flex-col gap-3 rounded-xl border bg-surface/60 p-4 text-left transition-colors hover:border-line-strong hover:bg-surface",
        selected ? "border-accent/50 bg-accent/[0.05]" : "border-line",
        waiting && !selected && "border-warning/35",
      )}
    >
      <div className="flex w-full items-start gap-3">
        <AgentIcon agent={session.agent} />
        <div className="min-w-0 flex-1">
          <p className="truncate text-sm font-medium text-fg">{session.title}</p>
          <p className="mt-0.5 truncate text-xs text-muted">
            {AGENT_META[session.agent].label} · {projectName}
          </p>
        </div>
        <StatusBadge status={session.status} />
      </div>

      {waiting && session.attention && (
        <p className="flex items-start gap-2 rounded-lg border border-warning/20 bg-warning/[0.07] px-3 py-2 text-xs leading-5 text-amber-200">
          <Hand aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
          {session.attention.reason}
        </p>
      )}

      <div className="flex w-full flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
        <span className="inline-flex items-center gap-1.5 tabular">
          <Clock aria-hidden="true" className="size-3.5 text-subtle" />
          {formatDuration(end - session.startedAtMs)}
        </span>
        {session.currentTool && session.status === "running" && (
          <span className="inline-flex items-center gap-1.5">
            <Wrench aria-hidden="true" className="size-3.5 text-subtle" />
            <span className="font-mono text-[11px]">{session.currentTool}</span>
          </span>
        )}
        {session.filesChanged !== undefined && (
          <span className="inline-flex items-center gap-1.5 tabular">
            <FileCode2 aria-hidden="true" className="size-3.5 text-subtle" />
            {session.filesChanged} files
          </span>
        )}
        {session.branch && (
          <span className="inline-flex min-w-0 items-center gap-1.5">
            <GitBranch aria-hidden="true" className="size-3.5 shrink-0 text-subtle" />
            <span className="truncate font-mono text-[11px]">{session.branch}</span>
          </span>
        )}
        <span className="ml-auto text-subtle">{formatRelative(session.lastActivityMs, nowMs)}</span>
      </div>
    </motion.button>
  );
}
