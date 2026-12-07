import { describe, expect, it } from "vitest";
import {
  isQuickNavShortcut,
  NAV_ITEMS,
  SCREENS,
  screenForShortcut,
  shortcutLabel,
} from "./navigation";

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

describe("navigation", () => {
  it("has exactly one nav item per screen, in screen order", () => {
    expect(NAV_ITEMS.map((item) => item.id)).toEqual([...SCREENS]);
  });

  it("labels shortcuts by position", () => {
    expect(shortcutLabel("overview")).toBe("Ctrl+1");
    expect(shortcutLabel("settings")).toBe("Ctrl+9");
  });
});

describe("screenForShortcut", () => {
  it("maps Ctrl/Cmd + 1…9 to screens", () => {
    expect(screenForShortcut(key("1", { ctrlKey: true }))).toBe("overview");
    expect(screenForShortcut(key("3", { ctrlKey: true }))).toBe("sessions");
    expect(screenForShortcut(key("7", { ctrlKey: true }))).toBe("insights");
    expect(screenForShortcut(key("9", { metaKey: true }))).toBe("settings");
  });

  it("ignores other keys and modifier combinations", () => {
    expect(screenForShortcut(key("1"))).toBeNull();
    expect(screenForShortcut(key("0", { ctrlKey: true }))).toBeNull();
    expect(screenForShortcut(key("1", { ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(screenForShortcut(key("a", { ctrlKey: true }))).toBeNull();
  });
});

describe("isQuickNavShortcut", () => {
  it("matches Ctrl/Cmd + K only", () => {
    expect(isQuickNavShortcut(key("k", { ctrlKey: true }))).toBe(true);
    expect(isQuickNavShortcut(key("K", { metaKey: true }))).toBe(true);
    expect(isQuickNavShortcut(key("k"))).toBe(false);
    expect(isQuickNavShortcut(key("k", { ctrlKey: true, shiftKey: true }))).toBe(false);
  });
});
