/**
 * Ordered, bounded, at-least-once delivery of events to Monarch, plus connector health.
 *
 * Events wait in memory (at most {@link MAX_PENDING}; when full the oldest are dropped) and are
 * sent one at a time, oldest first. A failed attempt is retried with exponential backoff while
 * events are pending; nothing polls when the queue is empty. The service file is re-read after
 * every failure because Monarch may restart on another port. Every event keeps its `eventId`
 * across retries, and the event service de-duplicates by it, so retries never duplicate.
 */

import type { AgentEvent } from "./schema";

import type { Delivery, ServiceInfo, ServiceLookup } from "./transport";

export const MAX_PENDING = 500;
const BACKOFF_MS = [1000, 2000, 5000, 10_000, 30_000] as const;

export type HealthState =
  /** Events are reaching Monarch (or it answered the health check). */
  | "connected"
  /** Monarch has never been started on this machine (no service file). */
  | "waiting"
  /** Monarch was started before but cannot be reached now. */
  | "disconnected"
  /** The service file is unreadable or Monarch refused the token. */
  | "error";

export interface QueueStatus {
  health: HealthState;
  /** Why the last attempt failed, if it did. Never contains the token. */
  reason?: string;
  pending: number;
  delivered: number;
  /** Events Monarch refused as invalid (dropped). */
  rejected: number;
  /** Events dropped because the queue was full. */
  dropped: number;
  lastDeliveredAtMs?: number;
}

export interface QueueDeps {
  locateService(): Promise<ServiceLookup>;
  post(service: ServiceInfo, body: string): Promise<Delivery>;
  checkHealth(service: ServiceInfo): Promise<boolean>;
  onStatus(status: QueueStatus): void;
  log(message: string): void;
  now?: () => number;
}

export class DeliveryQueue {
  private readonly pending: AgentEvent[] = [];
  private readonly pendingIds = new Set<string>();
  private service: ServiceInfo | undefined;
  private pumping = false;
  private retryTimer: ReturnType<typeof setTimeout> | undefined;
  private attempt = 0;
  private disposed = false;
  private status: QueueStatus = {
    health: "waiting",
    pending: 0,
    delivered: 0,
    rejected: 0,
    dropped: 0,
  };

  constructor(private readonly deps: QueueDeps) {}

  get snapshot(): QueueStatus {
    return { ...this.status };
  }

  /** Queues events (duplicates by `eventId` are ignored) and starts delivery. */
  enqueue(events: readonly AgentEvent[]): void {
    if (this.disposed) return;
    for (const event of events) {
      if (this.pendingIds.has(event.eventId)) continue;
      this.pending.push(event);
      this.pendingIds.add(event.eventId);
    }
    let dropped = 0;
    while (this.pending.length > MAX_PENDING) {
      const oldest = this.pending.shift();
      if (oldest) this.pendingIds.delete(oldest.eventId);
      dropped += 1;
    }
    if (dropped > 0) this.deps.log(`Queue full: dropped ${dropped} oldest event(s)`);
    this.update({ dropped: this.status.dropped + dropped });
    // An event waiting for a backoff timer is sent with the next attempt; only start one now
    // when no retry is scheduled, so a stopped Monarch is not hammered on every keystroke-save.
    if (this.retryTimer === undefined) void this.pump();
  }

  /**
   * Re-reads the service file and checks that Monarch answers; then delivers pending events.
   * Called on start and whenever the service file changes (Monarch started or restarted).
   */
  async probe(): Promise<void> {
    if (this.disposed) return;
    const service = await this.resolveService(true);
    if (!service) return;
    if (await this.deps.checkHealth(service)) {
      this.update({ health: "connected", reason: undefined });
      this.clearRetry();
      this.attempt = 0;
      void this.pump();
    } else {
      this.service = undefined;
      this.update({ health: "disconnected", reason: "Monarch is not running" });
    }
  }

  /** Tries to deliver pending events until `deadlineMs` (epoch ms). Used on shutdown. */
  async flush(deadlineMs: number): Promise<void> {
    this.clearRetry();
    const now = this.deps.now ?? Date.now;
    while (this.pending.length > 0 && now() < deadlineMs) {
      if (this.pumping) {
        // Let the in-flight attempt finish instead of sending the same event twice.
        await new Promise((resolve) => setTimeout(resolve, 20));
        continue;
      }
      if (!(await this.sendHead())) break;
    }
  }

  /** Removes and returns everything still pending (to persist it). */
  drain(): AgentEvent[] {
    const events = this.pending.splice(0);
    this.pendingIds.clear();
    this.update({});
    return events;
  }

  dispose(): void {
    this.disposed = true;
    this.clearRetry();
  }

  private async pump(): Promise<void> {
    if (this.pumping || this.disposed) return;
    this.pumping = true;
    try {
      while (this.pending.length > 0 && !this.disposed) {
        if (!(await this.sendHead())) {
          this.scheduleRetry();
          break;
        }
      }
    } finally {
      this.pumping = false;
    }
  }

  /** Sends the oldest event. Returns whether the queue advanced. */
  private async sendHead(): Promise<boolean> {
    const head = this.pending[0];
    if (!head) return false;
    const service = await this.resolveService(false);
    if (!service) return false;
    const delivery = await this.deps.post(service, JSON.stringify(head));
    switch (delivery.result) {
      case "delivered":
        this.removeHead(head);
        this.attempt = 0;
        this.update({
          health: "connected",
          reason: undefined,
          delivered: this.status.delivered + 1,
          lastDeliveredAtMs: (this.deps.now ?? Date.now)(),
        });
        return true;
      case "rejected":
        this.removeHead(head);
        this.deps.log(`Monarch rejected a ${head.kind} event (HTTP ${delivery.status}); dropped`);
        this.update({ rejected: this.status.rejected + 1 });
        return true;
      case "retry":
        // The port or token may have changed: read the service file again next time.
        this.service = undefined;
        this.update({
          health: delivery.unauthorized ? "error" : "disconnected",
          reason: delivery.reason,
        });
        return false;
    }
  }

  private removeHead(head: AgentEvent): void {
    if (this.pending[0] === head) this.pending.shift();
    this.pendingIds.delete(head.eventId);
  }

  private async resolveService(refresh: boolean): Promise<ServiceInfo | undefined> {
    if (this.service && !refresh) return this.service;
    const lookup = await this.deps.locateService();
    switch (lookup.status) {
      case "found":
        this.service = lookup.service;
        return lookup.service;
      case "missing":
        this.service = undefined;
        this.update({ health: "waiting", reason: "Monarch has not been started yet" });
        return undefined;
      case "unreadable":
        this.service = undefined;
        this.update({
          health: "error",
          reason: `Monarch's service file could not be read (${lookup.reason})`,
        });
        return undefined;
    }
  }

  private scheduleRetry(): void {
    if (this.retryTimer !== undefined || this.disposed || this.pending.length === 0) return;
    const delay = BACKOFF_MS[Math.min(this.attempt, BACKOFF_MS.length - 1)];
    this.attempt += 1;
    this.retryTimer = setTimeout(() => {
      this.retryTimer = undefined;
      void this.pump();
    }, delay);
  }

  private clearRetry(): void {
    if (this.retryTimer !== undefined) clearTimeout(this.retryTimer);
    this.retryTimer = undefined;
  }

  private update(changes: Partial<QueueStatus>): void {
    const next: QueueStatus = { ...this.status, ...changes, pending: this.pending.length };
    if (next.reason === undefined) delete next.reason;
    const changed =
      (Object.keys(next) as (keyof QueueStatus)[]).some((key) => next[key] !== this.status[key]) ||
      Object.keys(next).length !== Object.keys(this.status).length;
    this.status = next;
    if (changed) this.deps.onStatus(this.snapshot);
  }
}
