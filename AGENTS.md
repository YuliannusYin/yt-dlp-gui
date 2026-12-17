# AGENTS.md

面向 AI 编码代理的项目工作指南。

## 项目概述

yt-dlp 的 Windows 桌面 GUI，技术栈：Tauri 2 + 原生 TypeScript（Vite，无框架）+ Rust。

- 前端 `src/`：三个视图（home 下载 / queue 队列 / settings 设置），直接操作 DOM，不用任何 UI 框架
- 后端 `src-tauri/`：`commands.rs` 暴露 Tauri command，`queue.rs` 管理任务队列与并发，`settings.rs` 持久化设置，`ytdlp/` 负责参数构造、JSON 解析与进度解析

## 常用命令

```bash
npm run tauri dev    # 开发调试（需 Rust 工具链）
npm run build        # 仅构建前端（vite build，可用于快速类型检查）
npm run tauri build  # 完整构建（Windows 产物为 NSIS 安装包）
```

## 编码约定

- **前后端契约**：Rust 侧所有 DTO 用 `serde(rename_all = "camelCase")`；修改任一端数据结构时，必须同步更新 `src/types.ts` 与 Rust 结构体两侧
- **新增后端能力**：先在 `src-tauri/src/commands.rs` 加 `#[tauri::command]`，再到 `lib.rs` 的 `invoke_handler` 注册，最后在前端 `src/lib/api.ts` 封装
- **前端风格**：用 `src/lib/dom.ts` 的 `h()` 创建元素；保持无依赖、无框架的现状，不为简单需求引入库
- **界面文案**：用户可见文案使用中文

## AI 工作记录

每次有实质产出的工作结束时（修复非平凡缺陷、交付新功能、得出结论的调研），
在 `docs/ai-logs/` 写一条记录：`docs/ai-logs/<YYYY-MM-DD>/<序号>-<英文短主题>.md`，
序号当天从 1 递增。内容含背景现象、根因分析、改动清单、验证方式与遗留
事项，模板与规则见 `docs/ai-logs/README.md`。核心价值是沉淀推理链：几个月
后或下一个 AI 会话不看代码也能明白当时发生了什么。纯格式调整、一行小改
不必记录。

## 提交信息规范

写提交信息要像一个有思考的开发者，而不是套模板。目标是让 Git 历史易读、可审、有意义。

### 格式

```text
<type>: <描述>
```

涉及多个有意义的改动时可加要点；重大版本可在首行加版本号：

```text
v<major>.<minor>.<patch>

<type>: <描述>
```

### 类型

| 类型 | 用途 |
|------|------|
| `feat` | 新功能 |
| `fix` | 修复缺陷 |
| `refactor` | 重构（不改外部行为） |
| `perf` | 性能优化 |
| `docs` | 文档 |
| `style` | 纯格式调整 |
| `test` | 测试 |
| `chore` | 构建、依赖、维护性杂务 |

不强行归类；多个类型都适用时取最主要的意图。

### 写作要求

- 描述用中文，type 标签、标识符和技术术语保留英文
- 具体、诚实、自然：不写"修复bug""更新相关文件"这类空话；不夸大未实现的改动
- 篇幅随改动规模伸缩：小改动一行即可，大改动先说目标再列要点；不要为凑字数加无意义的 bullet
- 检验标准：几个月后翻历史，不看 diff 也能明白这次提交做了什么

### 示例

```text
fix: 修复登录状态过期后页面无法正常跳转的问题
feat: 为文件管理器增加批量删除功能
perf: 减少首页重复请求，改善首次加载速度
```

### 版本标签（annotated tag）

发版标签提供简洁的发布概览，按类别分组、只列有意义的变更：

```text
v<version>: <release-type> - <release-summary>

feature:
- (<scope>) <description>

fix:
- (<scope>) <description>
```

空类别直接省略；概括整个版本的变更，不复述每一条 commit。
