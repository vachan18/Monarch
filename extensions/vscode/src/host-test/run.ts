/**
 * End-to-end test of the built extension in a real VS Code extension host.
 *
 * Starts an isolated VS Code (temporary user data, extensions and workspace folders) with
 * `MONARCH_DATA_DIR` pointing at a temporary directory, so nothing reaches a real Monarch.
 * A fake event service records every request. It starts only after VS Code is up, so the
 * extension has to buffer and then reconnect when the service file changes. `suite.ts` drives
 * terminals, tasks, saves and the Copilot tool inside VS Code; after VS Code exits (which runs
 * the extension's shutdown), the recorded events are checked here.
 *
 * Usage: `pnpm test:host`. Set `VSCODE_EXECUTABLE` if VS Code is not at its default location.
 */

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import * as http from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const TOKEN = "cd".repeat(32);
/** Exposed to VS Code in a sensitive variable and used in a task name; must be redacted. */
const PLANTED = "planted-host-secret-42";
/** How long VS Code runs before the fake Monarch starts. */
const SERVER_DELAY_MS = 6000;

interface Recorded {
  status: number;
  authorized: boolean;
  host: string | undefined;
  body: Record<string, unknown>;
  raw: string;
}

function vscodeExecutable(): string {
  const configured = process.env.VSCODE_EXECUTABLE;
  if (configured) return configured;
  const candidates = [
    join(process.env.LOCALAPPDATA ?? "", "Programs", "Microsoft VS Code", "Code.exe"),
    "C:\\Program Files\\Microsoft VS Code\\Code.exe",
    "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
    "/usr/share/code/code",
  ];
  const found = candidates.find((c) => c && existsSync(c));
  if (!found) throw new Error("VS Code not found; set VSCODE_EXECUTABLE");
  return found;
}

async function freePort(): Promise<number> {
  const probe = http.createServer();
  await new Promise<void>((r) => probe.listen(0, "127.0.0.1", r));
  const { port } = probe.address() as AddressInfo;
  await new Promise((r) => probe.close(r));
  return port;
}

function startFakeMonarch(port: number, recorded: Recorded[]): Promise<http.Server> {
  const seen = new Set<string>();
  const server = http.createServer((req, res) => {
    let raw = "";
    req.on("data", (c: Buffer) => (raw += c.toString()));
    req.on("end", () => {
      if (req.method === "GET" && req.url === "/v1/health") {
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end('{"status":"ok","schemaVersion":2}');
        return;
      }
      const authorized = req.headers.authorization === `Bearer ${TOKEN}`;
      let body: Record<string, unknown> = {};
      try {
        body = JSON.parse(raw) as Record<string, unknown>;
      } catch {
        /* recorded as empty */
      }
      const id = String(body.eventId);
      const status = !authorized ? 401 : seen.has(id) ? 200 : 202;
      if (status === 202) seen.add(id);
      recorded.push({ status, authorized, host: req.headers.host, body, raw });
      res.writeHead(status, { "Content-Type": "application/json" });
      res.end(status === 202 ? '{"status":"accepted","seq":1}' : '{"status":"duplicate"}');
    });
  });
  return new Promise((r) => server.listen(port, "127.0.0.1", () => r(server)));
}

function writeServiceFile(dataDir: string, port: number): void {
  writeFileSync(
    join(dataDir, "event-service.json"),
    JSON.stringify({ version: 1, schemaVersion: 2, host: "127.0.0.1", port, token: TOKEN }),
  );
}

async function main(): Promise<void> {
  const extensionRoot = resolve(__dirname, "../..");
  const root = mkdtempSync(join(tmpdir(), "monarch-host-test-"));
  const dataDir = join(root, "monarch-data");
  const userData = join(root, "user-data");
  const workspace = join(root, "workspace");
  for (const dir of [dataDir, join(userData, "User"), workspace])
    mkdirSync(dir, { recursive: true });
  writeFileSync(join(workspace, "notes.txt"), "hello\n");
  writeFileSync(
    join(userData, "User", "settings.json"),
    JSON.stringify({
      "monarch.copilot.statusTool": true,
      "monarch.privacy.includeCommandNames": true,
      "security.workspace.trust.enabled": false,
      "telemetry.telemetryLevel": "off",
      "update.mode": "none",
    }),
  );

  const port = await freePort();
  // Monarch "was started before" (service file present) but is not running yet.
  writeServiceFile(dataDir, port);

  const recorded: Recorded[] = [];
  let server: http.Server | undefined;
  const serverTimer = setTimeout(() => {
    void startFakeMonarch(port, recorded).then((s) => {
      server = s;
      // Monarch rewrites its service file on every start; the extension watches it.
      writeServiceFile(dataDir, port);
      console.log(`[host-test] fake Monarch started on ${port}`);
    });
  }, SERVER_DELAY_MS);

  const exe = vscodeExecutable();
  const args = [
    workspace,
    `--extensionDevelopmentPath=${extensionRoot}`,
    `--extensionTestsPath=${join(__dirname, "suite.js")}`,
    `--user-data-dir=${userData}`,
    `--extensions-dir=${join(root, "extensions")}`,
    "--disable-extensions",
    "--disable-workspace-trust",
    "--skip-welcome",
    "--skip-release-notes",
    "--disable-gpu",
  ];
  console.log(`[host-test] ${exe}`);
  const code = await new Promise<number | null>((resolveExit) => {
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      MONARCH_DATA_DIR: dataDir,
      MONARCH_HOSTTEST_TOKEN: PLANTED,
    };
    delete env.ELECTRON_RUN_AS_NODE;
    const child = spawn(exe, args, { env, stdio: "inherit", cwd: dirname(exe) });
    child.on("exit", resolveExit);
  });
  clearTimeout(serverTimer);
  await new Promise((r) => (server ? server.close(r) : r(undefined)));

  const failures = check(code, recorded);
  try {
    rmSync(root, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
  } catch {
    console.log(`[host-test] could not remove ${root}`);
  }
  if (failures.length > 0) {
    console.error(`[host-test] FAILED\n- ${failures.join("\n- ")}`);
    process.exitCode = 1;
  } else {
    console.log(`[host-test] PASSED (${recorded.length} requests)`);
  }
}

function check(code: number | null, recorded: Recorded[]): string[] {
  const failures: string[] = [];
  const expect = (ok: boolean, message: string) => {
    if (!ok) failures.push(message);
  };
  expect(code === 0, `VS Code test run exited with ${code}`);
  const events = recorded.map((r) => r.body);
  const summaries = events.map((e) => `${String(e.kind)}: ${String(e.summary ?? "")}`);
  console.log(`[host-test] received:\n  ${summaries.join("\n  ")}`);

  expect(recorded.length > 0, "no events reached the fake Monarch (reconnect failed)");
  expect(
    recorded.every((r) => r.authorized),
    "a request was sent without the right token",
  );
  expect(
    recorded.every((r) => r.host?.startsWith("127.0.0.1:") === true),
    "wrong Host header",
  );
  expect(
    events.every((e) => e.schemaVersion === 2 && e.agent === "vscode"),
    "an event has the wrong schemaVersion or agent",
  );
  const ids = recorded.filter((r) => r.status === 202).map((r) => String(r.body.eventId));
  expect(
    recorded.every((r) => r.status === 202),
    "an event was sent twice",
  );
  expect(new Set(ids).size === ids.length, "duplicate event ids");
  expect(!recorded.some((r) => r.raw.includes(PLANTED)), "the planted secret reached Monarch");

  const window = events.filter(
    (e) =>
      String(e.sessionId).startsWith("vscode-") &&
      !String(e.sessionId).startsWith("vscode-copilot-"),
  );
  const has = (pred: (e: Record<string, unknown>) => boolean, what: string) =>
    expect(window.some(pred) || events.some(pred), `missing: ${what}`);
  expect(window[0]?.kind === "session_started", "first window event is not session_started");
  expect(
    window.at(-1)?.kind === "session_ended",
    "last window event is not session_ended (shutdown flush)",
  );
  has(
    (e) => e.kind === "task_completed" && e.summary === "Idle: no tasks or commands running",
    "idle signal",
  );
  has(
    (e) => e.kind === "activity_noted" && e.summary === "Terminal opened: host-test-term",
    "terminal opened",
  );
  has(
    (e) => e.kind === "activity_noted" && e.summary === "Terminal closed: host-test-term",
    "terminal closed",
  );
  has(
    (e) => e.kind === "activity_started" && e.summary === "Task started: failing-task",
    "task started",
  );
  has(
    (e) =>
      e.kind === "activity_completed" &&
      e.summary === "Task failing-task failed (exit 3)" &&
      e.outcome === "failure",
    "failed task with exit code",
  );
  has(
    (e) =>
      e.kind === "build_completed" &&
      e.summary === "Build task build-task succeeded" &&
      e.outcome === "success",
    "build task result",
  );
  has((e) => e.kind === "activity_noted" && e.summary === "Saved notes.txt", "file save");
  has(
    (e) => e.kind === "activity_completed" && String(e.summary).includes("[REDACTED]"),
    "redacted task name",
  );
  has(
    (e) =>
      e.kind === "task_completed" &&
      String(e.sessionId).startsWith("vscode-copilot-") &&
      e.toolName === "Copilot" &&
      e.summary === "Copilot finished the task",
    "Copilot status tool event (summary withheld by default)",
  );
  // A task's own command (in the task's terminal) is reported once, as the task.
  expect(
    !events.some((e) => /^(Running|Command) (exit|echo)\b|^(exit|echo) /.test(String(e.summary))),
    "a task's command was also reported as a terminal command",
  );
  expect(
    !events.some(
      (e) =>
        e.kind === "activity_noted" &&
        /Terminal (opened|closed): (terminal|deploy|failing|build)/.test(String(e.summary)),
    ),
    "a task terminal was reported as a user terminal",
  );
  const lastTaskEnd = window
    .map((e) => e.kind === "activity_completed" && e.toolName === "Task")
    .lastIndexOf(true);
  expect(
    window.slice(lastTaskEnd + 1).some((e) => e.kind === "task_completed"),
    "no idle signal after the last task ended",
  );
  const commandEvents = events.filter(
    (e) => e.toolName === "Terminal" && e.kind !== "activity_noted",
  );
  console.log(
    commandEvents.length > 0
      ? `[host-test] shell integration events: ${commandEvents.map((e) => String(e.summary)).join(" | ")}`
      : "[host-test] shell integration did not activate in the test terminal; command events not exercised",
  );
  return failures;
}

void main().catch((error: unknown) => {
  console.error(error);
  process.exitCode = 1;
});
