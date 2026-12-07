import { describe, expect, it } from "vitest";
import {
  basename,
  formatDay,
  formatDayHeading,
  formatDuration,
  formatRelative,
  isoDayToMs,
  startOfDay,
} from "./format";

describe("format", () => {
  it("reads ISO calendar days as local midnight", () => {
    expect(isoDayToMs("2026-12-02")).toBe(new Date(2026, 11, 2).getTime());
    expect(Number.isNaN(isoDayToMs("2026-12-02T10:00"))).toBe(true);
    expect(formatDay("2026-12-02")).toMatch(/2/);
    expect(formatDay("not-a-day")).toBe("not-a-day");
  });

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
    expect(basename("C:\\code\\monarch\\")).toBe("monarch");
    expect(basename("/home/dev/app")).toBe("app");
  });
});
