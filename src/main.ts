import { HomeView } from "./views/home";
import { QueueView } from "./views/queue";
import { SettingsView } from "./views/settings";

type ViewName = "home" | "queue" | "settings";

const views: Record<ViewName, { label: string; mount: (el: HTMLElement) => void }> = {
  home: { label: "下载", mount: HomeView },
  queue: { label: "队列", mount: QueueView },
  settings: { label: "设置", mount: SettingsView },
};

const nav = document.getElementById("nav")!;
const view = document.getElementById("view")!;
let current: ViewName = "home";

function render() {
  nav.replaceChildren();
  for (const entry of Object.entries(views) as [ViewName, (typeof views)[ViewName]][]) {
    const btn = document.createElement("button");
    btn.className = "nav-item" + (entry[0] === current ? " active" : "");
    btn.textContent = entry[1].label;
    btn.onclick = () => {
      current = entry[0];
      render();
    };
    nav.append(btn);
  }
  view.replaceChildren();
  const wrap = document.createElement("div");
  view.append(wrap);
  views[current].mount(wrap);
}

render();
