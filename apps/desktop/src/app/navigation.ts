import {
  Activity,
  Bell,
  Bot,
  ChartColumn,
  FolderGit2,
  History,
  LayoutDashboard,
  Settings,
  Sparkles,
  type LucideIcon,
} from "lucide-react";
import type { AgentKind } from "../domain/types";

/** Screens in navigation order; Ctrl/⌘ + 1…9 follows this order. */
export const SCREENS = [
  "overview",
  "agents",
  "sessions",
  "projects",
  "timeline",
  "analytics",
  "insights",
  "notifications",
  "settings",
] as const;
export type Screen = (typeof SCREENS)[number];

export type NavGroup = "monitor" | "intelligence" | "system";

export interface NavItem {
  id: Screen;
  label: string;
  icon: LucideIcon;
  group: NavGroup;
}

export const NAV_GROUP_LABEL: Record<NavGroup, string> = {
  monitor: "Monitor",
  intelligence: "Intelligence",
  system: "System",
};

export const NAV_ITEMS: readonly NavItem[] = [
  { id: "overview", label: "Overview", icon: LayoutDashboard, group: "monitor" },
  { id: "agents", label: "Live Agents", icon: Bot, group: "monitor" },
  { id: "sessions", label: "Sessions", icon: History, group: "monitor" },
  { id: "projects", label: "Projects", icon: FolderGit2, group: "monitor" },
  { id: "timeline", label: "Activity", icon: Activity, group: "monitor" },
  { id: "analytics", label: "Analytics", icon: ChartColumn, group: "intelligence" },
  { id: "insights", label: "AI Insights", icon: Sparkles, group: "intelligence" },
  { id: "notifications", label: "Notifications", icon: Bell, group: "system" },
  { id: "settings", label: "Settings", icon: Settings, group: "system" },
];

export function navItem(screen: Screen): NavItem {
  // NAV_ITEMS covers every screen (enforced by navigation.test.ts).
  return NAV_ITEMS.find((item) => item.id === screen) as NavItem;
}

/** Keyboard hint shown in tooltips and quick navigation, e.g. "Ctrl+3". */
export function shortcutLabel(screen: Screen): string {
  return `Ctrl+${SCREENS.indexOf(screen) + 1}`;
}

/** Optional context passed when navigating, e.g. "open this session". */
export interface NavParams {
  sessionId?: string;
  /** Narrows Sessions to one agent (e.g. from a Live Agents card). */
  agent?: AgentKind;
  projectId?: string;
  /** Highlights one entry on the Notifications screen (e.g. after a notification click). */
  notificationId?: string;
  /** Opens Settings on one section (e.g. "integrations" from the connectivity menu). */
  settingsSection?: string;
}

export type Navigate = (screen: Screen, params?: NavParams) => void;

interface ShortcutEvent {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

const plainCtrl = (event: ShortcutEvent) =>
  (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey;

/** Ctrl/⌘ + 1…9 jumps to a screen. Returns null for other keys. */
export function screenForShortcut(event: ShortcutEvent): Screen | null {
  if (!plainCtrl(event)) return null;
  const index = Number(event.key) - 1;
  return Number.isInteger(index) && index >= 0 ? (SCREENS[index] ?? null) : null;
}

/** Ctrl/⌘ + K opens quick navigation. */
export function isQuickNavShortcut(event: ShortcutEvent): boolean {
  return plainCtrl(event) && event.key.toLowerCase() === "k";
}
