import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { enqueueCli } from "./queue";
import type { CliMessage, Json, Schedule, SettingsShow } from "./types";

export type Request =
  | { command: "status"; list: boolean }
  | { command: "outbox" }
  | { command: "runs"; limit?: number }
  | { command: "settings-show" }
  | { command: "settings-save" }
  | { command: "update-database" }
  | { command: "run"; dry_run: boolean }
  | { command: "send" }
  | { command: "check-account"; name: string; draft: boolean }
  | { command: "check-mail"; draft: boolean }
  | { command: "check-folder"; path: string }
  | { command: "test-mail" }
  | { command: "resolve"; id: number; sent: boolean }
  | { command: "resend"; id: number }
  | { command: "forget-account"; name: string }
  | { command: "forget-mail" }
  | { command: "reset"; trial: boolean };

export async function start(request: Request, config?: string): Promise<void> {
  await invoke("cli_start", { request, config: config ?? null });
}

export async function answer(question: number, value: unknown): Promise<void> {
  await invoke("cli_answer", { question, answer: value });
}

export async function cancel(): Promise<void> {
  await invoke("cli_cancel");
}

export function onMessage(handler: (message: CliMessage) => void): Promise<UnlistenFn> {
  return listen<CliMessage>("cli-message", (event) => handler(event.payload));
}

export function onFinished(handler: () => void): Promise<UnlistenFn> {
  return listen("cli-finished", () => handler());
}

export function onCloseRequest(handler: () => void): Promise<UnlistenFn> {
  return listen("close-requested", () => handler());
}

export async function settingsShow(): Promise<SettingsShow> {
  const result = await runOnce({ command: "settings-show" });
  if (!result.success || !result.data) {
    throw new Error(result.error?.message ?? "settings");
  }
  return result.data as unknown as SettingsShow;
}

export async function runOnce(request: Request, config?: string): Promise<CliMessage & { type: "result" }> {
  return enqueueCli(() => runOnceNow(request, config));
}

function runOnceNow(request: Request, config?: string): Promise<CliMessage & { type: "result" }> {
  return new Promise((resolve, reject) => {
    let result: (CliMessage & { type: "result" }) | undefined;
    let stopMsg: UnlistenFn | undefined;
    let stopEnd: UnlistenFn | undefined;
    const done = () => {
      stopMsg?.();
      stopEnd?.();
    };
    onMessage((message) => {
      if (message.type === "question") {
        void answer(message.question, null);
      }
      if (message.type === "result") result = message;
    }).then((un) => {
      stopMsg = un;
      return onFinished(() => {
        done();
        if (result) resolve(result);
        else reject(new Error("no result"));
      });
    }).then(() => start(request, config)).catch((err) => {
      done();
      reject(err);
    });
  });
}

export async function pickFolder(): Promise<string | null> {
  return invoke("pick_folder");
}

export async function openPath(path: string): Promise<void> {
  await invoke("open_path", { path });
}

export async function showInFolder(path: string): Promise<void> {
  await invoke("show_in_folder", { path });
}

export async function openUrl(url: string): Promise<void> {
  await invoke("open_url", { url });
}

export async function scheduleRead(): Promise<Schedule> {
  return invoke("schedule_read");
}

export async function scheduleEnable(hour: number, minute: number): Promise<Schedule> {
  return invoke("schedule_enable", { hour, minute });
}

export async function scheduleDisable(): Promise<Schedule> {
  return invoke("schedule_disable");
}

export async function scheduleStart(): Promise<void> {
  await invoke("schedule_start");
}

export async function logPath(): Promise<string> {
  return invoke("log_path");
}

export async function readLog(): Promise<string> {
  return invoke("read_log");
}

export async function systemLanguage(): Promise<string> {
  try {
    return await invoke("system_language");
  } catch {
    return navigator.language;
  }
}

export async function stateLocked(path: string): Promise<boolean> {
  return invoke("state_locked", { path });
}

export function asInvoices(data: Json | undefined): import("./types").Invoice[] {
  const rows = data?.invoices;
  return Array.isArray(rows) ? (rows as import("./types").Invoice[]) : [];
}
