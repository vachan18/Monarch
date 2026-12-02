import { createContext, use, type ReactNode } from "react";
import type { InsightsClient } from "../lib/insights";

const InsightsContext = createContext<InsightsClient | null>(null);

/**
 * Supplies the intelligence backend (analytics, summaries, AI keys). `null` outside the
 * desktop app, where screens show that real analytics need the app.
 */
export function InsightsProvider({
  client,
  children,
}: {
  client: InsightsClient | null;
  children: ReactNode;
}) {
  return <InsightsContext value={client}>{children}</InsightsContext>;
}

export function useInsightsClient(): InsightsClient | null {
  return use(InsightsContext);
}
