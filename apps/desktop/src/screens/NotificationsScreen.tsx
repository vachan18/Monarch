import {
  BellOff,
  Check,
  CheckCheck,
  CheckCircle2,
  CircleX,
  Eye,
  Hand,
  Info,
  Sparkles,
  Trash2,
  X,
  type LucideIcon,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { ToggleGroup } from "radix-ui";
import { useEffect, useRef, useState, type Ref } from "react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { PageHeader } from "../components/PageHeader";
import { EmptyState, ErrorState, PageSkeleton } from "../components/StateViews";
import { SummaryPanel } from "../components/SummaryPanel";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Dialog, DialogClose, DialogContent } from "../components/ui/dialog";
import { Tooltip } from "../components/ui/tooltip";
import { useInsightsClient } from "../data/InsightsContext";
import { useNotificationCenter } from "../data/NotificationCenter";
import { AGENT_META } from "../domain/agents";
import {
  filterNotifications,
  groupNotificationsByDay,
  NOTIFICATION_VIEWS,
  notificationCounts,
  type NotificationView,
} from "../domain/selectors";
import type { AppNotification, NotificationKind, Session } from "../domain/types";
import {
  basename,
  formatClock,
  formatDateTime,
  formatDayHeading,
  formatRelative,
} from "../lib/format";
import { PRIORITY_LABEL } from "../lib/notifications";
import { cn } from "../lib/utils";

const KIND: Record<NotificationKind, { icon: LucideIcon; className: string }> = {
  attention: { icon: Hand, className: "border-warning/25 bg-warning/12 text-warning" },
  completed: { icon: CheckCircle2, className: "border-success/25 bg-success/10 text-success-ink" },
  failed: { icon: CircleX, className: "border-error/25 bg-error/10 text-error-ink" },
  info: { icon: Info, className: "border-accent/25 bg-accent/10 text-accent-strong" },
};

/** Priority rail on the item's leading edge; unknown priority (preview data) gets none. */
const PRIORITY_RAIL = {
  low: "bg-white/10",
  normal: "bg-accent/50",
  high: "bg-warning/80",
  critical: "bg-error",
} as const;

const PRIORITY_TONE = {
  low: "neutral",
  normal: "neutral",
  high: "warning",
  critical: "error",
} as const;

const VIEW_LABEL: Record<NotificationView, string> = {
  all: "All",
  unread: "Unread",
  attention: "Needs input",
  completed: "Completed",
  failed: "Errors",
  important: "Important",
  info: "Info",
};

const EMPTY_TITLE: Record<NotificationView, string> = {
  all: "No notifications",
  unread: "No unread notifications",
  attention: "Nothing needs your input",
  completed: "No completions",
  failed: "No errors",
  important: "No high-priority alerts",
  info: "No informational updates",
};

export function NotificationsScreen({ snapshot, nowMs, navigate, params }: ScreenProps) {
  const center = useNotificationCenter();
  const [view, setView] = useState<NotificationView>("all");
  const [expanded, setExpanded] = useState<string | undefined>(params.notificationId);
  const [confirmClear, setConfirmClear] = useState(false);
  const focusedRef = useRef<HTMLLIElement | null>(null);

  // A notification click opens this screen on that entry; bring it into view once loaded.
  const focusId = params.notificationId;
  const focusedLoaded = center.items.some((n) => n.id === focusId);
  useEffect(() => {
    if (focusId && focusedLoaded) focusedRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [focusId, focusedLoaded]);

  if (center.status === "loading") return <PageSkeleton />;
  if (center.status === "error" && !center.items.length) {
    return <ErrorState message={center.error ?? "Could not load notifications"} />;
  }

  const counts = notificationCounts(center.items);
  const groups = groupNotificationsByDay(filterNotifications(center.items, view));
  const unread = center.unread;
  const sessionFor = (id?: string): Session | undefined =>
    id ? snapshot.sessions.find((s) => s.sourceId === id || s.id === id) : undefined;

  return (
    <>
      <PageHeader
        title="Notifications"
        description={unread ? `${unread} unread` : "You’re all caught up"}
        actions={
          <>
            <Button size="sm" variant="outline" disabled={!unread} onClick={center.markAllRead}>
              <CheckCheck aria-hidden="true" /> Mark all read
            </Button>
            {center.clear && (
              <Button
                size="sm"
                variant="ghost"
                disabled={!center.items.length}
                onClick={() => setConfirmClear(true)}
              >
                <Trash2 aria-hidden="true" /> Clear
              </Button>
            )}
          </>
        }
      />

      {center.error && (
        <p
          role="alert"
          className="rounded-lg border border-error/25 bg-error/[0.06] px-3 py-2 text-sm text-error-ink"
        >
          {center.error}
        </p>
      )}

      <ToggleGroup.Root
        type="single"
        aria-label="Show"
        value={view}
        onValueChange={(next) => next && setView(next as NotificationView)}
        className="-mb-2 flex flex-wrap gap-1.5"
      >
        {NOTIFICATION_VIEWS.map((v) => (
          <ToggleGroup.Item
            key={v}
            value={v}
            aria-label={`${VIEW_LABEL[v]}, ${counts[v]}`}
            className="inline-flex h-8 items-center gap-2 rounded-full border border-line bg-white/[0.02] px-3 text-xs font-medium text-muted transition-colors hover:border-line-strong hover:text-fg data-[state=on]:border-accent/40 data-[state=on]:bg-accent/12 data-[state=on]:text-fg"
          >
            {VIEW_LABEL[v]}
            <span
              aria-hidden="true"
              className="min-w-4 rounded-full bg-white/[0.06] px-1.5 text-[10px] leading-4 text-muted tabular"
            >
              {counts[v]}
            </span>
          </ToggleGroup.Item>
        ))}
      </ToggleGroup.Root>

      <Card className="overflow-hidden">
        {groups.length ? (
          <ul aria-label="Notifications">
            {groups.map((group) => {
              const heading = formatDayHeading(group.dayMs, nowMs);
              return (
                <li key={group.dayMs} className="border-b border-line last:border-b-0">
                  <h2 className="text-eyebrow sticky top-0 border-b border-line bg-surface/80 px-5 py-2">
                    {heading}
                  </h2>
                  <ul aria-label={heading} className="divide-y divide-line">
                    <AnimatePresence initial={false}>
                      {group.items.map((n) => (
                        <NotificationItem
                          key={n.id}
                          notification={n}
                          session={sessionFor(n.sessionId)}
                          nowMs={nowMs}
                          live={center.live}
                          focused={n.id === focusId}
                          expanded={expanded === n.id}
                          itemRef={n.id === focusId ? focusedRef : undefined}
                          onToggle={() => {
                            setExpanded((current) => (current === n.id ? undefined : n.id));
                            if (!n.read) center.markRead(n.id);
                          }}
                          onView={() => {
                            center.markRead(n.id);
                            navigate("sessions", { sessionId: n.sessionId });
                          }}
                          onMarkRead={() => center.markRead(n.id, !n.read)}
                          onDismiss={() => center.dismiss(n.id)}
                        />
                      ))}
                    </AnimatePresence>
                  </ul>
                </li>
              );
            })}
          </ul>
        ) : (
          <EmptyState
            icon={BellOff}
            title={EMPTY_TITLE[view]}
            description="Completions, failures and permission requests from your agents show up here."
          />
        )}
      </Card>

      {center.clear && (
        <Dialog open={confirmClear} onOpenChange={setConfirmClear}>
          <DialogContent
            title="Clear notification history?"
            description={`This permanently deletes ${center.items.length === 1 ? "the notification" : `all ${center.items.length} notifications`} stored on this PC. Your agents and their sessions are not affected.`}
          >
            <div className="mt-5 flex justify-end gap-2">
              <DialogClose asChild>
                <Button size="sm" variant="ghost">
                  Cancel
                </Button>
              </DialogClose>
              <Button
                size="sm"
                variant="danger"
                onClick={() => {
                  setConfirmClear(false);
                  center.clear?.();
                }}
              >
                <Trash2 aria-hidden="true" /> Clear history
              </Button>
            </div>
          </DialogContent>
        </Dialog>
      )}
    </>
  );
}

interface NotificationItemProps {
  notification: AppNotification;
  session?: Session;
  nowMs: number;
  live: boolean;
  focused: boolean;
  expanded: boolean;
  itemRef?: Ref<HTMLLIElement>;
  onToggle: () => void;
  onView: () => void;
  onMarkRead: () => void;
  onDismiss: () => void;
}

function NotificationItem({
  notification: n,
  session,
  nowMs,
  live,
  focused,
  expanded,
  itemRef,
  onToggle,
  onView,
  onMarkRead,
  onDismiss,
}: NotificationItemProps) {
  const { icon: Icon, className } = KIND[n.kind];
  const detailsId = `notification-details-${n.id}`;
  return (
    <motion.li
      ref={itemRef}
      layout="position"
      // The list's AnimatePresence skips the first render, so only new arrivals slide in.
      initial={{ opacity: 0, y: -6 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, height: 0 }}
      transition={{ duration: 0.18, ease: "easeOut" }}
      aria-current={focused ? "true" : undefined}
      className={cn(
        "group relative flex items-start gap-3 px-5 py-4 transition-colors hover:bg-white/[0.015]",
        !n.read && "bg-accent/[0.035]",
        focused && "ring-1 ring-accent/50 ring-inset",
      )}
    >
      {n.priority && (
        <span
          aria-hidden="true"
          className={cn(
            "absolute top-3 bottom-3 left-0 w-[3px] rounded-r-full",
            PRIORITY_RAIL[n.priority],
          )}
        />
      )}
      <span className={cn("grid size-8 shrink-0 place-items-center rounded-lg border", className)}>
        <Icon aria-hidden="true" className="size-4" />
      </span>
      <div className="min-w-0 flex-1">
        <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm font-medium text-fg">
          {!n.read && (
            <>
              <span aria-hidden="true" className="size-1.5 rounded-full bg-accent-strong" />
              <span className="sr-only">Unread:</span>
            </>
          )}
          <span className={cn(n.read && "text-fg/85")}>{n.title}</span>
          {n.priority && (n.priority === "high" || n.priority === "critical") ? (
            <Badge tone={PRIORITY_TONE[n.priority]}>{PRIORITY_LABEL[n.priority]}</Badge>
          ) : (
            n.priority && <span className="sr-only">Priority: {PRIORITY_LABEL[n.priority]}</span>
          )}
          {n.categoryLabel && n.categoryLabel !== n.title && (
            <span className="text-[11px] font-normal text-subtle">{n.categoryLabel}</span>
          )}
        </p>
        <p className="mt-0.5 text-xs leading-5 text-muted">{n.body}</p>
        <NotificationContext notification={n} />
        <p className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-subtle">
          {n.agent && (
            <span className="inline-flex items-center gap-1.5 text-muted">
              <AgentIcon
                agent={n.agent}
                size="sm"
                className="size-4 rounded-[4px] [&_svg]:size-2.5"
              />
              {AGENT_META[n.agent].label}
            </span>
          )}
          {session && <span>· {session.title}</span>}
          {!session && n.sessionId && (
            <span className="font-mono">· {n.sessionId.slice(0, 8)}</span>
          )}
          {n.workspace && <span>· {basename(n.workspace)}</span>}
          <span>·</span>
          <time
            dateTime={new Date(n.createdAtMs).toISOString()}
            title={formatDateTime(n.createdAtMs)}
          >
            {formatRelative(n.createdAtMs, nowMs)} · {formatClock(n.createdAtMs)}
          </time>
        </p>
        {expanded && live && <SessionDetails id={detailsId} notification={n} />}
      </div>
      <div className="flex shrink-0 items-center gap-1">
        {n.sessionId &&
          (live ? (
            <Button
              size="sm"
              variant="ghost"
              aria-expanded={expanded}
              aria-controls={expanded ? detailsId : undefined}
              onClick={onToggle}
            >
              {expanded ? "Hide session" : "Session"}
            </Button>
          ) : (
            <Button size="sm" variant="ghost" onClick={onView}>
              View
            </Button>
          ))}
        <Tooltip label={n.read ? "Mark unread" : "Mark read"}>
          <Button
            size="icon-sm"
            variant="ghost"
            aria-label={n.read ? "Mark unread" : "Mark read"}
            onClick={onMarkRead}
          >
            {n.read ? (
              <span aria-hidden="true" className="size-2 rounded-full border border-current" />
            ) : (
              <Check aria-hidden="true" />
            )}
          </Button>
        </Tooltip>
        <Tooltip label="Dismiss">
          <Button
            size="icon-sm"
            variant="ghost"
            aria-label={`Dismiss: ${n.title}`}
            onClick={onDismiss}
          >
            <X aria-hidden="true" />
          </Button>
        </Tooltip>
      </div>
    </motion.li>
  );
}

/** Context added after the alert: observed steps (facts) and, if enabled, an AI reading. */
function NotificationContext({ notification: n }: { notification: AppNotification }) {
  if (!n.observedContext && !n.aiContext) return null;
  return (
    <div className="mt-2 flex flex-col gap-1 border-l border-line pl-3 text-xs leading-5">
      {n.observedContext && (
        <p className="text-muted">
          <span className="mr-1.5 inline-flex items-center gap-1 text-subtle">
            <Eye aria-hidden="true" className="size-3" />
            Observed:
          </span>
          {n.observedContext}
        </p>
      )}
      {n.aiContext && (
        <p className="text-muted">
          <span className="mr-1.5 inline-flex items-center gap-1 text-accent-strong">
            <Sparkles aria-hidden="true" className="size-3" />
            AI interpretation:
          </span>
          {n.aiContext}
        </p>
      )}
    </div>
  );
}

/** The session a notification came from. Monarch only points to it: approvals happen there. */
function SessionDetails({ id, notification: n }: { id: string; notification: AppNotification }) {
  const insights = useInsightsClient();
  const agent = n.agent ? AGENT_META[n.agent].label : "the agent";
  return (
    <div id={id} className="mt-3 rounded-lg border border-line bg-canvas/50 p-3 text-xs">
      {n.kind === "attention" && (
        <p className="mb-2 font-medium text-warning">
          Switch to {agent} to approve, deny or answer. Monarch never responds on your behalf, and
          dismissing this notification does not answer the agent.
        </p>
      )}
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-muted">
        <dt className="text-subtle">Agent</dt>
        <dd>{agent}</dd>
        {n.workspace && (
          <>
            <dt className="text-subtle">Workspace</dt>
            <dd className="font-mono break-all">{n.workspace}</dd>
          </>
        )}
        <dt className="text-subtle">Session</dt>
        <dd className="font-mono break-all">{n.sessionId}</dd>
      </dl>
      {insights && n.agent && n.sessionId && (
        <div className="mt-3 border-t border-line pt-3">
          <SummaryPanel
            client={insights}
            scope={{ kind: "session", agent: n.agent, sessionId: n.sessionId }}
          />
        </div>
      )}
    </div>
  );
}
