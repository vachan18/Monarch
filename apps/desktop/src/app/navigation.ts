import {
  Activity,
  Bell,
  Bot,
  ChartColumn,
  FolderGit2,
  LayoutDashboard,
  Settings,
  Sparkles,
  type LucideIcon,
} from "lucide-react";

export const SCREENS = [
  "overview",
  "agents",
  "timeline",
  "projects",
  "analytics",
  "insights",
  "notifications",
  "settings",
] as const;
export type Screen = (typeof SCREENS)[number];

export interface NavItem {
  id: Screen;
  label: string;
  icon: LucideIcon;
}

export const NAV_ITEMS: readonly NavItem[] = [
  { id: "overview", label: "Overview", icon: LayoutDashboard },
  { id: "agents", label: "Agent monitor", icon: Bot },
  { id: "timeline", label: "Activity timeline", icon: Activity },
  { id: "projects", label: "Projects", icon: FolderGit2 },
  { id: "analytics", label: "Analytics", icon: ChartColumn },
  { id: "insights", label: "Insights", icon: Sparkles },
  { id: "notifications", label: "Notifications", icon: Bell },
  { id: "settings", label: "Settings", icon: Settings },
];

/** Optional context passed when navigating, e.g. "open this session". */
export interface NavParams {
  sessionId?: string;
  projectId?: string;
  /** Highlights one entry on the Notifications screen (e.g. after a notification click). */
  notificationId?: string;
}

export type Navigate = (screen: Screen, params?: NavParams) => void;

/** Ctrl/⌘ + 1…8 jumps to a screen. Returns null for other keys. */
export function screenForShortcut(event: {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}): Screen | null {
  if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return null;
  const index = Number(event.key) - 1;
  return Number.isInteger(index) && index >= 0 ? (SCREENS[index] ?? null) : null;
}
