import { describe, expect, it } from "vitest";
// What the engine sends for these updates; `crates/monarch-engine/tests/ws_contract.rs`
// asserts the Rust serialization equals this file.
import fixture from "../../../../../packages/event-schema/fixtures/ws-messages.json?raw";
import { parseEvent, parseServerMessage, parseSession } from "./protocol";

const messages = JSON.parse(fixture) as Record<string, unknown>[];

describe("parseServerMessage", () => {
  it("accepts every message the engine sends, keeping all fields", () => {
    for (const message of messages) {
      const parsed = parseServerMessage(JSON.stringify(message));
      // Round trip: nothing is dropped or renamed (optional fields absent stay absent).
      expect(JSON.parse(JSON.stringify(parsed))).toEqual(message);
    }
  });

  it("parses a snapshot", () => {
    const [full, minimal] = messages as {
      event: unknown;
      session: unknown;
      project?: unknown;
    }[];
    const text = JSON.stringify({
      type: "snapshot",
      schemaVersion: 2,
      reset: true,
      events: [full?.event, minimal?.event],
      sessions: [full?.session],
      projects: [full?.project],
    });
    const parsed = parseServerMessage(text);
    expect(parsed).toMatchObject({ type: "snapshot", reset: true });
    expect(parsed?.type === "snapshot" && parsed.events.map((e) => e.seq)).toEqual([42, 43]);
  });

  it("drops invalid entries of a snapshot instead of the whole snapshot", () => {
    const valid = (messages[0] as { event: unknown }).event;
    const parsed = parseServerMessage(
      JSON.stringify({
        type: "snapshot",
        reset: false,
        events: [valid, { seq: "x" }, null],
        sessions: [{ agent: "unknown_agent" }],
        projects: [],
      }),
    );
    expect(parsed?.type === "snapshot" && parsed.events).toHaveLength(1);
    expect(parsed?.type === "snapshot" && parsed.sessions).toHaveLength(0);
  });

  it.each([
    ["not JSON", "{"],
    ["not an object", "[]"],
    ["unknown type", JSON.stringify({ type: "hello" })],
    [
      "snapshot without reset",
      JSON.stringify({ type: "snapshot", events: [], sessions: [], projects: [] }),
    ],
    [
      "event without session",
      JSON.stringify({ type: "event", event: (messages[0] as { event: unknown }).event }),
    ],
    [
      "session_updated with a bad state",
      JSON.stringify({
        type: "session_updated",
        session: { ...(messages[2] as { session: object }).session, state: "sleeping" },
      }),
    ],
  ])("rejects %s", (_, text) => {
    expect(parseServerMessage(text)).toBeNull();
  });
});

describe("field validation", () => {
  const event = (messages[0] as { event: Record<string, unknown> }).event;
  const session = (messages[0] as { session: Record<string, unknown> }).session;

  it("rejects wrong types and unknown enum values", () => {
    expect(parseEvent({ ...event, seq: 1.5 })).toBeNull();
    expect(parseEvent({ ...event, kind: "tool_started" })).toBeNull();
    expect(parseEvent({ ...event, outcome: "maybe" })).toBeNull();
    expect(parseEvent({ ...event, summary: 3 })).toBeNull();
    expect(parseEvent({ ...event, eventId: "" })).toBeNull();
    expect(parseSession({ ...session, projectId: "7" })).toBeNull();
    expect(parseSession({ ...session, endedAtMs: "soon" })).toBeNull();
  });

  it("treats null optional fields as absent", () => {
    expect(parseEvent({ ...event, toolName: null, outcome: null })).toMatchObject({
      toolName: undefined,
      outcome: undefined,
    });
  });
});
