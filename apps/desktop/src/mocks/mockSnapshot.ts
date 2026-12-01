/**
 * PREVIEW DATA ONLY. Realistic but fabricated sessions used to design and review the UI
 * before the event engine is connected. Nothing outside `src/mocks` may import from here
 * except the composition roots (`main.tsx`, `widget/main.tsx`).
 */
import { AGENT_KINDS } from "@devpulse/event-schema";
import type {
  ActivityEvent,
  AgentKind,
  AppNotification,
  DailyActivity,
  EventKind,
  Project,
  Session,
  Severity,
  Snapshot,
} from "../domain/types";
import { startOfDay } from "../lib/format";

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

const PROJECTS: Omit<Project, "lastActivityMs">[] = [
  {
    id: "p-devpulse",
    name: "devpulse-ai",
    path: "C:\\Users\\dev\\code\\devpulse-ai",
    branch: "feature/event-engine",
    language: "Rust · TypeScript",
  },
  {
    id: "p-payments",
    name: "payments-api",
    path: "C:\\Users\\dev\\code\\payments-api",
    branch: "fix/idempotency-keys",
    language: "Go",
  },
  {
    id: "p-checkout",
    name: "mobile-checkout",
    path: "C:\\Users\\dev\\code\\mobile-checkout",
    branch: "feature/wallet-sheet",
    language: "TypeScript · React Native",
  },
  {
    id: "p-docs",
    name: "docs-site",
    path: "C:\\Users\\dev\\code\\docs-site",
    branch: "main",
    language: "MDX · Astro",
  },
];

type Step = [
  offsetMin: number,
  kind: EventKind,
  summary: string,
  tool?: string,
  severity?: Severity,
];

interface SessionScript extends Omit<
  Session,
  "lastActivityMs" | "promptCount" | "toolCalls" | "startedAtMs" | "endedAtMs"
> {
  startedAgoMin: number;
  steps: Step[];
}

const SCRIPTS: SessionScript[] = [
  {
    id: "s-1042",
    agent: "claude_code",
    projectId: "p-devpulse",
    title: "Broadcast session updates over WebSocket",
    status: "running",
    startedAgoMin: 42,
    currentTool: "Bash",
    branch: "feature/event-engine",
    model: "Opus 5.5",
    filesChanged: 7,
    steps: [
      [0, "session_started", "Session started in devpulse-ai"],
      [1, "prompt_submitted", "Prompt submitted · add a broadcast channel for session updates"],
      [2, "tool_started", "Reading crates/devpulse-events/src/lib.rs", "Read"],
      [3, "tool_completed", "Read 214 lines", "Read", "success"],
      [6, "tool_started", "Searching for SessionStore usages", "Grep"],
      [6, "tool_completed", "12 matches in 4 files", "Grep", "success"],
      [11, "tool_started", "Editing src-tauri/src/events/broadcast.rs", "Edit"],
      [13, "tool_completed", "Added BroadcastHub with bounded channel (256)", "Edit", "success"],
      [19, "tool_started", "Editing src-tauri/src/lib.rs", "Edit"],
      [20, "tool_completed", "Registered hub in app state", "Edit", "success"],
      [27, "tool_started", "cargo clippy --workspace -- -D warnings", "Bash"],
      [29, "tool_completed", "Clippy passed", "Bash", "success"],
      [34, "turn_completed", "Turn completed · 5 files changed"],
      [35, "prompt_submitted", "Prompt submitted · add tests for slow subscribers"],
      [38, "tool_started", "Writing tests/broadcast.rs", "Write"],
      [39, "tool_completed", "Created tests/broadcast.rs", "Write", "success"],
      [41, "tool_started", "cargo test -p devpulse-desktop broadcast", "Bash"],
    ],
  },
  {
    id: "s-1039",
    agent: "claude_code",
    projectId: "p-payments",
    title: "Make refund endpoint idempotent",
    status: "waiting",
    startedAgoMin: 26,
    branch: "fix/idempotency-keys",
    model: "Sonnet 5.5",
    filesChanged: 3,
    attention: {
      reason: "Claude needs your permission to use Bash: go test ./... -race",
      sinceMs: 0,
    },
    steps: [
      [0, "session_started", "Session started in payments-api"],
      [1, "prompt_submitted", "Prompt submitted · refunds retried by the client double-charge"],
      [3, "tool_started", "Reading internal/refunds/handler.go", "Read"],
      [3, "tool_completed", "Read 388 lines", "Read", "success"],
      [9, "tool_started", "Editing internal/refunds/handler.go", "Edit"],
      [12, "tool_completed", "Store Idempotency-Key with 24h TTL", "Edit", "success"],
      [16, "tool_started", "Editing internal/refunds/handler_test.go", "Edit"],
      [18, "tool_completed", "Added replay test cases", "Edit", "success"],
      [
        23,
        "notification",
        "Permission requested · Bash: go test ./... -race",
        undefined,
        "warning",
      ],
    ],
  },
  {
    id: "s-0871",
    agent: "antigravity",
    projectId: "p-checkout",
    title: "Add wallet payment sheet to checkout",
    status: "running",
    startedAgoMin: 64,
    currentTool: "Edit",
    branch: "feature/wallet-sheet",
    model: "Gemini",
    filesChanged: 11,
    steps: [
      [0, "session_started", "Agent task started in mobile-checkout"],
      [1, "prompt_submitted", "Task · add a wallet sheet behind the checkout feature flag"],
      [5, "tool_started", "Planning implementation", "Plan"],
      [8, "tool_completed", "Plan created · 6 steps", "Plan", "success"],
      [14, "tool_started", "Editing src/checkout/WalletSheet.tsx", "Edit"],
      [22, "tool_completed", "Created WalletSheet component", "Edit", "success"],
      [30, "tool_started", "Running yarn test checkout", "Terminal"],
      [33, "tool_completed", "2 tests failed", "Terminal", "error"],
      [41, "tool_started", "Editing src/checkout/useWallet.ts", "Edit"],
      [44, "tool_completed", "Fixed async state race", "Edit", "success"],
      [51, "tool_started", "Running yarn test checkout", "Terminal"],
      [53, "tool_completed", "All 48 tests passed", "Terminal", "success"],
      [62, "tool_started", "Editing src/checkout/CheckoutScreen.tsx", "Edit"],
    ],
  },
  {
    id: "s-2210",
    agent: "vscode",
    projectId: "p-docs",
    title: "Rewrite the quick-start guide",
    status: "idle",
    startedAgoMin: 55,
    branch: "main",
    model: "Copilot agent",
    filesChanged: 2,
    steps: [
      [0, "session_started", "Chat session started in docs-site"],
      [1, "prompt_submitted", "Prompt submitted · simplify install steps for Windows"],
      [4, "tool_started", "Editing src/content/docs/quick-start.mdx", "Edit"],
      [9, "tool_completed", "Rewrote installation section", "Edit", "success"],
      [24, "prompt_submitted", "Prompt submitted · add a troubleshooting table"],
      [29, "tool_started", "Editing src/content/docs/quick-start.mdx", "Edit"],
      [36, "tool_completed", "Added troubleshooting table", "Edit", "success"],
      [37, "turn_completed", "Response completed"],
    ],
  },
  {
    id: "s-1031",
    agent: "claude_code",
    projectId: "p-devpulse",
    title: "Fix clippy warnings in storage crate",
    status: "completed",
    startedAgoMin: 210,
    model: "Sonnet 5.5",
    branch: "feature/event-engine",
    filesChanged: 4,
    steps: [
      [0, "session_started", "Session started in devpulse-ai"],
      [1, "prompt_submitted", "Prompt submitted · fix the clippy warnings in devpulse-storage"],
      [4, "tool_started", "cargo clippy -p devpulse-storage", "Bash"],
      [5, "tool_completed", "9 warnings", "Bash", "warning"],
      [9, "tool_started", "Editing crates/devpulse-storage/src/lib.rs", "Edit"],
      [16, "tool_completed", "Replaced unwrap() with typed errors", "Edit", "success"],
      [19, "tool_started", "cargo test -p devpulse-storage", "Bash"],
      [21, "tool_completed", "23 tests passed", "Bash", "success"],
      [22, "turn_completed", "Turn completed · 4 files changed"],
      [23, "session_ended", "Session ended"],
    ],
  },
  {
    id: "s-2198",
    agent: "vscode",
    projectId: "p-payments",
    title: "Table tests for refund handler",
    status: "completed",
    startedAgoMin: 26 * 60,
    model: "Copilot agent",
    branch: "fix/idempotency-keys",
    filesChanged: 1,
    steps: [
      [0, "session_started", "Chat session started in payments-api"],
      [1, "prompt_submitted", "Prompt submitted · convert refund tests to table tests"],
      [3, "tool_started", "Editing internal/refunds/handler_test.go", "Edit"],
      [11, "tool_completed", "Converted 14 cases", "Edit", "success"],
      [13, "tool_started", "go test ./internal/refunds/...", "Terminal"],
      [14, "tool_completed", "ok internal/refunds 0.41s", "Terminal", "success"],
      [15, "session_ended", "Session ended"],
    ],
  },
  {
    id: "s-0864",
    agent: "antigravity",
    projectId: "p-docs",
    title: "Migrate search index to Pagefind",
    status: "failed",
    startedAgoMin: 29 * 60,
    model: "Gemini",
    branch: "main",
    filesChanged: 5,
    steps: [
      [0, "session_started", "Agent task started in docs-site"],
      [1, "prompt_submitted", "Task · replace the Algolia index with Pagefind"],
      [6, "tool_started", "Editing astro.config.mjs", "Edit"],
      [10, "tool_completed", "Added Pagefind integration", "Edit", "success"],
      [14, "tool_started", "Running pnpm build", "Terminal"],
      [17, "tool_completed", "Build failed · missing data-pagefind-body", "Terminal", "error"],
      [18, "session_ended", "Task stopped with errors", undefined, "error"],
    ],
  },
  {
    id: "s-1017",
    agent: "claude_code",
    projectId: "p-checkout",
    title: "Upgrade navigation library",
    status: "completed",
    startedAgoMin: 50 * 60,
    model: "Opus 5.5",
    branch: "main",
    filesChanged: 18,
    steps: [
      [0, "session_started", "Session started in mobile-checkout"],
      [1, "prompt_submitted", "Prompt submitted · upgrade the navigation library to v8"],
      [5, "tool_started", "Reading package.json", "Read"],
      [5, "tool_completed", "Read 96 lines", "Read", "success"],
      [12, "tool_started", "yarn upgrade @app/navigation@8", "Bash"],
      [14, "tool_completed", "Upgraded 3 packages", "Bash", "success"],
      [31, "tool_started", "Editing 15 screen files", "MultiEdit"],
      [48, "tool_completed", "Migrated linking config", "MultiEdit", "success"],
      [52, "turn_completed", "Turn completed · 18 files changed"],
      [53, "session_ended", "Session ended"],
    ],
  },
];

/** Deterministic PRNG so the preview (and its tests) are stable. */
function seeded(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1_664_525 + 1_013_904_223) % 4_294_967_296;
    return state / 4_294_967_296;
  };
}

function buildDaily(nowMs: number): DailyActivity[] {
  const random = seeded(7);
  const today = startOfDay(nowMs);
  return Array.from({ length: 14 }, (_, index) => {
    const dayMs = startOfDay(today - (13 - index) * DAY + HOUR * 12);
    const weekend = [0, 6].includes(new Date(dayMs).getDay());
    const scale = weekend ? 0.3 : 1;
    const minutes = {
      claude_code: Math.round((90 + random() * 120) * scale),
      antigravity: Math.round((25 + random() * 70) * scale),
      vscode: Math.round((30 + random() * 60) * scale),
    } satisfies Record<AgentKind, number>;
    return { dayMs, minutes, sessions: Math.round((6 + random() * 8) * scale) };
  });
}

/** Builds the preview snapshot relative to `nowMs`. */
export function createMockSnapshot(nowMs: number): Snapshot {
  const sessions: Session[] = [];
  const events: ActivityEvent[] = [];

  for (const script of SCRIPTS) {
    const startedAtMs = nowMs - script.startedAgoMin * MIN;
    const { steps, startedAgoMin: _ignored, ...base } = script;
    steps.forEach(([offset, kind, summary, toolName, severity], index) => {
      events.push({
        id: `${script.id}-e${index}`,
        sessionId: script.id,
        agent: script.agent,
        projectId: script.projectId,
        kind,
        occurredAtMs: startedAtMs + offset * MIN,
        toolName,
        summary,
        severity: severity ?? (kind === "notification" ? "warning" : "info"),
      });
    });
    const last = steps[steps.length - 1];
    const lastActivityMs = startedAtMs + (last?.[0] ?? 0) * MIN;
    sessions.push({
      ...base,
      startedAtMs,
      lastActivityMs,
      endedAtMs:
        script.status === "completed" || script.status === "failed" ? lastActivityMs : undefined,
      attention: script.attention && { ...script.attention, sinceMs: lastActivityMs },
      promptCount: steps.filter(([, kind]) => kind === "prompt_submitted").length,
      toolCalls: steps.filter(([, kind]) => kind === "tool_started").length,
    });
  }

  const projects: Project[] = PROJECTS.map((project) => ({
    ...project,
    lastActivityMs: Math.max(
      0,
      ...sessions.filter((s) => s.projectId === project.id).map((s) => s.lastActivityMs),
    ),
  }));

  const notifications: AppNotification[] = [
    {
      id: "n-1",
      kind: "attention",
      title: "Claude Code needs your input",
      body: "payments-api · Permission requested for Bash: go test ./... -race",
      agent: "claude_code",
      sessionId: "s-1039",
      createdAtMs: nowMs - 3 * MIN,
      read: false,
    },
    {
      id: "n-2",
      kind: "info",
      title: "Antigravity tests recovered",
      body: "mobile-checkout · All 48 checkout tests passed after a fix",
      agent: "antigravity",
      sessionId: "s-0871",
      createdAtMs: nowMs - 11 * MIN,
      read: false,
    },
    {
      id: "n-3",
      kind: "completed",
      title: "VS Code finished responding",
      body: "docs-site · Added troubleshooting table to the quick-start guide",
      agent: "vscode",
      sessionId: "s-2210",
      createdAtMs: nowMs - 18 * MIN,
      read: false,
    },
    {
      id: "n-4",
      kind: "completed",
      title: "Claude Code session completed",
      body: "devpulse-ai · Fixed clippy warnings in the storage crate (4 files)",
      agent: "claude_code",
      sessionId: "s-1031",
      createdAtMs: nowMs - 187 * MIN,
      read: true,
    },
    {
      id: "n-5",
      kind: "failed",
      title: "Antigravity task stopped with errors",
      body: "docs-site · Build failed: missing data-pagefind-body",
      agent: "antigravity",
      sessionId: "s-0864",
      createdAtMs: nowMs - (29 * 60 - 18) * MIN,
      read: true,
    },
  ];

  return {
    agents: [
      {
        agent: "claude_code",
        status: "connected",
        integration: "Lifecycle hooks",
        lastSeenMs: nowMs - 20_000,
      },
      {
        agent: "antigravity",
        status: "connected",
        integration: "Agent hooks",
        lastSeenMs: nowMs - 60_000,
      },
      {
        agent: "vscode",
        status: "connected",
        integration: "VS Code extension",
        lastSeenMs: nowMs - 18 * MIN,
      },
    ],
    sessions,
    events,
    projects,
    notifications,
    daily: buildDaily(nowMs),
  };
}

export function createEmptySnapshot(): Snapshot {
  return {
    agents: AGENT_KINDS.map((agent) => ({
      agent,
      status: "not_configured",
      integration:
        agent === "claude_code"
          ? "Lifecycle hooks"
          : agent === "antigravity"
            ? "Agent hooks"
            : "VS Code extension",
    })),
    sessions: [],
    events: [],
    projects: [],
    notifications: [],
    daily: [],
  };
}
