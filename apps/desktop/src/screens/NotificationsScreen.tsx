import {
  BellOff,
  CheckCheck,
  CheckCircle2,
  CircleX,
  Hand,
  Info,
  X,
  type LucideIcon,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import type { ScreenProps } from "../app/AppShell";
import { PageHeader } from "../components/PageHeader";
import { EmptyState } from "../components/StateViews";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { Tooltip } from "../components/ui/tooltip";
import { useData } from "../data/DataProvider";
import { AGENT_META } from "../domain/agents";
import { filterNotifications, type NotificationView } from "../domain/selectors";
import type { NotificationKind } from "../domain/types";
import { formatRelative } from "../lib/format";
import { cn } from "../lib/utils";

const KIND: Record<NotificationKind, { icon: LucideIcon; className: string }> = {
  attention: { icon: Hand, className: "bg-warning/12 text-warning" },
  completed: { icon: CheckCircle2, className: "bg-success/12 text-success" },
  failed: { icon: CircleX, className: "bg-error/12 text-red-400" },
  info: { icon: Info, className: "bg-accent/12 text-accent-strong" },
};

export function NotificationsScreen({ snapshot, nowMs, navigate }: ScreenProps) {
  const { markNotificationRead, markAllNotificationsRead, dismissNotification } = useData();
  const [view, setView] = useState<NotificationView>("all");
  const list = filterNotifications(snapshot.notifications, view);
  const unread = snapshot.notifications.filter((n) => !n.read).length;

  return (
    <>
      <PageHeader
        title="Notifications"
        description={unread ? `${unread} unread` : "You’re all caught up"}
        actions={
          <>
            <Segmented
              label="Show"
              value={view}
              onChange={setView}
              options={[
                { value: "all", label: "All" },
                { value: "unread", label: "Unread" },
                { value: "attention", label: "Needs input" },
              ]}
            />
            <Button
              size="sm"
              variant="outline"
              disabled={!unread}
              onClick={markAllNotificationsRead}
            >
              <CheckCheck aria-hidden="true" /> Mark all read
            </Button>
          </>
        }
      />

      <Card className="overflow-hidden">
        {list.length ? (
          <ul aria-label="Notifications" className="divide-y divide-line">
            <AnimatePresence initial={false}>
              {list.map((n) => {
                const { icon: Icon, className } = KIND[n.kind];
                return (
                  <motion.li
                    key={n.id}
                    layout
                    exit={{ opacity: 0, height: 0 }}
                    transition={{ duration: 0.18 }}
                    className={cn(
                      "group flex items-start gap-3 px-5 py-4",
                      !n.read && "bg-accent/[0.03]",
                    )}
                  >
                    <span
                      className={cn(
                        "grid size-8 shrink-0 place-items-center rounded-lg",
                        className,
                      )}
                    >
                      <Icon aria-hidden="true" className="size-4" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="flex items-center gap-2 text-sm font-medium text-fg">
                        {!n.read && (
                          <>
                            <span
                              aria-hidden="true"
                              className="size-1.5 rounded-full bg-accent-strong"
                            />
                            <span className="sr-only">Unread:</span>
                          </>
                        )}
                        {n.title}
                      </p>
                      <p className="mt-0.5 text-xs leading-5 text-muted">{n.body}</p>
                      <p className="mt-1 text-[11px] text-subtle">
                        {n.agent && `${AGENT_META[n.agent].label} · `}
                        {formatRelative(n.createdAtMs, nowMs)}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      {n.sessionId && (
                        <Button
                          size="sm"
                          variant="ghost"
                          onClick={() => {
                            markNotificationRead(n.id);
                            navigate("agents", { sessionId: n.sessionId });
                          }}
                        >
                          View
                        </Button>
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => markNotificationRead(n.id, !n.read)}
                      >
                        {n.read ? "Mark unread" : "Mark read"}
                      </Button>
                      <Tooltip label="Dismiss">
                        <Button
                          size="icon-sm"
                          variant="ghost"
                          aria-label={`Dismiss: ${n.title}`}
                          onClick={() => dismissNotification(n.id)}
                        >
                          <X aria-hidden="true" />
                        </Button>
                      </Tooltip>
                    </div>
                  </motion.li>
                );
              })}
            </AnimatePresence>
          </ul>
        ) : (
          <EmptyState
            icon={BellOff}
            title={
              view === "all"
                ? "No notifications"
                : view === "unread"
                  ? "No unread notifications"
                  : "Nothing needs your input"
            }
            description="Completions, failures and permission requests from your agents show up here."
          />
        )}
      </Card>
    </>
  );
}
