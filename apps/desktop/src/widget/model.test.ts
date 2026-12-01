import { describe, expect, it } from "vitest";
import type { DataState } from "../data/DataProvider";
import { createEmptySnapshot, createMockSnapshot } from "../mocks/mockSnapshot";
import { deriveWidgetModel } from "./model";

const NOW = new Date(2026, 11, 1, 15, 0).getTime();
const ready = (
  snapshot = createMockSnapshot(NOW),
  link: "online" | "offline" = "online",
): DataState => ({
  status: "ready",
  snapshot,
  link,
});

describe("deriveWidgetModel", () => {
  it("prioritises attention and keeps the waiting session out of the list", () => {
    const model = deriveWidgetModel(ready());
    expect(model.mode).toBe("attention");
    expect(model.detail).toBe("Claude Code · payments-api");
    expect(model.attention?.session.status).toBe("waiting");
    expect(model.sessions.some((s) => s.session.status === "waiting")).toBe(false);
  });

  it("reports working agents when nobody is waiting", () => {
    const snapshot = createMockSnapshot(NOW);
    snapshot.sessions = snapshot.sessions.filter((s) => s.status !== "waiting");
    const model = deriveWidgetModel(ready(snapshot));
    expect(model.mode).toBe("active");
    expect(model.headline).toBe("2 agents working");
  });

  it("is idle with no live sessions", () => {
    expect(deriveWidgetModel(ready(createEmptySnapshot()))).toMatchObject({
      mode: "idle",
      detail: "No active sessions",
    });
  });

  it("shows offline before attention, and loading/error states", () => {
    expect(deriveWidgetModel(ready(undefined, "offline")).mode).toBe("offline");
    expect(deriveWidgetModel({ status: "loading" }).mode).toBe("loading");
    expect(deriveWidgetModel({ status: "error", message: "boom" })).toMatchObject({
      mode: "error",
      detail: "boom",
    });
  });
});
