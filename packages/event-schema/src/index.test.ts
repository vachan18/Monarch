import { describe, expect, it } from "vitest";
import contract from "../contract.json";
import minimalEvent from "../fixtures/agent-event.minimal.json";
import validEvent from "../fixtures/agent-event.valid.json";
import {
  AGENT_KINDS,
  EVENT_KINDS,
  LIMITS,
  OUTCOMES,
  OUTCOME_KINDS,
  SCHEMA_VERSION,
  SESSION_STATES,
  isAgentKind,
  isEventKind,
  isOutcome,
  isSessionState,
  type AgentEvent,
} from "./index";

// The same contract and fixtures are checked by crates/devpulse-events/tests/contract.rs.
describe("event schema contract", () => {
  it("matches contract.json", () => {
    expect(SCHEMA_VERSION).toBe(contract.schemaVersion);
    expect([...AGENT_KINDS]).toEqual(contract.agentKinds);
    expect([...EVENT_KINDS]).toEqual(contract.eventKinds);
    expect([...OUTCOMES]).toEqual(contract.outcomes);
    expect([...OUTCOME_KINDS]).toEqual(contract.outcomeKinds);
    expect([...SESSION_STATES]).toEqual(contract.sessionStates);
    expect(LIMITS).toEqual(contract.limits);
  });

  it.each([
    ["valid", validEvent],
    ["minimal", minimalEvent],
  ])("accepts the %s fixture", (_name, fixture) => {
    expect(fixture.schemaVersion).toBe(SCHEMA_VERSION);
    expect(isAgentKind(fixture.agent)).toBe(true);
    expect(isEventKind(fixture.kind)).toBe(true);
  });

  it("types the full fixture shape", () => {
    // Compile-time check: every fixture field has the type AgentEvent declares. JSON imports
    // widen literals to `string`/`number`, so the literal-typed fields are restated.
    // (Unknown fields are rejected at runtime by the Rust contract test.)
    const event = {
      ...validEvent,
      schemaVersion: SCHEMA_VERSION,
      agent: "claude_code",
      kind: "test_completed",
      outcome: "success",
    } satisfies AgentEvent;
    expect(event.eventId).toBe(validEvent.eventId);
  });
});

describe("type guards", () => {
  it("rejects unknown values", () => {
    expect(isAgentKind("unknown_agent")).toBe(false);
    expect(isAgentKind(1)).toBe(false);
    expect(isEventKind("TOOL_STARTED")).toBe(false);
    expect(isEventKind(undefined)).toBe(false);
    expect(isEventKind("tool_started")).toBe(false);
    expect(isOutcome("partial")).toBe(false);
    expect(isSessionState("waiting")).toBe(false);
    expect(isSessionState("waiting_for_input")).toBe(true);
  });
});
