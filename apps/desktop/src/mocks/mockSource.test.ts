import { describe, expect, it } from "vitest";
import { createMockSnapshot } from "./mockSnapshot";
import { createMockSource } from "./mockSource";

const NOW = new Date(2026, 11, 1, 15, 0).getTime();
const opts = { latencyMs: 0, now: () => NOW };

describe("mock data source", () => {
  it("is deterministic for a given time and marked as preview", () => {
    expect(createMockSnapshot(NOW)).toEqual(createMockSnapshot(NOW));
    expect(createMockSource("live", opts).kind).toBe("preview");
  });

  it("produces internally consistent references", () => {
    const s = createMockSnapshot(NOW);
    const sessionIds = new Set(s.sessions.map((x) => x.id));
    const projectIds = new Set(s.projects.map((x) => x.id));
    expect(s.events.every((e) => sessionIds.has(e.sessionId) && projectIds.has(e.projectId))).toBe(
      true,
    );
    expect(s.notifications.every((n) => !n.sessionId || sessionIds.has(n.sessionId))).toBe(true);
    expect(new Set(s.events.map((e) => e.id)).size).toBe(s.events.length);
  });

  it("serves each scenario", async () => {
    const signal = new AbortController().signal;
    await expect(createMockSource("live", opts).load(signal)).resolves.toMatchObject({
      link: "online",
    });
    const empty = await createMockSource("empty", opts).load(signal);
    expect(empty.snapshot.sessions).toHaveLength(0);
    const offline = await createMockSource("disconnected", opts).load(signal);
    expect(offline.link).toBe("offline");
    expect(offline.snapshot.agents.every((a) => a.status === "disconnected")).toBe(true);
    await expect(createMockSource("error", opts).load(signal)).rejects.toThrow("did not respond");
  });

  it("loading never settles until aborted", async () => {
    const controller = new AbortController();
    const pending = createMockSource("loading", opts).load(controller.signal);
    controller.abort(new Error("aborted"));
    await expect(pending).rejects.toThrow("aborted");
  });
});
