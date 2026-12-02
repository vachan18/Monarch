import { invoke as tauriInvoke } from "@tauri-apps/api/core";

/** Mirrors `Health` in `crates/monarch-claude-code/src/status.rs`. */
export type ConnectorHealth = "off" | "waiting" | "healthy" | "degraded" | "error";

/** Mirrors `InstallState` in `crates/monarch-claude-code/src/install.rs`. */
export type InstallState = "not_installed" | "installed" | "needs_repair";

/** Mirrors `ConnectorStatus` in `crates/monarch-claude-code/src/status.rs`. */
export interface ConnectorStatus {
  enabled: boolean;
  installState: InstallState | null;
  health: ConnectorHealth;
  detail: string;
  settingsPath: string;
  hooksDisabledInClaude: boolean;
  bufferedEvents: number;
  lastEventAtMs: number | null;
  lastError: { atMs: number; message: string } | null;
}

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export interface ConnectorClient {
  claudeCodeStatus(): Promise<ConnectorStatus>;
  /** Installs (or repairs) Monarch's Claude Code hooks, or removes them. */
  setClaudeCodeEnabled(enabled: boolean): Promise<ConnectorStatus>;
}

/** Command names must match `build.rs` and the dashboard capability. */
export function createConnectorClient(invoke: Invoke = tauriInvoke): ConnectorClient {
  return {
    claudeCodeStatus: () => invoke("get_claude_code_status"),
    setClaudeCodeEnabled: (enabled) => invoke("set_claude_code_enabled", { enabled }),
  };
}
