/**
 * Runs inside the VS Code extension host (see `run.ts`): exercises the activity the extension
 * reports, then waits until the fake Monarch has started and received the buffered events.
 */

import * as fs from "node:fs";
import * as http from "node:http";
import * as path from "node:path";

import * as vscode from "vscode";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function until(
  condition: () => boolean | Promise<boolean>,
  timeoutMs: number,
): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await sleep(200);
  }
  return false;
}

function monarchUp(): Promise<boolean> {
  const dataDir = process.env.MONARCH_DATA_DIR ?? "";
  let port: number;
  try {
    port = (
      JSON.parse(fs.readFileSync(path.join(dataDir, "event-service.json"), "utf8")) as {
        port: number;
      }
    ).port;
  } catch {
    return Promise.resolve(false);
  }
  return new Promise((resolve) => {
    const req = http.get({ host: "127.0.0.1", port, path: "/v1/health", timeout: 500 }, (res) => {
      res.resume();
      resolve(res.statusCode === 200);
    });
    req.on("error", () => resolve(false));
    req.on("timeout", () => {
      req.destroy();
      resolve(false);
    });
  });
}

async function runTask(name: string, command: string, group?: vscode.TaskGroup): Promise<void> {
  const folder = vscode.workspace.workspaceFolders?.[0];
  if (!folder) throw new Error("no workspace folder");
  const task = new vscode.Task(
    { type: "shell" },
    folder,
    name,
    "host-test",
    new vscode.ShellExecution(command),
  );
  if (group) task.group = group;
  // A dedicated panel per task: a failed task's terminal waits for a key press, and a shared
  // panel would queue the next task behind it.
  task.presentationOptions = {
    reveal: vscode.TaskRevealKind.Never,
    panel: vscode.TaskPanelKind.Dedicated,
    close: true,
  };
  const ended = new Promise<void>((resolve) => {
    const sub = vscode.tasks.onDidEndTask((e) => {
      if (e.execution.task.name === name) {
        sub.dispose();
        resolve();
      }
    });
  });
  await vscode.tasks.executeTask(task);
  await Promise.race([ended, sleep(20_000)]);
}

/** Logs the raw VS Code events, to diagnose ordering when an assertion fails. */
function traceEvents(): vscode.Disposable {
  const ids = new WeakMap<object, number>();
  let next = 0;
  const id = (o: object) => {
    if (!ids.has(o)) ids.set(o, ++next);
    return ids.get(o);
  };
  const log = (text: string) => console.log(`[trace ${Date.now() % 100000}] ${text}`);
  return vscode.Disposable.from(
    vscode.window.onDidOpenTerminal((t) => log(`terminal#${id(t)} open "${t.name}"`)),
    vscode.window.onDidCloseTerminal((t) => log(`terminal#${id(t)} close "${t.name}"`)),
    vscode.window.onDidStartTerminalShellExecution((e) =>
      log(`exec#${id(e.execution)} start in terminal#${id(e.terminal)}`),
    ),
    vscode.window.onDidEndTerminalShellExecution((e) =>
      log(`exec#${id(e.execution)} end ${e.exitCode} in terminal#${id(e.terminal)}`),
    ),
    vscode.tasks.onDidStartTask((e) =>
      log(`task#${id(e.execution)} start ${e.execution.task.name}`),
    ),
    vscode.tasks.onDidEndTaskProcess((e) =>
      log(`task#${id(e.execution)} process end ${e.exitCode}`),
    ),
    vscode.tasks.onDidEndTask((e) => log(`task#${id(e.execution)} end ${e.execution.task.name}`)),
  );
}

export async function run(): Promise<void> {
  const trace = traceEvents();
  const extension = vscode.extensions.getExtension("monarch.monarch-vscode");
  if (!extension) throw new Error("extension not found");
  await extension.activate();

  // Terminal lifecycle, plus a command when shell integration activates.
  const terminal = vscode.window.createTerminal({ name: "host-test-term" });
  terminal.show();
  const integrated = await until(() => terminal.shellIntegration !== undefined, 15_000);
  if (integrated && terminal.shellIntegration) {
    const execution = terminal.shellIntegration.executeCommand("node --version");
    await new Promise<void>((resolve) => {
      const sub = vscode.window.onDidEndTerminalShellExecution((e) => {
        if (e.execution === execution) {
          sub.dispose();
          resolve();
        }
      });
      setTimeout(resolve, 10_000);
    });
  }
  terminal.dispose();
  await sleep(500);

  // Tasks: a failing one, a build, and one whose name carries a secret.
  await runTask("failing-task", "exit 3");
  await runTask("build-task", "echo built", vscode.TaskGroup.Build);
  await runTask(`deploy ${process.env.MONARCH_HOSTTEST_TOKEN ?? ""}`, "echo deployed");

  // A save.
  const folder = vscode.workspace.workspaceFolders?.[0];
  if (!folder) throw new Error("no workspace folder");
  const document = await vscode.workspace.openTextDocument(
    vscode.Uri.joinPath(folder.uri, "notes.txt"),
  );
  const editor = await vscode.window.showTextDocument(document);
  await editor.edit((edit) => edit.insert(new vscode.Position(0, 0), "edited "));
  await document.save();

  // The Copilot status tool, invoked the way the agent would (summary withheld by default).
  await vscode.lm.invokeTool("monarch_report_status", {
    input: { status: "completed", summary: "Host test summary" },
    toolInvocationToken: undefined,
  });

  // Monarch starts late: wait for it, then for the buffered events to be delivered.
  if (!(await until(monarchUp, 30_000))) throw new Error("fake Monarch never came up");
  await sleep(4000);
  trace.dispose();
}
