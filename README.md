# yt-dlp-gui

基于 [Tauri 2](https://v2.tauri.app/) 的 yt-dlp 桌面图形界面（面向 Windows），前端为原生 TypeScript + Vite，后端为 Rust。无需 Python 环境，仅依赖 yt-dlp 可执行文件本身。

## 功能

- **链接解析**：粘贴 URL 即可解析视频信息（封面、作者、时长、可选格式列表），也支持播放列表（`--flat-playlist` 批量勾选）
- **下载选项**：格式/画质选择、提取 MP3 音频、下载字幕（可配字幕语言）、自定义子目录
- **下载队列**：并发数可配置，实时显示进度百分比、速度、剩余时间与阶段，支持取消 / 重试 / 移除任务
- **设置**：下载目录（默认取系统视频目录）、默认画质、Cookie 来源（不使用 / 浏览器 / cookies 文件）、自定义 yt-dlp 与 ffmpeg 路径、环境自检

## 环境要求

- Node.js 18+ 与 npm
- Rust 工具链（含 MSVC target，用于编译 Tauri 后端）
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) 在 PATH 中，或在应用设置中指定路径
- ffmpeg（可选）：MP3 提取与音视频合并需要

## 开发与构建

```bash
npm install          # 安装前端依赖
npm run tauri dev    # 以开发模式启动（Vite 热更新 + Tauri 窗口）
npm run tauri build  # 构建产物（Windows 下生成 NSIS 安装包）
```

## 项目结构

```
├── index.html              # 入口 HTML（导航 + 视图容器）
├── src/                    # 前端（原生 TypeScript，无框架）
│   ├── main.ts             # 视图路由：下载 / 队列 / 设置
│   ├── types.ts            # 与 Rust 端 serde(camelCase) 对齐的类型定义
│   ├── lib/                # api 封装、DOM 工具、格式化工具
│   └── views/              # home（下载）、queue（队列）、settings（设置）
├── src-tauri/              # 后端（Rust）
│   └── src/
│       ├── commands.rs     # Tauri command 入口
│       ├── queue.rs        # 任务队列与并发调度、事件推送
│       ├── settings.rs     # 设置存储（app data 目录下 settings.json）
│       └── ytdlp/          # yt-dlp 参数构造、信息解析、进度解析、环境检测
└── docs/                   # 设计文档与计划
```

## 前后端约定

- 前端通过 `@tauri-apps/api` 的 `invoke` 调用 Rust command（见 `src/lib/api.ts`），命令清单见 [lib.rs](src-tauri/src/lib.rs)：`get_settings`、`save_settings`、`extract_info`、`enqueue`、`list_tasks`、`cancel_task`、`retry_task`、`remove_task`、`check_environment` 等
- 序列化统一使用 `serde(rename_all = "camelCase")`，TS 侧类型在 `src/types.ts` 中保持一一对应
- 下载进度通过 Tauri 事件从 Rust 端推送到前端队列视图
