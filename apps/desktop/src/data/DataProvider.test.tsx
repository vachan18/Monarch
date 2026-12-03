/** @vitest-environment jsdom */
import { act, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Session, Snapshot } from "../domain/types";
import { DataProvider, useData } from "./DataProvider";
import type { DataSource, SourceUpdate } from "./source";

function waitingSession(sinceMs: number): Session {
  return {
    id: "claude_code:s1",
    agent: "claude_code",
    projectId: "1",
    title: "Session s1",
    status: "waiting",
    startedAtMs: 0,
    lastActivityMs: sinceMs,
    attention: { reason: "Allow Bash?", sinceMs },
  };
}

function snapshot(sessions: Session[]): Snapshot {
  return { agents: [], sessions, events: [], projects: [], notifications: [], daily: [] };
}

/** A source the test pushes updates through. */
function controllableSource() {
  let push: ((update: SourceUpdate) => void) | null = null;
  let subscriptions = 0;
  const source: DataSource = {
    kind: "live",
    subscribe(signal, onUpdate) {
      subscriptions += 1;
      push = onUpdate;
      signal.addEventListener("abort", () => (push = null));
    },
  };
  return {
    source,
    push: (update: SourceUpdate) => act(() => push?.(update)),
    subscriptions: () => subscriptions,
  };
}

function Probe() {
  const { state, acknowledgeAttention, reload } = useData();
  return (
    <div>
      <p data-testid="state">
        {state.status === "ready"
          ? `${state.link}:${state.snapshot.sessions.map((s) => s.status).join(",")}`
          : state.status === "error"
            ? `error:${state.message}`
            : "loading"}
      </p>
      <button onClick={() => acknowledgeAttention("claude_code:s1")}>ack</button>
      <button onClick={reload}>reload</button>
    </div>
  );
}

const text = () => screen.getByTestId("state").textContent;

describe("DataProvider", () => {
  it("shows loading, then each pushed update", () => {
    const { source, push } = controllableSource();
    render(
      <DataProvider source={source}>
        <Probe />
      </DataProvider>,
    );
    expect(text()).toBe("loading");
    push({ status: "error", message: "refused" });
    expect(text()).toBe("error:refused");
    push({ status: "ready", link: "online", snapshot: snapshot([waitingSession(5)]) });
    expect(text()).toBe("online:waiting");
    push({ status: "ready", link: "offline", snapshot: snapshot([waitingSession(5)]) });
    expect(text()).toBe("offline:waiting");
  });

  it("keeps an acknowledged request hidden across updates, but shows a new one", () => {
    const { source, push } = controllableSource();
    render(
      <DataProvider source={source}>
        <Probe />
      </DataProvider>,
    );
    push({ status: "ready", link: "online", snapshot: snapshot([waitingSession(5)]) });
    act(() => screen.getByText("ack").click());
    expect(text()).toBe("online:idle");

    // A live update with the same request keeps it acknowledged.
    push({ status: "ready", link: "online", snapshot: snapshot([waitingSession(5)]) });
    expect(text()).toBe("online:idle");

    // The agent asks again later: that is a new request.
    push({ status: "ready", link: "online", snapshot: snapshot([waitingSession(9)]) });
    expect(text()).toBe("online:waiting");
  });

  it("resubscribes on reload and ignores the previous subscription", () => {
    const { source, push, subscriptions } = controllableSource();
    render(
      <DataProvider source={source}>
        <Probe />
      </DataProvider>,
    );
    push({ status: "error", message: "refused" });
    // StrictMode is not used here, so exactly one subscription per request.
    expect(subscriptions()).toBe(1);
    act(() => screen.getByText("reload").click());
    expect(subscriptions()).toBe(2);
    expect(text()).toBe("loading");
  });

  it("keeps showing loaded data while a retry reconnects", () => {
    const { source, push, subscriptions } = controllableSource();
    render(
      <DataProvider source={source}>
        <Probe />
      </DataProvider>,
    );
    push({ status: "ready", link: "offline", snapshot: snapshot([waitingSession(5)]) });
    act(() => screen.getByText("reload").click());
    expect(subscriptions()).toBe(2);
    expect(text()).toBe("offline:waiting");
    push({ status: "ready", link: "online", snapshot: snapshot([]) });
    expect(text()).toBe("online:");
  });

  it("shows loading for a new source", () => {
    const first = controllableSource();
    const second = controllableSource();
    const { rerender } = render(
      <DataProvider source={first.source}>
        <Probe />
      </DataProvider>,
    );
    first.push({ status: "ready", link: "online", snapshot: snapshot([]) });
    rerender(
      <DataProvider source={second.source}>
        <Probe />
      </DataProvider>,
    );
    expect(text()).toBe("loading");
  });
});
