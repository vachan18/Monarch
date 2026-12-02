import { describe, expect, it, vi } from "vitest";
import buildRs from "../../src-tauri/build.rs?raw";
import dashboardCapability from "../../src-tauri/capabilities/dashboard.json";
import { aiOutcomeMessage, createInsightsClient, formatRate, isValidModelId } from "./insights";

function setup() {
  const invoke = vi.fn(async () => undefined);
  return { invoke, client: createInsightsClient(invoke as never) };
}

describe("insights client", () => {
  it("calls the backend commands with the expected arguments", async () => {
    const { invoke, client } = setup();
    await client.analytics(7);
    await client.summary({ kind: "daily", daysAgo: 0 }, false);
    await client.status();
    await client.setKey("groq", "gsk_test");
    await client.removeKey("groq");
    await client.clearCache();
    expect(invoke.mock.calls).toEqual([
      ["get_analytics", { days: 7 }],
      ["get_summary", { scope: { kind: "daily", daysAgo: 0 }, useAi: false }],
      ["get_ai_status"],
      ["set_ai_api_key", { provider: "groq", apiKey: "gsk_test" }],
      ["remove_ai_api_key", { provider: "groq" }],
      ["clear_ai_cache"],
    ]);
  });

  it("only uses commands declared in build.rs and granted to the dashboard", async () => {
    const { invoke, client } = setup();
    await Promise.all([
      client.analytics(1),
      client.summary({ kind: "recent", hours: 1 }, true),
      client.status(),
      client.setKey("google", "k"),
      client.removeKey("google"),
      client.clearCache(),
    ]);
    const granted = dashboardCapability.permissions as string[];
    for (const [command] of invoke.mock.calls as unknown as [string][]) {
      expect(buildRs).toContain(`"${command}"`);
      expect(granted).toContain(`allow-${command.replaceAll("_", "-")}`);
    }
    expect(buildRs).toContain('"set_insight_preferences"');
    expect(granted).toContain("allow-set-insight-preferences");
  });
});

describe("helpers", () => {
  it("validates model ids like the backend", () => {
    expect(isValidModelId("gemini-3.5-flash-lite")).toBe(true);
    expect(isValidModelId("openai/gpt-oss-20b")).toBe(true);
    expect(isValidModelId("../v1/files")).toBe(false);
    expect(isValidModelId("a b")).toBe(false);
    expect(isValidModelId("")).toBe(false);
  });

  it("formats measured rates and never invents one", () => {
    expect(formatRate(0.876)).toBe("88%");
    expect(formatRate(null)).toBe("—");
  });

  it("explains why there is no AI summary", () => {
    expect(aiOutcomeMessage({ status: "noKey", provider: "anthropic" })).toContain(
      "Anthropic API key",
    );
    expect(aiOutcomeMessage({ status: "limited", message: "daily limit" })).toBe("daily limit");
    expect(
      aiOutcomeMessage({
        status: "generated",
        text: "x",
        provider: "google",
        model: "m",
        cached: true,
        generatedAtMs: 1,
      }),
    ).toBeNull();
  });
});
