import type { UnlistenFn } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { DisconnectedBanner, ErrorState, PageSkeleton } from "../components/StateViews";
import { useData } from "../data/DataProvider";
import { useNotificationCenter } from "../data/NotificationCenter";
import { sessionsNeedingAttention } from "../domain/selectors";
import type { Snapshot } from "../domain/types";
import { useNow } from "../hooks/useNow";
import { useSidebarCollapsed } from "../hooks/useSidebarCollapsed";
import { AgentsScreen } from "../screens/AgentsScreen";
import { AnalyticsScreen } from "../screens/AnalyticsScreen";
import { InsightsScreen } from "../screens/InsightsScreen";
import { NotificationsScreen } from "../screens/NotificationsScreen";
import { OverviewScreen } from "../screens/OverviewScreen";
import { ProjectsScreen } from "../screens/ProjectsScreen";
import { SessionsScreen } from "../screens/SessionsScreen";
import { TimelineScreen } from "../screens/TimelineScreen";
import {
  isQuickNavShortcut,
  navItem,
  screenForShortcut,
  type NavParams,
  type Navigate,
  type Screen,
} from "./navigation";
import { QuickNav } from "./QuickNav";
import { Sidebar } from "./Sidebar";
import { TopBar } from "./TopBar";

export interface ScreenProps {
  snapshot: Snapshot;
  nowMs: number;
  navigate: Navigate;
  params: NavParams;
}

interface AppShellProps {
  /** Settings render independently of activity data (they work even if loading fails). */
  settings: (params: NavParams) => ReactNode;
  previewControls?: ReactNode;
  initialScreen?: Screen;
  /** Desktop only: requests from the widget to open a session (`SettingsClient.onNavigate`). */
  onSessionRequest?: (handler: (sessionId: string) => void) => Promise<UnlistenFn>;
}

export function AppShell({
  settings,
  previewControls,
  initialScreen = "overview",
  onSessionRequest,
}: AppShellProps) {
  const { state, sourceKind, reload } = useData();
  const nowMs = useNow();
  const [route, setRoute] = useState<{ screen: Screen; params: NavParams }>({
    screen: initialScreen,
    params: {},
  });

  const [quickNavOpen, setQuickNavOpen] = useState(false);
  const [sidebarCollapsed, toggleSidebar] = useSidebarCollapsed();

  const navigate = useCallback<Navigate>((screen, params = {}) => setRoute({ screen, params }), []);
  const notifications = useNotificationCenter();

  // Clicking a Windows notification opens the dashboard on that notification.
  const notificationClient = notifications.client;
  useEffect(() => {
    if (!notificationClient) return;
    return subscribe(
      notificationClient.onActivated((id) =>
        navigate("notifications", { notificationId: String(id) }),
      ),
    );
  }, [notificationClient, navigate]);

  // The widget's attention action opens the dashboard on the waiting session.
  useEffect(() => {
    if (!onSessionRequest) return;
    return subscribe(onSessionRequest((sessionId) => navigate("sessions", { sessionId })));
  }, [onSessionRequest, navigate]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isQuickNavShortcut(event)) {
        event.preventDefault();
        setQuickNavOpen((open) => !open);
        return;
      }
      const screen = screenForShortcut(event);
      if (screen) {
        event.preventDefault();
        navigate(screen);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate]);

  useEffect(() => {
    document.title = `${navItem(route.screen).label} · Monarch`;
  }, [route.screen]);

  const snapshot = state.status === "ready" ? state.snapshot : null;
  const attention = snapshot ? sessionsNeedingAttention(snapshot.sessions).length : 0;
  const unread = notifications.unread;

  return (
    <div className="app-backdrop flex h-screen overflow-hidden text-fg">
      <a
        href="#main"
        className="sr-only z-50 rounded-md bg-accent px-3 py-2 text-sm text-white focus:not-sr-only focus:fixed focus:top-3 focus:left-3"
      >
        Skip to content
      </a>
      <Sidebar
        current={route.screen}
        onNavigate={navigate}
        collapsed={sidebarCollapsed}
        onToggleCollapsed={toggleSidebar}
        counts={{
          agents: { value: attention, tone: "warning" },
          notifications: { value: unread, tone: "accent" },
        }}
      />
      {/* One scroll container, so content passes beneath the translucent top bar. */}
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto [scrollbar-gutter:stable]">
        <TopBar
          screen={route.screen}
          state={state}
          preview={sourceKind === "preview"}
          unread={unread}
          onNavigate={navigate}
          onOpenQuickNav={() => setQuickNavOpen(true)}
          previewControls={previewControls}
        />
        <main id="main" tabIndex={-1} className="flex-1 focus:outline-none">
          <div className="mx-auto flex w-full max-w-[1360px] flex-col gap-6 px-5 py-6 lg:px-8 lg:py-8">
            {state.status === "ready" &&
              state.link === "offline" &&
              route.screen !== "settings" &&
              route.screen !== "insights" && <DisconnectedBanner onRetry={reload} />}
            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={route.screen}
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -4 }}
                transition={{ duration: 0.16, ease: "easeOut" }}
                className="stagger-children flex flex-col gap-6"
              >
                {route.screen === "settings" ? (
                  settings(route.params)
                ) : route.screen === "insights" ? (
                  // Reads the backend directly, independent of the activity data source.
                  <InsightsScreen navigate={navigate} />
                ) : state.status === "loading" ? (
                  <PageSkeleton />
                ) : state.status === "error" ? (
                  <ErrorState message={state.message} onRetry={reload} />
                ) : (
                  <ActiveScreen
                    screen={route.screen}
                    snapshot={state.snapshot}
                    nowMs={nowMs}
                    navigate={navigate}
                    params={route.params}
                  />
                )}
              </motion.div>
            </AnimatePresence>
          </div>
        </main>
      </div>
      <QuickNav open={quickNavOpen} onOpenChange={setQuickNavOpen} onNavigate={navigate} />
    </div>
  );
}

/**
 * Effect cleanup for an async Tauri listener: unsubscribes even when the effect is torn down
 * before the listener is registered. A listener that fails to register only loses the
 * navigation; the window itself is still shown by the backend.
 */
function subscribe(pending: Promise<UnlistenFn>): () => void {
  let disposed = false;
  let unlisten: UnlistenFn | undefined;
  pending
    .then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    })
    .catch(() => {});
  return () => {
    disposed = true;
    unlisten?.();
  };
}

function ActiveScreen({
  screen,
  ...props
}: ScreenProps & { screen: Exclude<Screen, "settings" | "insights"> }) {
  switch (screen) {
    case "overview":
      return <OverviewScreen {...props} />;
    case "agents":
      return <AgentsScreen {...props} />;
    case "sessions":
      // Keyed so a link to a session, agent or project re-applies even when Sessions is open.
      return (
        <SessionsScreen
          key={[props.params.sessionId, props.params.agent, props.params.projectId].join("|")}
          {...props}
        />
      );
    case "timeline":
      return (
        <TimelineScreen
          key={[props.params.sessionId, props.params.projectId].join("|")}
          {...props}
        />
      );
    case "projects":
      return <ProjectsScreen {...props} />;
    case "analytics":
      return <AnalyticsScreen {...props} />;
    case "notifications":
      // Keyed so a notification click re-focuses the screen even when it is already open.
      return <NotificationsScreen key={props.params.notificationId ?? "all"} {...props} />;
  }
}
