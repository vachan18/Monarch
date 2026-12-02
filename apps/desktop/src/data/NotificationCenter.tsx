import {
  createContext,
  use,
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import type { AppNotification } from "../domain/types";
import { toAppNotification, type NotificationClient } from "../lib/notifications";
import { errorMessage } from "../lib/settings";
import { useData } from "./DataProvider";

export interface NotificationCenterValue {
  /** True when the list is the real notification history from the desktop backend. */
  live: boolean;
  status: "loading" | "error" | "ready";
  error: string | null;
  items: AppNotification[];
  unread: number;
  /** Backend client; null outside the desktop app. */
  client: NotificationClient | null;
  markRead: (id: string, read?: boolean) => void;
  markAllRead: () => void;
  dismiss: (id: string) => void;
  /** Deletes the whole history (live history only). */
  clear: (() => void) | null;
}

const Context = createContext<NotificationCenterValue | null>(null);

/**
 * Supplies the notification list. Inside the desktop app it is the persisted history from the
 * backend, refreshed whenever the backend reports a change; elsewhere (plain browser preview)
 * it falls back to the preview data source.
 */
export function NotificationCenterProvider({
  client,
  children,
}: {
  client: NotificationClient | null;
  children: ReactNode;
}) {
  return client ? (
    <LiveNotifications client={client}>{children}</LiveNotifications>
  ) : (
    <PreviewNotifications>{children}</PreviewNotifications>
  );
}

type LiveState =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; items: AppNotification[] };

function LiveNotifications({
  client,
  children,
}: {
  client: NotificationClient;
  children: ReactNode;
}) {
  const [state, setState] = useState<LiveState>({ status: "loading" });
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let latest = 0;
    let unlisten: (() => void) | undefined;
    const refresh = () => {
      const request = ++latest;
      client
        .history()
        .then((records) => {
          // Ignore responses that were overtaken by a newer refresh.
          if (!disposed && request === latest) {
            setState({ status: "ready", items: records.map(toAppNotification) });
          }
        })
        .catch((error: unknown) => {
          if (!disposed && request === latest) {
            setState({ status: "error", message: errorMessage(error) });
          }
        });
    };
    client
      .onChanged(refresh)
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch((error: unknown) => {
        if (!disposed) setActionError(errorMessage(error));
      });
    refresh();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [client]);

  const update = useCallback((change: (items: AppNotification[]) => AppNotification[]) => {
    setState((current) =>
      current.status === "ready" ? { status: "ready", items: change(current.items) } : current,
    );
  }, []);

  /** Applies the change optimistically; the backend's change event then confirms it. */
  const perform = useCallback(
    (optimistic: (items: AppNotification[]) => AppNotification[], request: () => Promise<void>) => {
      setActionError(null);
      update(optimistic);
      request().catch((error: unknown) => setActionError(errorMessage(error)));
    },
    [update],
  );

  const value = useMemo<NotificationCenterValue>(() => {
    const items = state.status === "ready" ? state.items : [];
    return {
      live: true,
      status: state.status,
      error: state.status === "error" ? state.message : actionError,
      items,
      unread: items.filter((n) => !n.read).length,
      client,
      markRead: (id, read = true) =>
        perform(
          (list) => list.map((n) => (n.id === id ? { ...n, read } : n)),
          () => client.setRead(Number(id), read),
        ),
      markAllRead: () =>
        perform(
          (list) => list.map((n) => (n.read ? n : { ...n, read: true })),
          () => client.markAllRead(),
        ),
      dismiss: (id) =>
        perform(
          (list) => list.filter((n) => n.id !== id),
          () => client.dismiss(Number(id)),
        ),
      clear: () =>
        perform(
          () => [],
          () => client.clear(),
        ),
    };
  }, [state, actionError, client, perform]);

  return <Context value={value}>{children}</Context>;
}

function PreviewNotifications({ children }: { children: ReactNode }) {
  const { state, markNotificationRead, markAllNotificationsRead, dismissNotification } = useData();
  const value = useMemo<NotificationCenterValue>(() => {
    const items = state.status === "ready" ? state.snapshot.notifications : [];
    return {
      live: false,
      status: state.status === "loading" ? "loading" : state.status === "error" ? "error" : "ready",
      error: state.status === "error" ? state.message : null,
      items,
      unread: items.filter((n) => !n.read).length,
      client: null,
      markRead: markNotificationRead,
      markAllRead: markAllNotificationsRead,
      dismiss: dismissNotification,
      clear: null,
    };
  }, [state, markNotificationRead, markAllNotificationsRead, dismissNotification]);
  return <Context value={value}>{children}</Context>;
}

export function useNotificationCenter(): NotificationCenterValue {
  const context = use(Context);
  if (!context) {
    throw new Error("useNotificationCenter must be used inside <NotificationCenterProvider>");
  }
  return context;
}
