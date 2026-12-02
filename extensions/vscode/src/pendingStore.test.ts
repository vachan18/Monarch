import {
  appendFileSync,
  existsSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { afterEach, describe, expect, it } from "vitest";

import { claimPending, savePending } from "./pendingStore";
import type { AgentEvent } from "./schema";

function event(id: string, at: number): AgentEvent {
  return {
    schemaVersion: 2,
    eventId: id,
    agent: "vscode",
    sessionId: "s",
    kind: "activity_completed",
    occurredAtMs: at,
  };
}

const dirs: string[] = [];
function tempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), "monarch-pending-"));
  dirs.push(dir);
  return dir;
}
afterEach(() => dirs.splice(0).forEach((d) => rmSync(d, { recursive: true, force: true })));

describe("pending store", () => {
  it("round-trips events from several windows, oldest first, exactly once", () => {
    const dir = join(tempDir(), "nested");
    savePending(dir, [event("b", 2)]);
    savePending(dir, [event("a", 1), event("c", 3)]);
    savePending(dir, []);
    expect(readdirSync(dir)).toHaveLength(2);

    expect(claimPending(dir).map((e) => e.eventId)).toEqual(["a", "b", "c"]);
    expect(readdirSync(dir)).toEqual([]);
    expect(claimPending(dir)).toEqual([]);
  });

  it("skips corrupt lines and foreign events but keeps the rest", () => {
    const dir = tempDir();
    savePending(dir, [event("ok", 1)]);
    const [file] = readdirSync(dir);
    appendFileSync(join(dir, file ?? ""), '{"torn":\n{"schemaVersion":2,"agent":"claude_code"}\n');
    expect(claimPending(dir).map((e) => e.eventId)).toEqual(["ok"]);
  });

  it("recovers claims left by a crashed window only once they are stale", () => {
    const dir = tempDir();
    const claimed = join(dir, "claimed-x.jsonl");
    writeFileSync(claimed, `${JSON.stringify(event("left", 1))}\n`);
    expect(claimPending(dir)).toEqual([]);
    expect(existsSync(claimed)).toBe(true);
    const old = new Date(Date.now() - 60 * 60 * 1000);
    utimesSync(claimed, old, old);
    expect(claimPending(dir).map((e) => e.eventId)).toEqual(["left"]);
    expect(existsSync(claimed)).toBe(false);
  });

  it("returns nothing for a missing directory", () => {
    expect(claimPending(join(tempDir(), "missing"))).toEqual([]);
  });
});
