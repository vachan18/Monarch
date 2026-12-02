/**
 * Types of the shared event schema (`packages/event-schema`, an ES module) for this CommonJS
 * extension. Type-only: nothing from the package is loaded at runtime, so the packaged
 * extension needs no bundler. `schema.test.ts` checks the runtime constants against it.
 */

import type * as Schema from "@monarch/event-schema" with { "resolution-mode": "import" };

export type AgentEvent = Schema.AgentEvent;
export type EventKind = Schema.EventKind;
export type Outcome = Schema.Outcome;
