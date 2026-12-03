import {
  createContext,
  use,
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import type { AppNotification, Session } from "../domain/types";
import type { DataSource, SourceUpdate } from "./source";

export type DataState = { status: "loading" } | SourceUpdate;

interface DataContextValue {
  state: DataState;
  sourceKind: DataSource["kind"];
  reload: () => void;
  markNotificationRead: (id: string, read?: boolean) => void;
  markAllNotificationsRead: () => void;
  dismissNotification: (id: string) => void;
  /** Hides the attention state of a session locally (it does not answer the agent). */
  acknowledgeAttention: (sessionId: string) => void;
}

const DataContext = createContext<DataContextValue | null>(null);

const LOADING: DataState = { status: "loading" };

/** One subscription to one source; a new object per (source, retry) pair. */
interface Request {
  source: DataSource;
  attempt: number;
}

/** When the session started waiting: identifies one particular request for input. */
function waitingSince(session: Session): number {
  return session.attention?.sinceMs ?? session.lastActivityMs;
}

export function DataProvider({ source, children }: { source: DataSource; children: ReactNode }) {
  const [attempt, setAttempt] = useState(0);
  const request = useMemo<Request>(() => ({ source, attempt }), [source, attempt]);
  const [result, setResult] = useState<{ request: Request; state: DataState } | null>(null);
  // Acknowledged requests for input, by session id. Kept apart from the data so that live
  // updates do not bring them back, while a new request (another `sinceMs`) is shown again.
  const [acknowledged, setAcknowledged] = useState<ReadonlyMap<string, number>>(new Map());
  // A result from a previous source is stale: the current request is still loading. On a
  // retry of the same source, data already shown stays visible (it is marked offline) until
  // the new subscription reports, instead of being replaced by a loading skeleton.
  const sourceState =
    result &&
    (result.request === request ||
      (result.request.source === request.source && result.state.status === "ready"))
      ? result.state
      : LOADING;

  useEffect(() => {
    const controller = new AbortController();
    request.source.subscribe(controller.signal, (update) => {
      if (!controller.signal.aborted) setResult({ request, state: update });
    });
    return () => controller.abort();
  }, [request]);

  const state = useMemo<DataState>(() => {
    if (sourceState.status !== "ready" || acknowledged.size === 0) return sourceState;
    let changed = false;
    const sessions = sourceState.snapshot.sessions.map((session) => {
      if (session.status !== "waiting" || acknowledged.get(session.id) !== waitingSince(session)) {
        return session;
      }
      changed = true;
      return { ...session, status: "idle" as const, attention: undefined };
    });
    return changed
      ? { ...sourceState, snapshot: { ...sourceState.snapshot, sessions } }
      : sourceState;
  }, [sourceState, acknowledged]);

  // Local notification changes for the preview source. The desktop app manages notifications
  // through the notification service instead (see NotificationCenter).
  const updateNotifications = useCallback(
    (update: (list: AppNotification[]) => AppNotification[]) =>
      setResult((current) =>
        current && current.state.status === "ready"
          ? {
              ...current,
              state: {
                ...current.state,
                snapshot: {
                  ...current.state.snapshot,
                  notifications: update(current.state.snapshot.notifications),
                },
              },
            }
          : current,
      ),
    [],
  );

  const acknowledgeAttention = useCallback(
    (sessionId: string) => {
      if (sourceState.status !== "ready") return;
      const session = sourceState.snapshot.sessions.find((s) => s.id === sessionId);
      if (!session || session.status !== "waiting") return;
      setAcknowledged((current) => new Map(current).set(sessionId, waitingSince(session)));
    },
    [sourceState],
  );

  const value = useMemo<DataContextValue>(
    () => ({
      state,
      sourceKind: source.kind,
      reload: () => setAttempt((n) => n + 1),
      markNotificationRead: (id, read = true) =>
        updateNotifications((list) => list.map((n) => (n.id === id ? { ...n, read } : n))),
      markAllNotificationsRead: () =>
        updateNotifications((list) => list.map((n) => (n.read ? n : { ...n, read: true }))),
      dismissNotification: (id) => updateNotifications((list) => list.filter((n) => n.id !== id)),
      acknowledgeAttention,
    }),
    [state, source.kind, updateNotifications, acknowledgeAttention],
  );

  return <DataContext value={value}>{children}</DataContext>;
}

export function useData(): DataContextValue {
  const context = use(DataContext);
  if (!context) throw new Error("useData must be used inside <DataProvider>");
  return context;
}
