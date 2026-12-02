/**
 * Keeps undelivered events across VS Code restarts.
 *
 * A window writes its undelivered events to `pending-<id>.jsonl` in the extension's global
 * storage only when it shuts down; running windows hold their queue in memory. The next window
 * to start claims each file by renaming it (rename is atomic, so with several windows starting
 * at once each file is claimed by exactly one), reads it and deletes it. Events keep their ids
 * and timestamps, so a late delivery is de-duplicated and never moves a session backwards.
 */

import { randomUUID } from "node:crypto";
import * as fs from "node:fs";
import * as path from "node:path";

import type { AgentEvent } from "./schema";

import { MAX_PENDING } from "./queue";

const PENDING_PREFIX = "pending-";
const CLAIMED_PREFIX = "claimed-";
const SUFFIX = ".jsonl";
/** A claimed file older than this was left by a window that crashed while reading it. */
const STALE_CLAIM_MS = 10 * 60 * 1000;
const MAX_FILE_BYTES = 2 * 1024 * 1024;

/** Synchronously saves `events` (newest {@link MAX_PENDING}); safe to call during shutdown. */
export function savePending(dir: string, events: readonly AgentEvent[]): void {
  if (events.length === 0) return;
  fs.mkdirSync(dir, { recursive: true });
  const lines = events
    .slice(-MAX_PENDING)
    .map((event) => JSON.stringify(event))
    .join("\n");
  const target = path.join(dir, `${PENDING_PREFIX}${randomUUID()}${SUFFIX}`);
  const temp = `${target}.tmp`;
  fs.writeFileSync(temp, `${lines}\n`, { encoding: "utf8", mode: 0o600 });
  fs.renameSync(temp, target);
}

/** Claims, reads and deletes every pending file in `dir`. Oldest events first. */
export function claimPending(dir: string, now: number = Date.now()): AgentEvent[] {
  let names: string[];
  try {
    names = fs.readdirSync(dir);
  } catch {
    return [];
  }
  const events: AgentEvent[] = [];
  for (const name of names) {
    if (!name.endsWith(SUFFIX)) continue;
    const source = path.join(dir, name);
    let claimed: string;
    if (name.startsWith(PENDING_PREFIX)) {
      claimed = path.join(dir, `${CLAIMED_PREFIX}${randomUUID()}${SUFFIX}`);
      try {
        fs.renameSync(source, claimed);
      } catch {
        continue; // Another window claimed it first.
      }
    } else if (name.startsWith(CLAIMED_PREFIX) && isStale(source, now)) {
      claimed = source;
    } else {
      continue;
    }
    events.push(...readEvents(claimed));
    try {
      fs.unlinkSync(claimed);
    } catch {
      // Already removed by another window sweeping a stale claim.
    }
  }
  events.sort((a, b) => a.occurredAtMs - b.occurredAtMs);
  return events.slice(-MAX_PENDING);
}

function isStale(file: string, now: number): boolean {
  try {
    return now - fs.statSync(file).mtimeMs > STALE_CLAIM_MS;
  } catch {
    return false;
  }
}

function readEvents(file: string): AgentEvent[] {
  let text: string;
  try {
    if (fs.statSync(file).size > MAX_FILE_BYTES) return [];
    text = fs.readFileSync(file, "utf8");
  } catch {
    return [];
  }
  const events: AgentEvent[] = [];
  for (const line of text.split("\n")) {
    if (line.trim() === "") continue;
    try {
      const value: unknown = JSON.parse(line);
      if (looksLikeEvent(value)) events.push(value);
    } catch {
      // A torn or corrupt line is skipped; the rest of the file is still delivered.
    }
  }
  return events;
}

/** A shape check only; the event service validates everything else. */
function looksLikeEvent(value: unknown): value is AgentEvent {
  if (typeof value !== "object" || value === null) return false;
  const event = value as Record<string, unknown>;
  return (
    event.schemaVersion === 2 &&
    event.agent === "vscode" &&
    typeof event.eventId === "string" &&
    typeof event.sessionId === "string" &&
    typeof event.kind === "string" &&
    typeof event.occurredAtMs === "number"
  );
}
