import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { h } from "../lib/dom";
import { formatBytes } from "../lib/format";
import type { Task } from "../types";

let unlisten: (() => void) | null = null;

export function QueueView(root: HTMLElement) {
  root.className = "queue-list";
  if (unlisten) {
    unlisten();
    unlisten = null;
  }
  const tasks = new Map<number, Task>();
  const empty = h("div", "empty", "队列为空");

  function stateLabel(t: Task): string {
    switch (t.state) {
      case "queued":
        return "排队中";
      case "running":
        return t.stage === "merging" ? "合并中" : t.stage === "converting" ? "转码中" : "下载中";
      case "done":
        return "已完成";
      case "failed":
        return "失败";
      case "cancelled":
        return "已取消";
    }
  }

  function subLine(t: Task): string {
    if (t.state === "running") {
      const parts = [
        `${t.percent.toFixed(1)}%`,
        t.speed,
        t.eta ? `剩余 ${t.eta}` : "",
        [formatBytes(t.downloadedBytes), formatBytes(t.totalBytes)].filter(Boolean).join("/"),
      ].filter(Boolean);
      return parts.join(" · ");
    }
    if (t.state === "done") return t.outDir;
    if (t.state === "cancelled") return "已取消";
    return "";
  }

  function renderAll() {
    root.replaceChildren();
    const list = [...tasks.values()].sort((a, b) => a.id - b.id);
    if (list.length === 0) {
      root.append(empty);
      return;
    }
    for (const t of list) root.append(renderTask(t));
  }

  function renderTask(t: Task): HTMLElement {
    const el = h("div", "task");
    const head = h("div", "task-head");
    head.append(h("div", "task-title", t.title));
    head.append(h("span", `badge ${t.state}`, stateLabel(t)));
    el.append(head);

    const bar = h("div", "bar");
    const fill = document.createElement("div");
    fill.style.width = `${Math.max(0, Math.min(100, t.percent))}%`;
    bar.append(fill);
    el.append(bar);

    const sub = h("div", "task-sub", subLine(t));
    el.append(sub);
    if (t.state === "failed" && t.message) el.append(h("div", "task-sub", t.message));

    const actions = h("div", "task-actions");
    if (t.state === "running" || t.state === "queued") {
      const cancel = h("button", "btn", "取消") as HTMLButtonElement;
      cancel.onclick = () => void api.cancelTask(t.id);
      actions.append(cancel);
    }
    if (t.state === "failed" || t.state === "cancelled" || t.state === "done") {
      const retry = h("button", "btn", t.state === "done" ? "再次下载" : "重试") as HTMLButtonElement;
      retry.onclick = () => void api.retryTask(t.id);
      const remove = h("button", "btn", "移除") as HTMLButtonElement;
      remove.onclick = () => void api.removeTask(t.id);
      actions.append(retry, remove);
      if (t.state === "done") {
        const open = h("button", "btn", "打开文件夹") as HTMLButtonElement;
        open.onclick = () => void api.openFolder(t.outDir);
        actions.append(open);
      }
    }
    if (actions.childElementCount > 0) el.append(actions);
    return el;
  }

  async function refresh() {
    const list = await api.listTasks();
    tasks.clear();
    for (const t of list) tasks.set(t.id, t);
    renderAll();
  }

  void listen<Task[]>("queue-changed", (e) => {
    for (const t of e.payload) tasks.set(t.id, t);
    const ids = new Set(e.payload.map((t) => t.id));
    for (const id of [...tasks.keys()]) {
      if (!ids.has(id)) tasks.delete(id);
    }
    renderAll();
  }).then((u) => {
    unlisten = u;
  });

  void refresh();
}
