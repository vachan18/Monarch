import { describe, expect, it } from "vitest";
import { screenForShortcut } from "./navigation";

const key = (
  k: string,
  mods: Partial<Record<"ctrlKey" | "metaKey" | "altKey" | "shiftKey", boolean>> = {},
) => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe("screenForShortcut", () => {
  it("maps Ctrl/Cmd + 1…8 to screens", () => {
    expect(screenForShortcut(key("1", { ctrlKey: true }))).toBe("overview");
    expect(screenForShortcut(key("6", { ctrlKey: true }))).toBe("insights");
    expect(screenForShortcut(key("8", { metaKey: true }))).toBe("settings");
  });

  it("ignores other keys and modifier combinations", () => {
    expect(screenForShortcut(key("1"))).toBeNull();
    expect(screenForShortcut(key("9", { ctrlKey: true }))).toBeNull();
    expect(screenForShortcut(key("0", { ctrlKey: true }))).toBeNull();
    expect(screenForShortcut(key("1", { ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(screenForShortcut(key("a", { ctrlKey: true }))).toBeNull();
  });
});
