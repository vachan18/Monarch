// @vitest-environment jsdom
import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { SessionStatus } from "../domain/types";
import { StatusDot } from "./StatusIndicator";

function pulseOf(container: HTMLElement) {
  return container.querySelector(".animate-ping");
}

describe("StatusDot", () => {
  // An endless pulse kept the GPU and CPU busy for as long as any session was running.
  it.each<SessionStatus>(["running", "waiting"])("%s: pulses a few times, then rests", (status) => {
    const { container } = render(<StatusDot status={status} />);
    expect(pulseOf(container)?.className).toContain("[animation-iteration-count:3]");
  });

  it("does not pulse when the session is not live", () => {
    const { container } = render(<StatusDot status="completed" />);
    expect(pulseOf(container)).toBeNull();
  });

  it("pulses again when the status changes, but not on other re-renders", () => {
    const { container, rerender } = render(<StatusDot status="running" />);
    const first = pulseOf(container);
    rerender(<StatusDot status="running" />);
    expect(pulseOf(container)).toBe(first);
    rerender(<StatusDot status="waiting" />);
    expect(pulseOf(container)).not.toBe(first);
  });
});
