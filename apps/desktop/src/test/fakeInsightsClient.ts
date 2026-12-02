import { vi } from "vitest";
import type {
  AiOutcome,
  AiProvider,
  AiStatus,
  Analytics,
  InsightPreferences,
  SummaryReport,
  SummaryScope,
} from "../lib/insights";

/** Mirrors `InsightPreferences::default()` in the backend. */
export const DEFAULT_INSIGHT_PREFERENCES: InsightPreferences = {
  aiEnabled: false,
  provider: "google",
  models: {
    google: "gemini-3.5-flash-lite",
    groq: "openai/gpt-oss-20b",
    anthropic: "claude-haiku-5-5",
  },
  aiNotificationContext: false,
  shareEventDetails: true,
  requestsPerMinute: 4,
  requestsPerDay: 200,
};

const ZERO = {
  events: 0,
  tasksCompleted: 0,
  tasksFailed: 0,
  stepsSucceeded: 0,
  stepsFailed: 0,
  stepsUnknown: 0,
  buildsPassed: 0,
  buildsFailed: 0,
  testsPassed: 0,
  testsFailed: 0,
  permissionRequests: 0,
};

export const SAMPLE_ANALYTICS: Analytics = {
  firstDay: "2026-11-26",
  lastDay: "2026-12-02",
  days: 7,
  totals: {
    ...ZERO,
    events: 40,
    tasksCompleted: 3,
    tasksFailed: 1,
    stepsSucceeded: 9,
    stepsFailed: 1,
  },
  failures: 2,
  sessions: 4,
  activeSessions: 1,
  stepSuccessRate: 0.9,
  agents: [
    {
      ...ZERO,
      agent: "claude_code",
      events: 30,
      tasksCompleted: 3,
      stepsSucceeded: 9,
      stepsFailed: 1,
      sessions: 3,
      activeSessions: 1,
      failures: 1,
      stepSuccessRate: 0.9,
    },
    {
      ...ZERO,
      agent: "antigravity",
      events: 10,
      tasksFailed: 1,
      sessions: 1,
      activeSessions: 0,
      failures: 1,
      stepSuccessRate: null,
    },
    {
      ...ZERO,
      agent: "vscode",
      sessions: 0,
      activeSessions: 0,
      failures: 0,
      stepSuccessRate: null,
    },
  ],
  projects: [
    { ...ZERO, projectId: 1, name: "api", events: 30, tasksCompleted: 3, sessions: 3, failures: 1 },
    { ...ZERO, projectId: null, name: "No project", events: 10, sessions: 1, failures: 1 },
  ],
  daily: [
    "2026-11-26",
    "2026-11-27",
    "2026-11-28",
    "2026-11-29",
    "2026-11-30",
    "2026-12-01",
    "2026-12-02",
  ].map((day, n) => ({
    day,
    sessions: n === 6 ? 2 : 0,
    events: n === 6 ? 40 : 0,
    tasksCompleted: n === 6 ? 3 : 0,
    tasksFailed: n === 6 ? 1 : 0,
    failures: n === 6 ? 2 : 0,
  })),
  weekly: [
    {
      firstDay: "2026-11-26",
      lastDay: "2026-12-02",
      events: 40,
      tasksCompleted: 3,
      tasksFailed: 1,
      failures: 2,
    },
  ],
};

/** In-memory stand-in for the intelligence backend. */
export function fakeInsightsClient({
  ai = { status: "notRequested" },
  generated = {
    status: "generated",
    text: "Claude Code modified the authentication middleware and ran tests.",
    provider: "google",
    model: "gemini-3.5-flash-lite",
    cached: false,
    generatedAtMs: 1,
  },
}: { ai?: AiOutcome; generated?: AiOutcome } = {}) {
  const keys = new Set<AiProvider>();
  const status = (): AiStatus => ({
    enabled: true,
    provider: "google",
    model: "gemini-3.5-flash-lite",
    ready: keys.has("google"),
    providers: (["google", "groq", "anthropic"] as const).map((provider) => ({
      provider,
      label: provider,
      keyConfigured: keys.has(provider),
      defaultModel: DEFAULT_INSIGHT_PREFERENCES.models[provider],
    })),
    lastError: null,
    requestsToday: 0,
    requestsPerDay: 200,
    requestsPerMinute: 4,
  });
  return {
    analytics: vi.fn(async (_days: number) => SAMPLE_ANALYTICS),
    summary: vi.fn(async (scope: SummaryScope, useAi: boolean): Promise<SummaryReport> => ({
      scope,
      title: "Report",
      fromMs: 0,
      toMs: 1,
      observed: ["5 recorded events from Claude Code (5).", "1 task completed."],
      eventCount: 5,
      truncated: false,
      ai: useAi ? generated : ai,
    })),
    status: vi.fn(async () => status()),
    setKey: vi.fn(async (provider: AiProvider, _key: string) => {
      keys.add(provider);
      return status();
    }),
    removeKey: vi.fn(async (provider: AiProvider) => {
      keys.delete(provider);
      return status();
    }),
    clearCache: vi.fn(async () => 0),
  };
}
