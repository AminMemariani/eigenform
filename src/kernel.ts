import { invoke } from "@tauri-apps/api/core";
import type { CellResult, EvalSettings, Notebook, OperationRow } from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauri(): boolean {
  return typeof window !== "undefined" && window.__TAURI_INTERNALS__ !== undefined;
}

export class KernelUnavailableError extends Error {
  constructor(command: string) {
    super(`Kernel unavailable outside the desktop app (cannot call "${command}")`);
    this.name = "KernelUnavailableError";
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) throw new KernelUnavailableError(command);
  return invoke<T>(command, args);
}

export const kernel = {
  runCell(jobId: string, source: string, settings: EvalSettings): Promise<CellResult> {
    return call<CellResult>("run_cell", { jobId, source, settings });
  },
  cancelJob(jobId: string): Promise<boolean> {
    return call<boolean>("cancel_job", { jobId });
  },
  restartKernel(): Promise<void> {
    return call<void>("restart_kernel", {});
  },
  saveNotebook(path: string, notebook: Notebook): Promise<void> {
    return call<void>("save_notebook", { path, notebook });
  },
  loadNotebook(path: string): Promise<Notebook> {
    return call<Notebook>("load_notebook", { path });
  },
  autosave(notebook: Notebook): Promise<void> {
    return call<void>("autosave", { notebook });
  },
  recoverAutosave(): Promise<Notebook | null> {
    return call<Notebook | null>("recover_autosave", {});
  },
  listExamples(): Promise<Notebook[]> {
    return call<Notebook[]>("list_examples", {});
  },
  operationTable(): Promise<OperationRow[]> {
    return call<OperationRow[]>("operation_table", {});
  },
  writeTextFile(path: string, contents: string): Promise<void> {
    return call<void>("write_text_file", { path, contents });
  },
};
