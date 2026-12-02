import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { DeliveryQueue, MAX_PENDING, type QueueStatus } from "./queue";
import type { AgentEvent } from "./schema";
import type { Delivery, ServiceInfo, ServiceLookup } from "./transport";

const SERVICE: ServiceInfo = { port: 47821, token: "ab".repeat(32) };

function event(id: string): AgentEvent {
  return {
    schemaVersion: 2,
    eventId: id,
    agent: "vscode",
    sessionId: "s",
    kind: "activity_completed",
    occurredAtMs: 1,
  };
}

/** A fake Monarch whose availability the test controls. */
function harness() {
  const state = {
    lookup: { status: "found", service: SERVICE } as ServiceLookup,
    answers: [] as Delivery[],
    online: true,
    stored: [] as string[],
    posts: 0,
    lookups: 0,
    statuses: [] as QueueStatus[],
  };
  const queue = new DeliveryQueue({
    locateService: async () => {
      state.lookups += 1;
      return state.lookup;
    },
    post: async (_service, body) => {
      state.posts += 1;
      const answer = state.answers.shift();
      if (answer) return answer;
      if (!state.online) return { result: "retry", reason: "Monarch is not running" };
      const { eventId } = JSON.parse(body) as AgentEvent;
      if (state.stored.includes(eventId)) return { result: "delivered" };
      state.stored.push(eventId);
      return { result: "delivered" };
    },
    checkHealth: async () => state.online,
    onStatus: (s) => state.statuses.push(s),
    log: () => {},
  });
  return { state, queue };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("DeliveryQueue", () => {
  it("delivers in order and reports connected", async () => {
    const { state, queue } = harness();
    queue.enqueue([event("a"), event("b"), event("c")]);
    await vi.runAllTimersAsync();
    expect(state.stored).toEqual(["a", "b", "c"]);
    expect(queue.snapshot).toMatchObject({ health: "connected", pending: 0, delivered: 3 });
  });

  it("ignores events already pending with the same id", async () => {
    const { state, queue } = harness();
    state.online = false;
    queue.enqueue([event("a"), event("a")]);
    queue.enqueue([event("a")]);
    await vi.advanceTimersByTimeAsync(0);
    expect(queue.snapshot.pending).toBe(1);
  });

  it("buffers while Monarch is down and recovers with backoff, without duplicates", async () => {
    const { state, queue } = harness();
    state.online = false;
    queue.enqueue([event("a")]);
    await vi.advanceTimersByTimeAsync(0);
    expect(queue.snapshot).toMatchObject({ health: "disconnected", pending: 1 });
    queue.enqueue([event("b")]);
    await vi.advanceTimersByTimeAsync(0);
    const postsWhileDown = state.posts;
    // New events while a retry is scheduled do not trigger extra attempts.
    expect(postsWhileDown).toBe(1);

    await vi.advanceTimersByTimeAsync(1000);
    expect(state.posts).toBe(2);
    state.online = true;
    await vi.advanceTimersByTimeAsync(2000);
    expect(state.stored).toEqual(["a", "b"]);
    expect(queue.snapshot).toMatchObject({ health: "connected", pending: 0 });
  });

  it("re-reads the service file after a failure (Monarch restarted on another port)", async () => {
    const { state, queue } = harness();
    state.answers.push({ result: "retry", reason: "Monarch is not running" });
    queue.enqueue([event("a")]);
    await vi.advanceTimersByTimeAsync(0);
    expect(state.lookups).toBe(1);
    await vi.runAllTimersAsync();
    expect(state.lookups).toBe(2);
    expect(state.stored).toEqual(["a"]);
  });

  it("drops events Monarch rejects and keeps going", async () => {
    const { state, queue } = harness();
    state.answers.push({ result: "rejected", status: 422 });
    queue.enqueue([event("bad"), event("good")]);
    await vi.runAllTimersAsync();
    expect(state.stored).toEqual(["good"]);
    expect(queue.snapshot).toMatchObject({ rejected: 1, delivered: 1, pending: 0 });
  });

  it("reports waiting, token errors and unreadable service files", async () => {
    const { state, queue } = harness();
    state.lookup = { status: "missing" };
    queue.enqueue([event("a")]);
    await vi.advanceTimersByTimeAsync(0);
    expect(queue.snapshot.health).toBe("waiting");

    state.lookup = { status: "unreadable", reason: "invalid JSON" };
    await vi.advanceTimersByTimeAsync(1000);
    expect(queue.snapshot).toMatchObject({ health: "error" });
    expect(queue.snapshot.reason).toContain("invalid JSON");

    state.lookup = { status: "found", service: SERVICE };
    state.answers.push({ result: "retry", reason: "token", unauthorized: true });
    await vi.advanceTimersByTimeAsync(2000);
    expect(queue.snapshot.health).toBe("error");
    await vi.runAllTimersAsync();
    expect(queue.snapshot).toMatchObject({ health: "connected", pending: 0 });
  });

  it("probe reconnects immediately when Monarch comes back", async () => {
    const { state, queue } = harness();
    state.online = false;
    queue.enqueue([event("a")]);
    await vi.advanceTimersByTimeAsync(0);
    state.online = true;
    await queue.probe();
    await vi.advanceTimersByTimeAsync(0);
    expect(state.stored).toEqual(["a"]);
    expect(queue.snapshot.health).toBe("connected");
  });

  it("does not poll when nothing is pending", async () => {
    const { state, queue } = harness();
    state.online = false;
    await queue.probe();
    expect(queue.snapshot.health).toBe("disconnected");
    await vi.advanceTimersByTimeAsync(120_000);
    expect(state.posts).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("is bounded: drops the oldest beyond the limit", async () => {
    const { state, queue } = harness();
    state.online = false;
    queue.enqueue(Array.from({ length: MAX_PENDING + 5 }, (_, i) => event(`e${i}`)));
    await vi.advanceTimersByTimeAsync(0);
    expect(queue.snapshot).toMatchObject({ pending: MAX_PENDING, dropped: 5 });
    expect(queue.drain()[0]?.eventId).toBe("e5");
    expect(queue.snapshot.pending).toBe(0);
  });

  it("flush delivers what it can before the deadline, then drain hands back the rest", async () => {
    vi.useRealTimers();
    const { state, queue } = harness();
    state.online = false;
    queue.enqueue([event("a"), event("b")]);
    await queue.flush(Date.now() + 200);
    expect(queue.drain().map((e) => e.eventId)).toEqual(["a", "b"]);

    const second = harness();
    second.queue.enqueue([event("x")]);
    await second.queue.flush(Date.now() + 200);
    expect(second.state.stored).toEqual(["x"]);
    expect(second.queue.drain()).toEqual([]);
    queue.dispose();
    second.queue.dispose();
  });
});
