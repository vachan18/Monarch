import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import type { AgentKind } from "@monarch/event-schema";

/** Mirrors `monarch_insights::AiProvider`. */
export const AI_PROVIDERS = ["google", "groq", "anthropic"] as const;
export type AiProvider = (typeof AI_PROVIDERS)[number];

export const PROVIDER_META: Record<AiProvider, { label: string; keyHint: string; note: string }> = {
  google: {
    label: "Google AI",
    keyHint: "Create a key in Google AI Studio",
    note: "Free tier available for Flash-Lite models.",
  },
  groq: {
    label: "Groq",
    keyHint: "Create a key in the GroqCloud console",
    note: "Free plan available with request limits.",
  },
  anthropic: {
    label: "Anthropic",
    keyHint: "Create a key in the Claude Console",
    note: "Paid API usage. A Claude subscription does not include API access.",
  },
};

/** Mirrors `monarch_insights::InsightPreferences` (camelCase). */
export interface InsightPreferences {
  aiEnabled: boolean;
  provider: AiProvider;
  models: Record<AiProvider, string>;
  aiNotificationContext: boolean;
  shareEventDetails: boolean;
  requestsPerMinute: number;
  requestsPerDay: number;
}

/** Same rule as `is_valid_model_id` in the backend. */
export function isValidModelId(model: string): boolean {
  return (
    model.length > 0 &&
    model.length <= 100 &&
    !model.startsWith("/") &&
    !model.includes("..") &&
    !model.includes("//") &&
    /^[A-Za-z0-9._:/-]+$/.test(model)
  );
}

export interface ProviderStatus {
  provider: AiProvider;
  label: string;
  keyConfigured: boolean;
  defaultModel: string;
}

/** Mirrors `monarch_insights::AiStatus`. Keys are never sent to the UI. */
export interface AiStatus {
  enabled: boolean;
  provider: AiProvider;
  model: string;
  ready: boolean;
  providers: ProviderStatus[];
  lastError: string | null;
  requestsToday: number;
  requestsPerDay: number;
  requestsPerMinute: number;
}

/** Mirrors `monarch_insights::analytics::Counters`. */
export interface Counters {
  events: number;
  tasksCompleted: number;
  tasksFailed: number;
  stepsSucceeded: number;
  stepsFailed: number;
  stepsUnknown: number;
  buildsPassed: number;
  buildsFailed: number;
  testsPassed: number;
  testsFailed: number;
  permissionRequests: number;
}

export interface AgentStats extends Counters {
  agent: AgentKind;
  sessions: number;
  activeSessions: number;
  failures: number;
  stepSuccessRate: number | null;
}

export interface ProjectStats extends Counters {
  projectId: number | null;
  name: string;
  sessions: number;
  failures: number;
}

export interface DayStats {
  day: string;
  sessions: number;
  events: number;
  tasksCompleted: number;
  tasksFailed: number;
  failures: number;
}

export interface WeekStats {
  firstDay: string;
  lastDay: string;
  events: number;
  tasksCompleted: number;
  tasksFailed: number;
  failures: number;
}

/** Mirrors `monarch_insights::Analytics`. */
export interface Analytics {
  firstDay: string;
  lastDay: string;
  days: number;
  totals: Counters;
  failures: number;
  sessions: number;
  activeSessions: number;
  stepSuccessRate: number | null;
  agents: AgentStats[];
  projects: ProjectStats[];
  daily: DayStats[];
  weekly: WeekStats[];
}

/** Mirrors `monarch_insights::SummaryScope`. */
export type SummaryScope =
  | { kind: "recent"; hours: number }
  | { kind: "session"; agent: AgentKind; sessionId: string }
  | { kind: "project"; projectId: number; days: number }
  | { kind: "daily"; daysAgo: number }
  | { kind: "errors"; days: number };

/** Mirrors `monarch_insights::AiOutcome`. */
export type AiOutcome =
  | { status: "disabled" }
  | { status: "notRequested" }
  | { status: "noKey"; provider: AiProvider }
  | { status: "noActivity" }
  | { status: "limited"; message: string }
  | { status: "failed"; message: string }
  | {
      status: "generated";
      text: string;
      provider: AiProvider;
      model: string;
      cached: boolean;
      generatedAtMs: number;
    };

/** Mirrors `monarch_insights::SummaryReport`. */
export interface SummaryReport {
  scope: SummaryScope;
  title: string;
  fromMs: number | null;
  toMs: number | null;
  observed: string[];
  eventCount: number;
  truncated: boolean;
  ai: AiOutcome;
}

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export interface InsightsClient {
  analytics(days: number): Promise<Analytics>;
  summary(scope: SummaryScope, useAi: boolean): Promise<SummaryReport>;
  status(): Promise<AiStatus>;
  setKey(provider: AiProvider, apiKey: string): Promise<AiStatus>;
  removeKey(provider: AiProvider): Promise<AiStatus>;
  clearCache(): Promise<number>;
}

/** Typed wrapper around the intelligence commands; names must match `build.rs`. */
export function createInsightsClient(invoke: Invoke = tauriInvoke): InsightsClient {
  return {
    analytics: (days) => invoke("get_analytics", { days }),
    summary: (scope, useAi) => invoke("get_summary", { scope, useAi }),
    status: () => invoke("get_ai_status"),
    setKey: (provider, apiKey) => invoke("set_ai_api_key", { provider, apiKey }),
    removeKey: (provider) => invoke("remove_ai_api_key", { provider }),
    clearCache: () => invoke("clear_ai_cache"),
  };
}

/** A measured ratio as a whole percentage, or an em dash when there is no data. */
export function formatRate(rate: number | null): string {
  return rate === null ? "—" : `${Math.round(rate * 100)}%`;
}

/** Plain-language explanation of why there is no AI summary. `null` when there is one. */
export function aiOutcomeMessage(outcome: AiOutcome): string | null {
  switch (outcome.status) {
    case "generated":
      return null;
    case "disabled":
      return "AI summaries are off. Turn them on in Settings to add an AI interpretation.";
    case "notRequested":
      return "Generate an AI summary of these facts on demand.";
    case "noKey":
      return `Add a ${PROVIDER_META[outcome.provider].label} API key in Settings to generate AI summaries.`;
    case "noActivity":
      return "Nothing to summarize: no activity was recorded for this period.";
    case "limited":
    case "failed":
      return outcome.message;
  }
}
