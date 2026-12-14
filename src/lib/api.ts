import { invoke } from "@tauri-apps/api/core";
import type { EnvStatus, ExtractResult, Settings, Task } from "../types";
import type { EnqueueItem } from "../types";

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  extractInfo: (url: string) => invoke<ExtractResult>("extract_info", { url }),
  enqueue: (items: EnqueueItem[]) => invoke<number[]>("enqueue", { items }),
  listTasks: () => invoke<Task[]>("list_tasks"),
  cancelTask: (id: number) => invoke<void>("cancel_task", { id }),
  retryTask: (id: number) => invoke<void>("retry_task", { id }),
  removeTask: (id: number) => invoke<void>("remove_task", { id }),
  checkEnvironment: () => invoke<EnvStatus>("check_environment"),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  pickFolder: () => invoke<string | null>("pick_folder"),
  pickFile: () => invoke<string | null>("pick_file"),
};
