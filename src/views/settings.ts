import { h } from "../lib/dom";

export function SettingsView(root: HTMLElement) {
  root.className = "settings";
  root.append(h("div", "empty", "设置页（Task 12 实现）"));
}
