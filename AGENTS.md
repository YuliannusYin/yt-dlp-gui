# AGENTS.md

面向 AI Agent 与贡献者的仓库约定。提交信息规范提炼自 `.cursor/rules/git-message.mdc`，开发约定以 `docs/superpowers` 下的设计稿与实现计划为依据。

## 开发约定

- **改动前先读文档**：需求以 `docs/superpowers/specs/2026-12-14-ytdlp-gui-design.md` 为准，实现细节与环境事实见 `docs/superpowers/plans/2026-12-14-ytdlp-gui.md`；两者与实际代码不一致时，先确认以哪一方为准再动手。
- **平台范围**：仅支持 Windows，不做跨平台适配。
- **命令位置**：npm 命令在仓库根目录执行，Rust/Cargo 命令在 `src-tauri` 目录执行。
- **分层边界**：`src-tauri/src/ytdlp/` 与 `queue.rs` 不依赖 Tauri 类型，Tauri 相关桥接只放在 `commands.rs` / `lib.rs`；前后端类型契约需同步修改 `src/types.ts` 与 Rust 侧 serde 定义。
- **提交前验证**：Rust 侧在 `src-tauri` 下跑 `cargo test`，前端在根目录跑 `npm run build`；子进程实际下载链路按实现计划的冒烟清单手工验证。
- **不入库的本地目录**：`.cursor/`、`.screenshot/` 等本地规则与截图目录不提交，已列入 `.gitignore`。

## 提交信息

格式：

```text
<type>: <描述>
```

多个独立要点时补充要点列表；重要版本可在首行前加 `v<major>.<minor>.<patch>`：

```text
<type>: <主要描述>

- <要点>
- <要点>
```

### type 取值

| type | 用途 |
|---|---|
| `feat` | 新增功能 |
| `fix` | 修复缺陷或异常行为 |
| `refactor` | 重构，不改变外部行为 |
| `perf` | 性能或资源占用优化 |
| `docs` | 文档变更 |
| `style` | 仅格式调整，不影响功能 |
| `test` | 新增或修改测试 |
| `chore` | 维护性工作、依赖、构建配置、项目基础设施 |

一次改动涉及多种类型时，选最主要的目的，不要硬塞进不准确的分类。

### 写作要求

- 描述用中文，type、标识符和技术术语保留英文。
- 说清「实际改了什么、为什么」，不要罗列文件清单。
- 具体、诚实：不写「更新代码」「完善功能」「修复问题」这类空话，也不宣称改动里没有的功能或优化。
- 篇幅随改动大小调整：小改动一行足够，大改动先概括目标再补充关键实现细节；不要为了显得充实而堆要点。
- 避免「相关功能」「对应逻辑」「进一步完善」等无信息量的措辞。

示例：

```text
fix: 修复取消下载后子进程残留的问题

feat: 支持一次粘贴多个链接批量解析

refactor: 将 PATH 查找与版本探测收敛到 ytdlp::mod

docs: 补充 README 中的构建产物路径说明
```

### 发布标签

标注标签（annotated tag）用于概括一个版本，只保留有实际内容的分类，没有内容就省略：

```text
v<version>: <release-type> - <release-summary>

feature:
- (<scope>) <description>

fix:
- (<scope>) <description>
```

总结整个版本的有意义变更，突出用户可见的改进与重要修复，不逐条复述 commit。

### 提交前自查

1. 先理解改动的目的与影响，而不只是看了哪些文件变了。
2. 选最贴切的 type。
3. 用一句话说清结果。
4. 只在能增加信息时补充要点。
5. 删掉含糊、重复、空洞的表述。
