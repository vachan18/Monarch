import {
  createContext,
  use,
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import type { AppNotification, Snapshot } from "../domain/types";
import { errorMessage } from "../lib/settings";
import type { DataSource, LinkStatus } from "./source";

export type DataState =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; snapshot: Snapshot; link: LinkStatus };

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

/** One load of one source; a new object per (source, retry) pair. */
interface Request {
  source: DataSource;
  attempt: number;
}

export function DataProvider({ source, children }: { source: DataSource; children: ReactNode }) {
  const [attempt, setAttempt] = useState(0);
  const request = useMemo<Request>(() => ({ source, attempt }), [source, attempt]);
  const [result, setResult] = useState<{ request: Request; state: DataState } | null>(null);
  // A result from a previous source or attempt is stale: the current request is still loading.
  const state = result && result.request === request ? result.state : LOADING;

  useEffect(() => {
    const controller = new AbortController();
    const settle = (next: DataState) => {
      if (!controller.signal.aborted) setResult({ request, state: next });
    };
    request.source
      .load(controller.signal)
      .then(({ snapshot, link }) => settle({ status: "ready", snapshot, link }))
      .catch((error: unknown) => settle({ status: "error", message: errorMessage(error) }));
    return () => controller.abort();
  }, [request]);

  const setState = useCallback(
    (update: (current: DataState) => DataState) =>
      setResult((current) => current && { ...current, state: update(current.state) }),
    [],
  );

  const updateNotifications = useCallback(
    (update: (list: AppNotification[]) => AppNotification[]) =>
      setState((current) =>
        current.status === "ready"
          ? {
              ...current,
              snapshot: {
                ...current.snapshot,
                notifications: update(current.snapshot.notifications),
              },
            }
          : current,
      ),
    [setState],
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
      acknowledgeAttention: (sessionId) =>
        setState((current) =>
          current.status === "ready"
            ? {
                ...current,
                snapshot: {
                  ...current.snapshot,
                  sessions: current.snapshot.sessions.map((s) =>
                    s.id === sessionId && s.status === "waiting"
                      ? { ...s, status: "idle", attention: undefined }
                      : s,
                  ),
                },
              }
            : current,
        ),
    }),
    [state, source.kind, updateNotifications, setState],
  );

  return <DataContext value={value}>{children}</DataContext>;
}

export function useData(): DataContextValue {
  const context = use(DataContext);
  if (!context) throw new Error("useData must be used inside <DataProvider>");
  return context;
}
