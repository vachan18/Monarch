import { describe, expect, it } from "vitest";
import { basename, formatDayHeading, formatDuration, formatRelative, startOfDay } from "./format";

describe("format", () => {
  const now = new Date(2026, 11, 1, 15, 0).getTime();

  it.each([
    [now - 10_000, "just now"],
    [now + 60_000, "just now"],
    [now - 4 * 60_000, "4m ago"],
    [now - 2 * 3_600_000, "2h ago"],
    [now - 3 * 86_400_000, "3d ago"],
  ])("formatRelative(%d) = %s", (ts, expected) => {
    expect(formatRelative(ts, now)).toBe(expected);
  });

  it.each([
    [-5, "0s"],
    [45_000, "45s"],
    [12 * 60_000, "12m"],
    [65 * 60_000, "1h 05m"],
  ])("formatDuration(%d) = %s", (ms, expected) => {
    expect(formatDuration(ms)).toBe(expected);
  });

  it("labels today and yesterday", () => {
    expect(formatDayHeading(startOfDay(now), now)).toBe("Today");
    expect(formatDayHeading(startOfDay(now - 86_400_000), now)).toBe("Yesterday");
  });

  it("takes the last segment of Windows and POSIX paths", () => {
    expect(basename("C:\\code\\devpulse-ai\\")).toBe("devpulse-ai");
    expect(basename("/home/dev/app")).toBe("app");
  });
});
