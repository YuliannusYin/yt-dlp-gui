import { h } from "../lib/dom";

export function HomeView(root: HTMLElement) {
  root.className = "home";
  root.append(h("div", "empty", "下载页（Task 11 实现）"));
}
