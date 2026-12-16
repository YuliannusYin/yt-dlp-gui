import { api } from "../lib/api";
import { h } from "../lib/dom";
import type { Settings } from "../types";

let toastTimer: number | undefined;

function showToast(msg: string) {
  let t = document.querySelector(".toast");
  if (!t) {
    t = h("div", "toast");
    document.body.append(t);
  }
  t.textContent = msg;
  t.classList.add("show");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => t!.classList.remove("show"), 2200);
}

export function SettingsView(root: HTMLElement) {
  root.className = "settings";
  root.textContent = "加载中…";
  void api.getSettings().then(render);

  function render(s: Settings) {
    root.replaceChildren();
    const card = h("div", "card");

    const dirRow = h("div", "form-row");
    dirRow.append(h("label", undefined, "下载目录"));
    const dirInline = h("div", "form-inline");
    const dirInput = h("input") as HTMLInputElement;
    dirInput.type = "text";
    dirInput.value = s.downloadDir;
    const dirBtn = h("button", "btn", "浏览…") as HTMLButtonElement;
    dirBtn.onclick = async () => {
      const p = await api.pickFolder();
      if (p) dirInput.value = p;
    };
    dirInline.append(dirInput, dirBtn);
    dirRow.append(dirInline);
    card.append(dirRow);

    const concRow = h("div", "form-row");
    concRow.append(h("label", undefined, "同时下载数（修改后重启应用生效）"));
    const concSel = document.createElement("select");
    for (const n of [1, 2, 3, 4]) concSel.append(new Option(String(n), String(n)));
    concSel.value = String(s.concurrency);
    concRow.append(concSel);
    card.append(concRow);

    const cookieRow = h("div", "form-row");
    cookieRow.append(h("label", undefined, "Cookie 来源（用于会员/登录内容）"));
    const cookieInline = h("div", "form-inline");
    const cookieKind = document.createElement("select");
    cookieKind.append(
      new Option("不使用", "none"),
      new Option("浏览器", "browser"),
      new Option("cookies.txt 文件", "file")
    );
    const browserName = document.createElement("select");
    browserName.append(new Option("Edge", "edge"), new Option("Chrome", "chrome"), new Option("Firefox", "firefox"));
    const cookieFileInput = h("input") as HTMLInputElement;
    cookieFileInput.type = "text";
    cookieFileInput.placeholder = "cookies.txt 路径";
    const cookieFileBtn = h("button", "btn", "选择…") as HTMLButtonElement;
    cookieFileBtn.onclick = async () => {
      const p = await api.pickFile();
      if (p) cookieFileInput.value = p;
    };
    if (s.cookieSource.type === "browser") {
      cookieKind.value = "browser";
      browserName.value = s.cookieSource.name;
    } else if (s.cookieSource.type === "file") {
      cookieKind.value = "file";
      cookieFileInput.value = s.cookieSource.path;
    }
    const rebuildCookieControls = () => {
      cookieInline.replaceChildren(cookieKind);
      if (cookieKind.value === "browser") cookieInline.append(browserName);
      if (cookieKind.value === "file") cookieInline.append(cookieFileInput, cookieFileBtn);
    };
    cookieKind.onchange = rebuildCookieControls;
    rebuildCookieControls();
    cookieRow.append(cookieInline);
    card.append(cookieRow);

    const subsRow = h("div", "form-row");
    subsRow.append(h("label", undefined, "字幕语言（all = 全部，也可填 en,zh 之类）"));
    const subsInput = h("input") as HTMLInputElement;
    subsInput.type = "text";
    subsInput.value = s.subtitleLangs;
    subsRow.append(subsInput);
    card.append(subsRow);

    const proxyRow = h("div", "form-row");
    proxyRow.append(h("label", undefined, "网络代理（下载失败提示连接被中断时，换节点或改直连）"));
    const proxyInline = h("div", "form-inline");
    const proxyKind = document.createElement("select");
    proxyKind.append(
      new Option("跟随系统", "system"),
      new Option("直连（不走代理）", "direct"),
      new Option("自定义地址", "custom")
    );
    const proxyInput = h("input") as HTMLInputElement;
    proxyInput.type = "text";
    proxyInput.placeholder = "如 socks5://127.0.0.1:10808";
    const initProxyMode = s.proxy == null ? "system" : s.proxy === "" ? "direct" : "custom";
    proxyKind.value = initProxyMode;
    proxyInput.value = initProxyMode === "custom" ? (s.proxy ?? "") : "";
    const rebuildProxyControls = () => {
      proxyInline.replaceChildren(proxyKind);
      if (proxyKind.value === "custom") proxyInline.append(proxyInput);
    };
    proxyKind.onchange = rebuildProxyControls;
    rebuildProxyControls();
    proxyRow.append(proxyInline);
    card.append(proxyRow);

    const ytRow = h("div", "form-row");
    ytRow.append(h("label", undefined, "yt-dlp 路径（留空 = 自动从 PATH 查找）"));
    const ytInput = h("input") as HTMLInputElement;
    ytInput.type = "text";
    ytInput.value = s.ytdlpPath ?? "";
    ytRow.append(ytInput);
    card.append(ytRow);

    const ffRow = h("div", "form-row");
    ffRow.append(h("label", undefined, "ffmpeg 目录（留空 = 自动从 PATH 查找）"));
    const ffInput = h("input") as HTMLInputElement;
    ffInput.type = "text";
    ffInput.value = s.ffmpegPath ?? "";
    ffRow.append(ffInput);
    card.append(ffRow);

    const saveBtn = h("button", "btn btn-primary", "保存设置") as HTMLButtonElement;
    const envText = h("div", "status");
    saveBtn.onclick = async () => {
      const next: Settings = {
        downloadDir: dirInput.value.trim() || s.downloadDir,
        concurrency: Number(concSel.value),
        defaultQuality: s.defaultQuality,
        cookieSource:
          cookieKind.value === "browser"
            ? { type: "browser", name: browserName.value }
            : cookieKind.value === "file"
              ? { type: "file", path: cookieFileInput.value.trim() }
              : { type: "none" },
        subtitleLangs: subsInput.value.trim() || "all",
        proxy:
          proxyKind.value === "system"
            ? null
            : proxyKind.value === "direct"
              ? ""
              : proxyInput.value.trim(),
        ytdlpPath: ytInput.value.trim() || null,
        ffmpegPath: ffInput.value.trim() || null,
      };
      try {
        await api.saveSettings(next);
        showToast("已保存");
        void api.checkEnvironment().then((env) => {
          envText.textContent =
            env.ytdlpFound && env.ffmpegFound
              ? `环境检测通过（yt-dlp ${env.ytdlpVersion}）`
              : "仍未检测到 yt-dlp / ffmpeg，请检查路径";
        });
      } catch (err) {
        showToast(String(err));
      }
    };
    card.append(saveBtn, envText);
    root.append(card);
  }
}
