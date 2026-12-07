import { useCallback, useState } from "react";

const STORAGE_KEY = "monarch.sidebar.collapsed";

function read(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false; // Storage can be unavailable (privacy mode); fall back to expanded.
  }
}

/** Sidebar collapsed preference, remembered across launches (UI state only, no user data). */
export function useSidebarCollapsed(): [boolean, () => void] {
  const [collapsed, setCollapsed] = useState(read);
  const toggle = useCallback(() => {
    setCollapsed((previous) => {
      const next = !previous;
      try {
        window.localStorage.setItem(STORAGE_KEY, next ? "1" : "0");
      } catch {
        // Not persisted; the in-memory state still applies for this session.
      }
      return next;
    });
  }, []);
  return [collapsed, toggle];
}
