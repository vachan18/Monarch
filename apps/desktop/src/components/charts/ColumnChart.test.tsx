// @vitest-environment jsdom
import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ColumnChart, niceScale } from "./ColumnChart";

describe("niceScale", () => {
  it.each([
    [0, 4, 1],
    [1, 1, 1],
    [3, 3, 1],
    [7, 8, 2],
    [40, 40, 10],
    [123, 150, 50],
    [999, 1000, 500],
  ])("rounds %i up to %i in steps of %i", (max, nice, step) => {
    const scale = niceScale(max);
    expect(scale.max).toBeGreaterThanOrEqual(max);
    expect(scale.max % scale.step).toBe(0);
    expect(scale.max / scale.step).toBeLessThanOrEqual(4);
    expect(scale).toEqual({ max: nice, step });
  });
});

describe("ColumnChart", () => {
  const points = [
    { key: "a", short: "Mo", label: "Mon, Dec 1", values: [3, 1] },
    { key: "b", short: "Tu", label: "Tue, Dec 2", values: [0, 2] },
  ];
  const series = [
    { key: "ok", label: "Completed", className: "bg-success" },
    { key: "ko", label: "Failures", className: "bg-error" },
  ];

  it("repeats the data in a table and shows a legend", () => {
    render(<ColumnChart label="Outcomes per day" points={points} series={series} />);
    const table = screen.getByRole("table", { name: "Outcomes per day" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
    expect(within(screen.getByRole("list", { name: "Legend" })).getByText("Failures")).toBeTruthy();
  });

  it("moves the tooltip with the arrow keys", () => {
    render(<ColumnChart label="Outcomes per day" points={points} series={series} />);
    const plot = screen.getByRole("group", { name: /Outcomes per day/ });
    fireEvent.keyDown(plot, { key: "ArrowRight" });
    expect(screen.getByRole("status").textContent).toContain("Mon, Dec 1");
    fireEvent.keyDown(plot, { key: "End" });
    expect(screen.getByRole("status").textContent).toContain("Tue, Dec 2");
    expect(screen.getByRole("status").textContent).toMatch(/Total\s*2/);
    fireEvent.keyDown(plot, { key: "Escape" });
    expect(screen.queryByRole("status")).toBeNull();
  });
});
