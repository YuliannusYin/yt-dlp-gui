# yt-dlp-gui 设计文档

日期：2026-12-14
状态：已经用户逐节确认

## 1. 背景与目标

用户已安装 yt-dlp（2026.12.12）与 ffmpeg（2025-11-24 full build，均在 PATH 中），但 CLI 操作门槛高、用不习惯。目标是为它们封装一个**易用的 Windows 桌面 GUI**，最终打包为 `.exe` 分发。

核心原则：用户全程不接触命令行；yt-dlp / ffmpeg 保持系统安装、独立升级，程序只做子进程调用与结果呈现。

## 2. 需求范围

主打视频/音频下载。首版必做：

1. **画质选择**：解析链接后展示可选画质/格式，用户点选下载
2. **音频提取**：一键下载并转成 MP3
3. **播放列表批量**：支持播放列表/合集链接，条目勾选后批量下载
4. **Cookie 登录 + 字幕**：支持从浏览器读取 Cookie 或 cookies.txt；可选下载字幕

非功能需求：

- 打包成独立 `.exe`（Tauri installer）
- 架构可扩展：队列层设计为通用任务接口，未来可加 ffmpeg 工具箱（转码/剪辑/压缩）等新任务类型而不改动架构

## 3. 技术选型

| 项 | 选择 | 理由 |
|---|---|---|
| 应用框架 | Tauri 2 | 本机工具链已验证（rustc 1.98.1 MSVC、Node 24、WebView2 159）；exe 体积小、界面现代 |
| 后端 | Rust | 子进程管理稳、事件推送原生支持 |
| 前端 | Vite + TypeScript（无重型框架） | 规模小，原生 TS + 轻量渲染函数足够，依赖最少 |
| yt-dlp 集成 | 子进程调用系统 `yt-dlp.exe` | 解耦：用户 `yt-dlp -U` 独立升级；用 `-J`、`--flat-playlist`、`--newline --progress-template` 获取结构化输出，不靠猜文本 |
| ffmpeg | 沿用系统 PATH | 由 yt-dlp 自动调用完成合并/转码，用户无感知；设置页可覆盖路径 |

曾评估并否决：PySide6（包体大、质感一般）、Tkinter（界面简陋）、纯 Web/Electron（体积大或不像桌面程序）。

## 4. 总体架构

```
yt-dlp-gui/
├── src/                      # 前端 (Vite + TypeScript)
│   ├── main.ts               # 入口、视图路由
│   ├── views/                # home(下载页) / queue(队列) / settings(设置)
│   ├── components/           # 可复用 UI 片段
│   ├── lib/                  # invoke 封装、事件订阅、状态
│   └── types.ts              # 与后端共享的类型
├── src-tauri/
│   └── src/
│       ├── main.rs
│       ├── commands.rs       # Tauri command：前端可调用的 API
│       ├── ytdlp/
│       │   ├── mod.rs        # 进程封装：定位、spawn、取消
│       │   ├── info.rs       # -J / --flat-playlist JSON 解析
│       │   ├── args.rs       # 任务参数 → CLI 参数拼装
│       │   └── progress.rs   # --progress-template 输出行解析
│       ├── queue.rs          # 队列管理器：并发控制、任务状态机
│       ├── task.rs           # 通用任务接口（可扩展点）
│       ├── events.rs         # 进度/状态事件推送到前端
│       └── settings.rs       # settings.json 读写
└── docs/superpowers/specs/
```

分层原则：`ytdlp` 模块与 `queue` 不依赖 Tauri 类型（纯 Rust 库化），`commands.rs` 做桥接——未来换 UI 或新增任务类型时核心可复用。

命令向下流（前端 invoke → 队列 → 子进程），进度向上推（Rust event → 前端订阅）。

## 5. 界面设计

主窗口三个视图，左侧固定导航栏。

**下载页（默认）**，单列动线：

1. 链接输入框 + "解析"按钮
2. 解析结果卡片：封面缩略图、标题、作者/时长/可用画质
3. 选项行：画质下拉（默认"最佳"）、MP3 提取开关、字幕开关、Cookie 来源显示
4. 保存路径行 + "加入队列"主按钮

解析结果为播放列表时，第 2 区域替换为条目勾选列表（全选/反选），其余选项不变。

**队列页**：任务列表（标题、画质、进度条、百分比/速度/大小、阶段标签"下载中/合并中/转码中"）、操作（重试/取消/打开所在文件夹/移除）。

**设置页**：见第 8 节设置项表单。

## 6. 核心数据流

1. **解析**：`解析` → invoke `extract_info(url)` → 执行一次 `yt-dlp -J --flat-playlist <url>`：返回 `_type` 为 `playlist` 时是播放列表（含 entries 列表），否则为单曲（含 formats）→ 统一返回结构化元数据
2. **选择**：单曲显示画质下拉（分辨率分组，默认最佳 `bv*+ba/b`）；播放列表显示勾选列表
3. **入队**：invoke `enqueue(task)` → `args.rs` 翻译为 CLI 参数（画质 `-f`、MP3 `-x --audio-format mp3`、字幕 `--write-subs --sub-langs`、Cookie `--cookies-from-browser <b>` 或 `--cookies <file>`、`--newline --progress-template ...`、`-P <dir>`）→ 队列按并发上限（默认 2）spawn 子进程
4. **进度**：`progress.rs` 逐行解析 stdout → emit 事件 → 队列页实时更新（阶段：下载中/合并中/转码中）
5. **收尾**：完成 → 状态 done，可打开所在文件夹；失败 → 状态 failed，附 stderr 摘录，提供重试

## 7. 错误处理

- **启动自检**：检测 PATH 中 yt-dlp / ffmpeg；缺失 → 主界面横幅引导去设置页指定路径
- **解析失败**：输入框下方内联错误（取 stderr 末行，映射为人话：视频不可用/需登录/网络问题）
- **下载失败**：条目标红 + 错误摘要 + 重试按钮；子进程非零退出统一兜底
- **取消**：杀掉子进程进程树；`.part` 临时文件交由 yt-dlp 自身断点续传机制处理，不做额外清理逻辑

## 8. 设置（settings.json，%APPDATA% 下）

| 项 | 默认值 |
|---|---|
| 下载目录 | 系统 Videos 目录 |
| 并发数 | 2 |
| 默认画质 | 最佳 |
| Cookie 来源 | 无 / 浏览器(Chrome/Edge/Firefox) / cookies.txt 文件 |
| 字幕语言 | 全部语言（`--sub-langs all`），可改指定语言列表 |
| yt-dlp 路径覆盖 | 空 = 自动找 PATH |
| ffmpeg 路径覆盖 | 空 = 自动找 PATH |

## 9. 测试策略

- Rust 单元测试：progress 行解析、`-J` JSON 解析（fixture 样本）、args 拼装（断言生成的参数串）
- 手动冒烟清单：单曲下载、播放列表、MP3、字幕、Cookie、取消、断网重试
- 打包验证：`tauri build` 产物在仅依赖系统 PATH 的环境下跑通冒烟清单

## 10. 非目标（首版不做）

浏览器内嵌登录、多语言界面（仅预留 i18n key）、下载调度/限速、BT/直播流、ffmpeg 工具箱页签、非 Windows 平台适配。
