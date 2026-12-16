# yt-dlp-gui

为系统 PATH 中独立安装的 `yt-dlp` / `ffmpeg` 封装的 Windows 桌面下载器。技术栈为 Tauri 2 + Rust 后端 + Vite 6 / TypeScript 原生前端，最终打包为 NSIS 安装包。

程序只负责 GUI 外壳与调度：把用户操作翻译成 `yt-dlp` 命令行参数、启动子进程、解析进度并呈现结果。`yt-dlp` / `ffmpeg` 本身仍由用户自行安装与升级（例如 `yt-dlp -U`），本项目不接管其下载、转码与合并实现。

## 主要功能

- **链接解析**：粘贴视频或播放列表链接后调用 `yt-dlp -J --flat-playlist`，展示标题、封面、作者、时长与可用画质；支持一次粘贴多个链接（空格/换行分隔）逐个解析。
- **画质选择**：按分辨率分组选择（默认「最佳」，对应 `bv*+ba/b`）。
- **MP3 提取**：勾选后以 `-x --audio-format mp3` 下载并转码为 MP3。
- **播放列表批量**：播放列表链接展示条目勾选列表（支持全选/反选），批量入队，产物归入以列表名命名的子目录。
- **Cookie 登录**：支持从浏览器（Edge / Chrome / Firefox）读取 Cookie，或指定 `cookies.txt` 文件，用于会员/登录内容。
- **字幕下载**：可开启字幕并配置语言（`all` 或 `en,zh` 之类的语言列表）。
- **并发队列**：默认同时下载 2 个任务，可在设置中调整（启动时读取，修改后需重启应用生效）；实时显示百分比、速度、剩余时间与阶段（下载中/合并中/转码中），支持取消、重试、移除、打开所在文件夹。
- **环境自检**：启动时检测 PATH 中的 `yt-dlp` / `ffmpeg`，缺失则显示横幅引导到设置页指定路径；常见错误（需登录、视频不可用、链接无效、网络错误）会翻译为中文提示。
- **设置持久化**：下载目录、并发数、Cookie 来源、字幕语言、`yt-dlp`/`ffmpeg` 路径覆盖保存在 `%APPDATA%\com.ytdlpgui.app\settings.json`。

## 环境依赖

| 依赖 | 说明 |
|---|---|
| Windows | 唯一支持平台（`open_folder` 调用 `explorer`、PATH 查找补 `.exe`、NSIS 打包均为 Windows 实现） |
| Rust | MSVC 工具链（已验证 rustc/cargo 1.98.1，x86_64-pc-windows-msvc） |
| Node.js / npm | 已验证 Node v24.14.0 + npm 11.9.0 |
| WebView2 运行时 | Windows 10/11 通常已预装 |
| yt-dlp.exe | 用户自行安装并置于系统 PATH；也可在设置页指定路径 |
| ffmpeg.exe | 由 yt-dlp 调用完成合并/转码；置于 PATH，或在设置页指定其所在目录 |

## 目录结构

```
yt-dlp-gui/
├── index.html                  # 前端入口 HTML
├── package.json                # npm 脚本与前端依赖
├── vite.config.ts / tsconfig.json
├── src/                        # 前端（Vite + TypeScript，无框架）
│   ├── main.ts                 # 入口与三视图路由
│   ├── styles.css              # 全部样式
│   ├── types.ts                # 与 Rust serde（camelCase）对齐的类型
│   ├── lib/
│   │   ├── api.ts              # invoke 封装
│   │   ├── dom.ts              # h() DOM 助手
│   │   └── format.ts           # 时长/字节格式化
│   └── views/
│       ├── home.ts             # 下载页：解析、选画质、加入队列
│       ├── queue.ts            # 队列页：进度、取消/重试/移除/打开文件夹
│       └── settings.ts         # 设置页
├── src-tauri/                  # Rust 后端（Tauri 2）
│   ├── Cargo.toml
│   ├── tauri.conf.json         # 窗口、CSP、NSIS 打包配置
│   ├── capabilities/default.json
│   ├── icons/
│   └── src/
│       ├── main.rs             # 二进制入口
│       ├── lib.rs              # builder、setup、命令注册
│       ├── commands.rs         # Tauri command 层（12 个命令）+ AppCtx
│       ├── queue.rs            # 队列：并发 Semaphore、任务状态机、取消、事件推送
│       ├── settings.rs         # Settings 结构与 settings.json 读写
│       └── ytdlp/
│           ├── mod.rs          # 进程封装、PATH 查找、环境自检、错误人话化
│           ├── info.rs         # -J / --flat-playlist JSON 解析
│           ├── args.rs         # 任务选项 → CLI 参数拼装
│           └── progress.rs     # --progress-template 输出行解析
└── docs/superpowers/           # 需求与实现文档
    ├── specs/2026-12-14-ytdlp-gui-design.md   # 需求与架构设计（需求依据）
    └── plans/2026-12-14-ytdlp-gui.md          # 实现计划与环境事实
```

分层约定：`ytdlp` 与 `queue` 不依赖 Tauri 类型，`commands.rs` 负责桥接；命令向下流（前端 invoke → 队列 → 子进程），进度向上推（Rust 事件 → 前端订阅）。

## 运行与构建

npm 命令在仓库根目录执行，Rust/Cargo 命令在 `src-tauri` 目录执行。

```bash
# 安装前端依赖
npm install

# 开发模式（Vite dev server + Tauri 窗口）
npm run tauri dev

# 仅构建前端产物（输出到 dist/）
npm run build

# 打包 NSIS 安装包
npm run tauri build
```

`npm run tauri build` 的产物：

- 安装包：`src-tauri/target/release/bundle/nsis/yt-dlp-gui_0.1.0_x64-setup.exe`
- 免安装单体程序：`src-tauri/target/release/yt-dlp-gui.exe`

## 测试

Rust 单元测试覆盖纯逻辑（设置读写、CLI 参数拼装、`-J` JSON 解析、进度行解析、错误映射、队列状态机），在 `src-tauri` 下执行：

```bash
cargo test
```

子进程实际下载链路不在单元测试范围内，需按 `docs/superpowers/plans/2026-12-14-ytdlp-gui.md` 的冒烟清单手工验证。

## 文档

- 需求与架构设计：[docs/superpowers/specs/2026-12-14-ytdlp-gui-design.md](docs/superpowers/specs/2026-12-14-ytdlp-gui-design.md)
- 实现计划与环境事实：[docs/superpowers/plans/2026-12-14-ytdlp-gui.md](docs/superpowers/plans/2026-12-14-ytdlp-gui.md)
