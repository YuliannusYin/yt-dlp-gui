import { h } from "../lib/dom";

export function QueueView(root: HTMLElement) {
  root.className = "queue-list";
  root.append(h("div", "empty", "队列页（Task 12 实现）"));
}
