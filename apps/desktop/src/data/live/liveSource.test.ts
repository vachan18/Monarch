import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import buildRs from "../../../src-tauri/build.rs?raw";
import type { SourceUpdate } from "../source";
import { createLiveSource, type LiveSourceOptions, type SocketLike } from "./liveSource";
import type { WireEvent, WireSession } from "./protocol";

const TOKEN = "a".repeat(64);
const URL = "ws://127.0.0.1:47821/v1/ws";

class FakeSocket implements SocketLike {
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  closed: number | undefined;
  constructor(
    readonly url: string,
    readonly protocols: string[],
  ) {}
  close(code = 1005) {
    this.closed = code;
  }
  send(message: object) {
    this.onmessage?.({ data: JSON.stringify(message) } as MessageEvent);
  }
  drop(reason = "") {
    this.onclose?.({ code: 1006, reason } as CloseEvent);
  }
}

function event(seq: number, sessionId = "s1"): WireEvent {
  return {
    seq,
    agent: "claude_code",
    eventId: `e${seq}`,
    sessionId,
    kind: "activity_started",
    occurredAtMs: 1_000 + seq,
    receivedAtMs: 1_000 + seq,
    toolName: "Edit",
  };
}

function session(state: WireSession["state"], sessionId = "s1"): WireSession {
  return {
    agent: "claude_code",
    sessionId,
    state,
    startedAtMs: 1_000,
    lastEventAtMs: 2_000,
    stateChangedAtMs: 2_000,
  };
}

function snapshot(events: WireEvent[], reset = true) {
  return {
    type: "snapshot",
    schemaVersion: 2,
    reset,
    events,
    sessions: [session("running")],
    projects: [],
  };
}

function setup(options: Partial<LiveSourceOptions> = {}) {
  const sockets: FakeSocket[] = [];
  const updates: SourceUpdate[] = [];
  const resolveEndpoint = vi.fn(async () => ({ url: URL, token: TOKEN }));
  const source = createLiveSource({
    resolveEndpoint,
    createSocket: (url, protocols) => {
      const socket = new FakeSocket(url, protocols);
      sockets.push(socket);
      return socket;
    },
    now: () => 10_000,
    retryDelaysMs: [1_000, 5_000],
    connectTimeoutMs: 3_000,
    flushDelayMs: 50,
    ...options,
  });
  const controller = new AbortController();
  source.subscribe(controller.signal, (update) => updates.push(update));
  const socket = (index = sockets.length - 1) => {
    const found = sockets[index];
    if (!found) throw new Error(`no socket ${index}`);
    return found;
  };
  return { source, sockets, socket, updates, controller, resolveEndpoint };
}

const last = (updates: SourceUpdate[]) => updates[updates.length - 1];

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

describe("createLiveSource", () => {
  it("is a live source whose endpoint command is declared in build.rs", () => {
    expect(createLiveSource().kind).toBe("live");
    expect(buildRs).toContain('"get_event_service"');
  });

  it("authenticates with subprotocols and keeps the token out of the URL", async () => {
    const { socket } = setup();
    await vi.advanceTimersByTimeAsync(0);
    expect(socket().url).toBe(URL);
    expect(socket().protocols).toEqual(["monarch.v1", `monarch.token.${TOKEN}`]);
  });

  it("stays loading until the first snapshot, then delivers it at once", async () => {
    const { socket, updates } = setup();
    await vi.advanceTimersByTimeAsync(0);
    expect(updates).toHaveLength(0);

    socket().send(snapshot([event(1)]));
    expect(updates).toHaveLength(1);
    const update = last(updates);
    expect(update?.status).toBe("ready");
    if (update?.status !== "ready") return;
    expect(update.link).toBe("online");
    expect(update.snapshot.events.map((e) => e.id)).toEqual(["1"]);
    expect(update.snapshot.sessions[0]?.status).toBe("running");
  });

  it("coalesces live updates", async () => {
    const { socket, updates } = setup();
    await vi.advanceTimersByTimeAsync(0);
    socket().send(snapshot([]));
    socket().send({ type: "event", event: event(1), session: session("running") });
    socket().send({ type: "event", event: event(2), session: session("waiting_for_input") });
    socket().send({ type: "not-a-message" });
    expect(updates).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(50);
    expect(updates).toHaveLength(2);
    const update = last(updates);
    if (update?.status !== "ready") throw new Error("expected ready");
    expect(update.snapshot.events).toHaveLength(2);
    expect(update.snapshot.sessions[0]?.status).toBe("waiting");
  });

  it("keeps the last data offline and reconnects with the last seq", async () => {
    const { socket, sockets, updates, resolveEndpoint } = setup();
    await vi.advanceTimersByTimeAsync(0);
    socket().send(snapshot([event(1), event(2)]));

    socket(0).drop();
    const offline = last(updates);
    expect(offline).toMatchObject({ status: "ready", link: "offline" });
    if (offline?.status !== "ready") return;
    expect(offline.snapshot.events).toHaveLength(2);

    await vi.advanceTimersByTimeAsync(999);
    expect(sockets).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(sockets).toHaveLength(2);
    // The endpoint is looked up again: the port may change after a restart.
    expect(resolveEndpoint).toHaveBeenCalledTimes(2);
    expect(socket(1).url).toBe(`${URL}?since=2`);

    socket(1).send(snapshot([event(3)], false));
    const online = last(updates);
    expect(online).toMatchObject({ status: "ready", link: "online" });
    if (online?.status !== "ready") return;
    expect(online.snapshot.events.map((e) => e.id)).toEqual(["1", "2", "3"]);
  });

  it("backs off between failed reconnects and resets after a success", async () => {
    const { socket, sockets } = setup();
    await vi.advanceTimersByTimeAsync(0);
    socket().send(snapshot([]));
    socket(0).drop();
    await vi.advanceTimersByTimeAsync(1_000);
    socket(1).drop();
    await vi.advanceTimersByTimeAsync(4_999);
    expect(sockets).toHaveLength(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(sockets).toHaveLength(3);
    // The last delay repeats.
    socket(2).drop();
    await vi.advanceTimersByTimeAsync(5_000);
    expect(sockets).toHaveLength(4);

    socket(3).send(snapshot([]));
    socket(3).drop();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(sockets).toHaveLength(5);
  });

  it("reports an error before any data and recovers when the service answers", async () => {
    const { socket, updates } = setup();
    await vi.advanceTimersByTimeAsync(0);
    socket(0).drop();
    expect(last(updates)).toEqual({
      status: "error",
      message: "Could not connect to Monarch: the event service refused the connection",
    });

    await vi.advanceTimersByTimeAsync(1_000);
    socket(1).send(snapshot([event(1)]));
    expect(last(updates)).toMatchObject({ status: "ready", link: "online" });
    expect(socket(1).url).toBe(URL);
  });

  it("reports a failed endpoint lookup and retries it", async () => {
    const resolveEndpoint = vi
      .fn()
      .mockRejectedValueOnce(new Error("command not allowed"))
      .mockResolvedValue({ url: URL, token: TOKEN });
    const { updates, sockets } = setup({ resolveEndpoint });
    await vi.advanceTimersByTimeAsync(0);
    expect(last(updates)).toEqual({
      status: "error",
      message: "Could not connect to Monarch: command not allowed",
    });
    await vi.advanceTimersByTimeAsync(1_000);
    expect(sockets).toHaveLength(1);
  });

  it("abandons a connection that sends no snapshot in time", async () => {
    const { socket, sockets, updates } = setup();
    await vi.advanceTimersByTimeAsync(3_000);
    expect(socket(0).closed).toBeDefined();
    expect(last(updates)).toMatchObject({ status: "error" });
    // A late close of the abandoned socket is ignored.
    socket(0).drop();
    expect(updates).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(sockets).toHaveLength(2);
  });

  it("closes the socket and stays silent after abort", async () => {
    const { socket, sockets, updates, controller } = setup();
    await vi.advanceTimersByTimeAsync(0);
    socket().send(snapshot([]));
    socket().send({ type: "event", event: event(1), session: session("running") });
    controller.abort();
    expect(socket(0).closed).toBe(1000);

    socket(0).drop();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(updates).toHaveLength(1);
    expect(sockets).toHaveLength(1);
  });

  it("does not connect when aborted while looking up the endpoint", async () => {
    const { sockets, controller } = setup();
    controller.abort();
    await vi.advanceTimersByTimeAsync(0);
    expect(sockets).toHaveLength(0);
  });
});
