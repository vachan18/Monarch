import {
  ArrowUpRight,
  ChevronDown,
  ChevronUp,
  CircleAlert,
  Hand,
  LayoutDashboard,
  WifiOff,
  X,
} from "lucide-react";
import { AnimatePresence, motion, type Variants } from "motion/react";
import type { ReactNode } from "react";
import monarchMark from "../assets/monarch-mark.png";
import { AgentIcon } from "../components/AgentBadge";
import { AGENT_META, STATUS_LABEL } from "../domain/agents";
import { eventLabel } from "../domain/events";
import type { SessionStatus } from "../domain/types";
import { formatDuration, formatRelative } from "../lib/format";
import { cn } from "../lib/utils";
import type { AgentTone, WidgetAgent, WidgetEvent, WidgetModel, WidgetSession } from "./model";

interface WidgetViewProps {
  expanded: boolean;
  model: WidgetModel;
  nowMs: number;
  /** Error from a widget action (expand, hide…), shown in place of the detail line. */
  error: string | null;
  onToggleExpanded: () => void;
  onHide: () => void;
  onOpenDashboard: () => void;
  /** Opens the dashboard on one session (`Session.id`). */
  onOpenSession: (sessionId: string) => void;
  className?: string;
}

/** Shared easing: quick start, soft landing. No springs, so nothing bounces. */
const EASE = [0.2, 0.8, 0.2, 1] as const;

const panel: Variants = {
  hidden: { opacity: 0 },
  shown: { opacity: 1, transition: { duration: 0.18, ease: EASE, staggerChildren: 0.035 } },
  // The window shrinks immediately on collapse, so the exit is only a quick fade.
  exit: { opacity: 0, transition: { duration: 0.08 } },
};

const item: Variants = {
  hidden: { opacity: 0, y: -4 },
  shown: { opacity: 1, y: 0, transition: { duration: 0.2, ease: EASE } },
};

/**
 * Floating widget card. Areas marked `data-tauri-drag-region` move the window; buttons do not.
 * The window is transparent, so the rounded card defines the visible shape. It fills its
 * container: the backend sizes the window (320×64 collapsed, 320×380 expanded).
 *
 * The widget is always on screen, so it avoids infinite animations: only the attention badge
 * pulses, a few times, when a request for input arrives.
 */
export function WidgetView({
  expanded,
  model,
  nowMs,
  error,
  onToggleExpanded,
  onHide,
  onOpenDashboard,
  onOpenSession,
  className,
}: WidgetViewProps) {
  const attention = model.mode === "attention";
  const waitingEntry = model.attention;
  const alert = attention ? undefined : model.alert;
  // The expanded window has a fixed height: cards above the list leave room for fewer rows.
  const visibleRows = attention ? 1 : alert ? 2 : 3;
  const rows = model.sessions.slice(0, visibleRows);
  const hiddenRows = model.sessions.length - rows.length;

  return (
    <div
      data-tauri-drag-region
      data-mode={model.mode}
      className={cn(
        "relative flex h-full w-full cursor-default flex-col overflow-hidden rounded-[18px] border bg-surface/[0.97] text-fg shadow-2xl shadow-black/50 transition-[border-color,box-shadow] duration-300 ease-snappy select-none",
        attention
          ? "border-warning/45 shadow-[0_0_0_1px_rgb(245_158_11/0.12),0_18px_40px_-12px_rgb(0_0_0/0.7)]"
          : model.mode === "offline" || model.mode === "error"
            ? "border-error/30"
            : "border-line-strong",
        className,
      )}
    >
      {/* Static top glow and edge highlight: the glass look without a costly backdrop blur. */}
      <div
        aria-hidden="true"
        className={cn(
          "pointer-events-none absolute inset-x-0 top-0 h-24 bg-linear-to-b to-transparent transition-colors duration-300",
          attention ? "from-warning/[0.08]" : "from-accent/[0.07]",
        )}
      />
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-4 top-0 h-px bg-linear-to-r from-transparent via-white/15 to-transparent"
      />

      <div
        data-tauri-drag-region
        className="relative flex h-[62px] shrink-0 items-center gap-3 px-3"
      >
        <BrandMark mode={model.mode} />
        <div
          data-tauri-drag-region
          className="flex min-w-0 flex-1 flex-col"
          role="status"
          aria-live="polite"
        >
          <span
            data-tauri-drag-region
            className={cn(
              "truncate text-[13px] leading-5 font-semibold transition-colors",
              attention && "text-warning-ink",
            )}
          >
            {model.headline}
          </span>
          <span
            data-tauri-drag-region
            className={cn("truncate text-2xs", error ? "text-error-ink" : "text-muted")}
          >
            {error ?? model.detail}
          </span>
        </div>
        {model.agents.length > 0 && <AgentPips agents={model.agents} />}
        <div className="flex shrink-0 items-center">
          <IconButton label={expanded ? "Collapse" : "Expand"} onClick={onToggleExpanded}>
            {expanded ? <ChevronUp /> : <ChevronDown />}
          </IconButton>
          <IconButton label="Hide widget" onClick={onHide}>
            <X />
          </IconButton>
        </div>
      </div>

      <AnimatePresence initial={false}>
        {expanded && (
          <motion.div
            key="panel"
            data-tauri-drag-region
            variants={panel}
            initial="hidden"
            animate="shown"
            exit="exit"
            className="relative flex min-h-0 flex-1 flex-col gap-2.5 border-t border-line px-3 pt-3 pb-3"
          >
            {model.agents.length > 0 && (
              <motion.ul
                variants={item}
                aria-label="Agents"
                className="grid shrink-0 grid-cols-3 gap-1.5"
              >
                {model.agents.map((agent) => (
                  <AgentTile key={agent.agent} agent={agent} />
                ))}
              </motion.ul>
            )}

            {waitingEntry && (
              <motion.div variants={item} className="shrink-0">
                <AttentionCard
                  entry={waitingEntry}
                  more={model.waiting.length - 1}
                  nowMs={nowMs}
                  onOpen={() => onOpenSession(waitingEntry.session.id)}
                />
              </motion.div>
            )}
            {alert && (
              <motion.div variants={item} className="shrink-0">
                <AlertRow
                  entry={alert}
                  nowMs={nowMs}
                  onOpen={() => onOpenSession(alert.event.sessionId)}
                />
              </motion.div>
            )}

            <motion.section
              variants={item}
              data-tauri-drag-region
              aria-label="Active sessions"
              className="flex min-h-0 flex-1 flex-col gap-1"
            >
              <h2 data-tauri-drag-region className="text-eyebrow px-1">
                {attention ? "Other sessions" : "Active sessions"}
              </h2>
              {rows.length ? (
                <ul data-tauri-drag-region className="flex min-h-0 flex-col overflow-hidden">
                  {rows.map((entry) => (
                    <SessionLine
                      key={entry.session.id}
                      entry={entry}
                      nowMs={nowMs}
                      onOpen={() => onOpenSession(entry.session.id)}
                    />
                  ))}
                  {hiddenRows > 0 && (
                    <li data-tauri-drag-region className="px-1 pt-0.5 text-2xs text-subtle">
                      +{hiddenRows} more in the dashboard
                    </li>
                  )}
                </ul>
              ) : (
                <p
                  data-tauri-drag-region
                  className="grid flex-1 place-items-center rounded-lg border border-dashed border-line text-xs text-subtle"
                >
                  {attention ? "No other active sessions" : "Agent sessions will appear here"}
                </p>
              )}
            </motion.section>

            {!attention && model.latest && (
              <motion.p
                variants={item}
                data-tauri-drag-region
                className="flex shrink-0 items-center gap-2 truncate px-1 text-2xs text-muted"
              >
                <span className="text-subtle">Latest</span>
                <span
                  aria-hidden="true"
                  className={cn(
                    "size-1.5 shrink-0 rounded-full",
                    AGENT_META[model.latest.event.agent].dot,
                  )}
                />
                <span className="min-w-0 flex-1 truncate">{model.latest.event.summary}</span>
                <span className="shrink-0 text-subtle tabular">
                  {formatRelative(model.latest.event.occurredAtMs, nowMs)}
                </span>
              </motion.p>
            )}

            <motion.button
              variants={item}
              type="button"
              onClick={onOpenDashboard}
              className="flex h-8 shrink-0 items-center justify-center gap-2 rounded-lg border border-line bg-elevated/70 text-xs font-medium text-fg transition-[background-color,border-color,transform] duration-150 ease-snappy hover:border-line-strong hover:bg-elevated active:scale-[0.98] [&_svg]:size-3.5"
            >
              <LayoutDashboard aria-hidden="true" />
              Open dashboard
            </motion.button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

/** Monarch mark with a corner badge for the current mode. */
function BrandMark({ mode }: { mode: WidgetModel["mode"] }) {
  return (
    <span data-tauri-drag-region aria-hidden="true" className="relative shrink-0">
      <span
        data-tauri-drag-region
        className="grid size-9 place-items-center rounded-[11px] bg-[#010a33] shadow-[0_0_0_1px_rgb(255_255_255/0.1)_inset,0_4px_14px_-4px_rgb(45_107_245/0.55)]"
      >
        <img
          src={monarchMark}
          alt=""
          draggable={false}
          className="pointer-events-none h-auto w-[22px]"
        />
      </span>
      <AnimatePresence initial={false} mode="popLayout">
        <motion.span
          key={mode}
          initial={{ opacity: 0, scale: 0.5 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0, scale: 0.5 }}
          transition={{ duration: 0.2, ease: EASE }}
          className="absolute -right-1 -bottom-1"
        >
          <ModeBadge mode={mode} />
        </motion.span>
      </AnimatePresence>
    </span>
  );
}

function ModeBadge({ mode }: { mode: WidgetModel["mode"] }) {
  const ring = "ring-2 ring-surface";
  switch (mode) {
    case "attention":
      return (
        <span
          className={cn(
            "relative grid size-4 place-items-center rounded-full bg-warning text-canvas",
            ring,
          )}
        >
          {/* Pulses a few times when the request arrives, then rests. */}
          <span className="absolute inset-0 animate-ping rounded-full bg-warning/60 [animation-iteration-count:3] motion-reduce:hidden" />
          <Hand className="relative size-2.5" strokeWidth={2.5} />
        </span>
      );
    case "offline":
    case "error": {
      const Icon = mode === "offline" ? WifiOff : CircleAlert;
      return (
        <span
          className={cn("grid size-4 place-items-center rounded-full bg-error text-white", ring)}
        >
          <Icon className="size-2.5" strokeWidth={2.5} />
        </span>
      );
    }
    case "active":
      return <span className={cn("block size-2.5 rounded-full bg-success", ring)} />;
    case "loading":
      return (
        <span className={cn("block size-2.5 animate-pulse-soft rounded-full bg-subtle", ring)} />
      );
    case "idle":
      return <span className={cn("block size-2.5 rounded-full bg-subtle", ring)} />;
  }
}

const PIP: Record<AgentTone, string> = {
  attention: "bg-warning",
  active: "",
  idle: "opacity-45",
  off: "bg-transparent ring-1 ring-line-strong ring-inset",
};

/** One dot per agent, always in the same order. The label carries the meaning, not colour. */
function AgentPips({ agents }: { agents: WidgetAgent[] }) {
  const label = agents.map((a) => `${AGENT_META[a.agent].label}: ${a.status}`).join(", ");
  return (
    <span
      data-tauri-drag-region
      role="img"
      aria-label={label}
      title={label}
      className="flex shrink-0 items-center gap-1 rounded-full bg-white/[0.04] px-1.5 py-1"
    >
      {agents.map((a) => (
        <span
          key={a.agent}
          data-tauri-drag-region
          className={cn(
            "size-1.5 rounded-full transition-[background-color,opacity] duration-300",
            a.tone !== "attention" && a.tone !== "off" && AGENT_META[a.agent].dot,
            PIP[a.tone],
          )}
        />
      ))}
    </span>
  );
}

const TILE_STATUS: Record<AgentTone, string> = {
  attention: "text-warning-ink",
  active: "text-success-ink",
  idle: "text-muted",
  off: "text-muted",
};

function AgentTile({ agent }: { agent: WidgetAgent }) {
  const meta = AGENT_META[agent.agent];
  return (
    <li
      data-tauri-drag-region
      className={cn(
        "flex min-w-0 flex-col gap-0.5 rounded-lg border px-2 py-1.5 transition-colors duration-300",
        agent.tone === "attention"
          ? "border-warning/30 bg-warning/[0.06]"
          : agent.tone === "active"
            ? cn(meta.border, "bg-white/[0.03]")
            : "border-line bg-white/[0.015]",
      )}
    >
      <span
        data-tauri-drag-region
        className="flex min-w-0 items-center gap-1.5 text-2xs font-medium text-fg"
      >
        <span
          aria-hidden="true"
          className={cn(
            "size-1.5 shrink-0 rounded-full",
            meta.dot,
            agent.tone === "off" && "opacity-40",
          )}
        />
        <span data-tauri-drag-region className="truncate">
          {meta.short}
        </span>
      </span>
      <span
        data-tauri-drag-region
        className={cn("truncate pl-3 text-2xs leading-3.5", TILE_STATUS[agent.tone])}
      >
        {agent.status}
      </span>
    </li>
  );
}

function AttentionCard({
  entry,
  more,
  nowMs,
  onOpen,
}: {
  entry: WidgetSession;
  more: number;
  nowMs: number;
  onOpen: () => void;
}) {
  const { session, projectName } = entry;
  return (
    <div className="rounded-xl border border-warning/30 bg-warning/[0.07] p-2.5">
      <div className="flex items-center gap-2">
        <AgentIcon agent={session.agent} size="sm" />
        <p className="min-w-0 flex-1 truncate text-xs font-medium">
          {AGENT_META[session.agent].label}
          <span className="text-muted"> · {projectName}</span>
        </p>
        {session.attention && (
          <span className="shrink-0 text-2xs text-subtle tabular">
            {formatRelative(session.attention.sinceMs, nowMs)}
          </span>
        )}
      </div>
      <p className="mt-1.5 line-clamp-2 font-mono text-2xs text-warning-ink/90">
        {session.attention?.reason ?? "The agent is waiting for your input."}
      </p>
      <div className="mt-2 flex items-center gap-2">
        <button
          type="button"
          onClick={onOpen}
          className="flex h-7 items-center gap-1.5 rounded-md bg-warning px-2.5 text-2xs font-semibold text-canvas transition-[background-color,transform] duration-150 ease-snappy hover:bg-warning-ink active:scale-[0.97] [&_svg]:size-3"
        >
          Open session
          <ArrowUpRight aria-hidden="true" />
        </button>
        {/* Monarch cannot answer the agent: the user responds in the agent itself. */}
        <span className="min-w-0 truncate text-2xs text-muted">
          {more > 0 ? `+${more} more waiting` : "Respond in the agent"}
        </span>
      </div>
    </div>
  );
}

function AlertRow({
  entry,
  nowMs,
  onOpen,
}: {
  entry: WidgetEvent;
  nowMs: number;
  onOpen: () => void;
}) {
  const { event, projectName } = entry;
  return (
    <button
      type="button"
      onClick={onOpen}
      className="group flex w-full items-center gap-2.5 rounded-xl border border-error/25 bg-error/[0.07] px-2.5 py-2 text-left transition-colors duration-150 hover:border-error/40 hover:bg-error/[0.1]"
    >
      <CircleAlert aria-hidden="true" className="size-4 shrink-0 text-error-ink" />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-xs font-medium">
          {eventLabel(event)}
          <span className="text-muted"> · {projectName}</span>
        </span>
        <span className="block truncate text-2xs text-muted">{event.summary}</span>
      </span>
      <span className="shrink-0 text-2xs text-subtle tabular">
        {formatRelative(event.occurredAtMs, nowMs)}
      </span>
    </button>
  );
}

/** Static status colours: the always-visible widget skips the dashboard's ping animation. */
const LINE_DOT: Partial<Record<SessionStatus, string>> = {
  running: "bg-success",
  waiting: "bg-warning",
};

function SessionLine({
  entry,
  nowMs,
  onOpen,
}: {
  entry: WidgetSession;
  nowMs: number;
  onOpen: () => void;
}) {
  const { session, projectName } = entry;
  return (
    <li>
      <button
        type="button"
        onClick={onOpen}
        className="group flex w-full items-center gap-2.5 rounded-lg px-1 py-1.5 text-left transition-colors duration-150 hover:bg-white/[0.04]"
      >
        <AgentIcon agent={session.agent} size="sm" />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-xs font-medium">{session.title}</span>
          <span className="flex items-center gap-1.5 truncate text-2xs text-muted">
            <span
              aria-hidden="true"
              className={cn(
                "size-1.5 shrink-0 rounded-full",
                LINE_DOT[session.status] ?? "bg-subtle",
              )}
            />
            {STATUS_LABEL[session.status]} · {projectName}
          </span>
        </span>
        <span className="shrink-0 text-2xs text-subtle tabular group-hover:hidden group-focus-visible:hidden">
          {formatDuration(nowMs - session.startedAtMs)}
        </span>
        <ArrowUpRight
          aria-hidden="true"
          className="hidden size-3.5 shrink-0 text-muted group-hover:block group-focus-visible:block"
        />
      </button>
    </li>
  );
}

function IconButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={onClick}
      className="grid size-7 place-items-center rounded-md text-muted transition-[color,background-color,transform] duration-150 ease-snappy hover:bg-white/[0.07] hover:text-fg active:scale-90 [&_svg]:size-4"
    >
      {children}
    </button>
  );
}
