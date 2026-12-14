import { api } from "../lib/api";
import { h } from "../lib/dom";
import { formatDuration } from "../lib/format";
import type { DownloadOptions, ExtractResult, PlaylistInfo, VideoInfo } from "../types";

export function HomeView(root: HTMLElement) {
  root.className = "home";
  const banner = h("div", "banner");
  banner.hidden = true;
  const urlRow = h("div", "row");
  const input = document.createElement("input");
  input.className = "url-input";
  input.placeholder = "粘贴视频或播放列表链接…";
  const parseBtn = h("button", "btn", "解析") as HTMLButtonElement;
  urlRow.append(input, parseBtn);
  const status = h("div", "status");
  const resultArea = h("div");
  root.append(banner, urlRow, status, resultArea);

  api
    .checkEnvironment()
    .then((env) => {
      if (!env.ytdlpFound || !env.ffmpegFound) {
        const missing = [!env.ytdlpFound && "yt-dlp", !env.ffmpegFound && "ffmpeg"]
          .filter(Boolean)
          .join("、");
        banner.textContent = `未检测到 ${missing}，请到「设置」页手动指定路径`;
        banner.hidden = false;
      }
    })
    .catch(() => {});

  parseBtn.onclick = () => void parse();
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void parse();
  });

  async function parse() {
    // 支持一次粘贴多个链接（空格/换行分隔），逐个解析并各生成一张卡片
    const tokens = input.value.trim().split(/\s+/).filter(Boolean);
    if (tokens.length === 0) return;
    parseBtn.disabled = true;
    resultArea.replaceChildren();
    const errors: string[] = [];
    for (let i = 0; i < tokens.length; i++) {
      status.className = "status";
      status.textContent = tokens.length > 1 ? `解析中 ${i + 1}/${tokens.length}…` : "解析中…";
      try {
        renderResult(await api.extractInfo(tokens[i]));
      } catch (err) {
        errors.push(`${tokens[i]}：${String(err)}`);
      }
    }
    if (errors.length > 0) {
      status.className = "status error";
      status.textContent = errors.join("；");
    } else {
      status.className = "status";
      status.textContent = "";
    }
    parseBtn.disabled = false;
  }

  function renderResult(r: ExtractResult) {
    if (r.kind === "video") renderVideo(r);
    else renderPlaylist(r);
  }

  function wrapCheckbox(text: string, box: HTMLInputElement): HTMLElement {
    const label = h("label", "checkbox");
    label.append(box, text);
    return label;
  }

  function buildOptionsRow(defaultQuality: string) {
    const row = h("div", "opts");
    const qualityWrap = h("label", "field");
    qualityWrap.append("画质：");
    const sel = document.createElement("select");
    sel.append(new Option("最佳", "best"));
    qualityWrap.append(sel);
    row.append(qualityWrap);
    const mp3Box = h("input") as HTMLInputElement;
    mp3Box.type = "checkbox";
    const subsBox = h("input") as HTMLInputElement;
    subsBox.type = "checkbox";
    row.append(wrapCheckbox("提取为 MP3", mp3Box), wrapCheckbox("下载字幕", subsBox));
    function setQualities(heights: number[]) {
      for (const ht of heights) sel.append(new Option(`${ht}p`, String(ht)));
      if (defaultQuality !== "best") sel.value = defaultQuality;
    }
    function get(): DownloadOptions {
      return { format: sel.value, mp3: mp3Box.checked, subtitles: subsBox.checked, subDir: "" };
    }
    return { el: row, get, setQualities };
  }

  function renderVideo(v: VideoInfo) {
    const card = h("div", "card");
    const head = h("div", "video-head");
    if (v.thumbnail) {
      const img = h("img", "thumb") as HTMLImageElement;
      img.src = v.thumbnail;
      head.append(img);
    }
    const meta = h("div");
    meta.append(h("div", "video-title", v.title));
    const bits = [
      v.uploader,
      v.duration != null ? formatDuration(v.duration) : null,
      `${v.formats.length} 个可用格式`,
    ].filter(Boolean);
    meta.append(h("div", "video-meta", bits.join(" · ")));
    head.append(meta);
    card.append(head);

    const heights = [
      ...new Set(
        v.formats
          .filter((f) => f.vcodec && f.vcodec !== "none" && f.height)
          .map((f) => f.height as number)
      ),
    ].sort((a, b) => b - a);
    const opts = buildOptionsRow("best");
    opts.setQualities(heights);
    card.append(opts.el);

    const foot = h("div", "foot");
    const pathText = h("div", "path-text");
    const addBtn = h("button", "btn btn-primary", "加入队列") as HTMLButtonElement;
    foot.append(pathText, addBtn);
    card.append(foot);

    api.getSettings().then((s) => {
      pathText.textContent = `保存到 ${s.downloadDir}`;
    });

    addBtn.onclick = async () => {
      addBtn.disabled = true;
      try {
        await api.enqueue([{ url: v.webpageUrl, title: v.title, options: opts.get() }]);
        status.className = "status";
        status.textContent = "已加入下载队列";
      } catch (err) {
        status.className = "status error";
        status.textContent = String(err);
      } finally {
        addBtn.disabled = false;
      }
    };
    resultArea.append(card);
  }

  function renderPlaylist(p: PlaylistInfo) {
    const card = h("div", "card");
    const headRow = h("div", "plist-head");
    const title = h("div", "video-title", `${p.title ?? "播放列表"}（共 ${p.entries.length} 个）`);
    const selectAllBtn = h("button", "btn", "全选/反选") as HTMLButtonElement;
    headRow.append(title, selectAllBtn);
    card.append(headRow);

    const list = h("div", "plist-list");
    const boxes: HTMLInputElement[] = [];
    p.entries.forEach((e, i) => {
      const item = h("label", "plist-item");
      const box = h("input") as HTMLInputElement;
      box.type = "checkbox";
      box.checked = true;
      box.dataset.url = e.url;
      box.dataset.title = e.title ?? e.id;
      boxes.push(box);
      item.append(
        box,
        h("span", "idx", String(i + 1)),
        h("span", "t", e.title ?? e.id),
        h("span", "idx", e.duration != null ? formatDuration(e.duration) : "")
      );
      list.append(item);
    });
    card.append(list);

    const opts = buildOptionsRow("best");
    card.append(opts.el);

    const foot = h("div", "foot");
    const countText = h("div", "path-text");
    const addBtn = h("button", "btn btn-primary", "加入队列") as HTMLButtonElement;
    foot.append(countText, addBtn);
    card.append(foot);

    const updateCount = () => {
      countText.textContent = `已选 ${boxes.filter((b) => b.checked).length} / ${boxes.length} 个`;
    };
    boxes.forEach((b) => (b.onchange = updateCount));
    updateCount();
    selectAllBtn.onclick = () => {
      const all = boxes.every((b) => b.checked);
      boxes.forEach((b) => (b.checked = !all));
      updateCount();
    };

    addBtn.onclick = async () => {
      const checked = boxes.filter((b) => b.checked);
      if (checked.length === 0) return;
      addBtn.disabled = true;
      try {
        const base = opts.get();
        const subDir = p.title ?? "playlist";
        const items = checked.map((b) => ({
          url: b.dataset.url!,
          title: b.dataset.title!,
          options: { ...base, subDir },
        }));
        await api.enqueue(items);
        status.className = "status";
        status.textContent = `已将 ${items.length} 个任务加入队列`;
      } catch (err) {
        status.className = "status error";
        status.textContent = String(err);
      } finally {
        addBtn.disabled = false;
      }
    };
    resultArea.append(card);
  }
}
