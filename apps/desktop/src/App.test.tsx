import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { App } from "./App";

// Smoke test: proves the test toolchain (Vitest + JSX + React) is wired correctly.
// It is not feature coverage.
describe("App shell", () => {
  it("renders the product name", () => {
    expect(renderToString(<App />)).toContain("DevPulse AI");
  });
});
