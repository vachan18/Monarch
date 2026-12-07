const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** "just now", "4m ago", "2h ago", "3d ago". Future timestamps read as "just now". */
export function formatRelative(timestampMs: number, nowMs: number): string {
  const diff = nowMs - timestampMs;
  if (diff < MINUTE) return "just now";
  if (diff < HOUR) return `${Math.floor(diff / MINUTE)}m ago`;
  if (diff < DAY) return `${Math.floor(diff / HOUR)}h ago`;
  return `${Math.floor(diff / DAY)}d ago`;
}

/** Compact duration: "45s", "12m", "1h 05m". Negative input is treated as zero. */
export function formatDuration(ms: number): string {
  const safe = Math.max(0, ms);
  if (safe < MINUTE) return `${Math.floor(safe / 1000)}s`;
  const minutes = Math.floor(safe / MINUTE);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h ${String(minutes % 60).padStart(2, "0")}m`;
}

/** Minutes as "3h 20m" / "45m". */
export function formatMinutes(minutes: number): string {
  const rounded = Math.max(0, Math.round(minutes));
  return rounded === 0 ? "0m" : formatDuration(rounded * MINUTE);
}

const timeFormat = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const dayFormat = new Intl.DateTimeFormat(undefined, { weekday: "short" });
const dateFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

export const formatClock = (ms: number) => timeFormat.format(ms);
export const formatWeekday = (ms: number) => dayFormat.format(ms);
export const formatDate = (ms: number) => dateFormat.format(ms);

/** Label for a day group in the timeline. */
export function formatDayHeading(dayMs: number, nowMs: number): string {
  const today = startOfDay(nowMs);
  if (dayMs === today) return "Today";
  if (dayMs === startOfDay(today - 1)) return "Yesterday";
  return `${formatWeekday(dayMs)}, ${formatDate(dayMs)}`;
}

/** Local midnight of an ISO calendar day ("2026-12-02"), or NaN if it is not one. */
export function isoDayToMs(day: string): number {
  return /^\d{4}-\d{2}-\d{2}$/.test(day) ? new Date(`${day}T00:00:00`).getTime() : Number.NaN;
}

/** "2026-12-02" → "Wed, Dec 2" in the user's locale; unknown input is returned unchanged. */
export function formatDay(day: string): string {
  const ms = isoDayToMs(day);
  return Number.isNaN(ms) ? day : `${formatWeekday(ms)}, ${formatDate(ms)}`;
}

/** Full date and time for tooltips and `<time title>`. */
export function formatDateTime(ms: number): string {
  return new Date(ms).toLocaleString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function startOfDay(ms: number): number {
  const date = new Date(ms);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/** Last path segment, accepting both Windows and POSIX separators. */
export function basename(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}
