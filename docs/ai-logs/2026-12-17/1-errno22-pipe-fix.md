# 修复中文标题下 yt-dlp 报 OSError 22 的管道断裂

- 日期：2026-12-17
- 分支/提交：`fix/errno22-stdout-encoding` → main（195f66a，合并提交 5ef89ff）
- 类型：bugfix

## 背景与现象

GUI 在 c4967ea（进度解析改走 stdout）之后无法正常下载视频，任务卡片报
`OSError: [Errno 22] Invalid argument`，重试必现；上一版 f2aaa3b 一切正常。
仅 GUI 内触发，终端直连 yt-dlp 不受影响。下载目录残留仅 2048 字节的
`.f398.mp4.part`，说明 yt-dlp 刚开始拉流就中断了。

## 根因分析

因果链：

1. yt-dlp 是 Python 程序，在中文 Windows 上 stdout 被管道接管时，默认按
   ANSI 代码页（GBK/cp936）编码输出；视频标题里的中文即为 GBK 字节
2. c4967ea 把 stdout 读取从字节级 `read_to_end(Vec<u8>)` 改成了
   `read_line(&mut String)`，后者**严格要求 UTF-8**，遇到 GBK 字节返回
   `InvalidData`
3. `pump_stream` 收到 Err 即 break 退出，`ChildStdout` 被 drop，管道读端关闭
4. yt-dlp 继续写进度行 → 管道破裂 → Windows 上表现为
   `OSError: [Errno 22] Invalid argument`，进程异常退出，任务假性失败

f2aaa3b 之所以正常：旧版字节级排空不关心编码。同一参数在终端直连没问题：
控制台输出走 `WriteConsoleW`（UTF-16），只有管道场景才落到 ANSI 代码页。

排查插曲：最初所有测试都通过，因为执行环境恰好设置了 `PYTHONUTF8=1`，
把问题完全掩盖；去掉该变量后用集成测试才确定性复现出与用户完全一致的
错误。教训：**复现编码类问题必须清掉环境的编码豁免变量**。

## 改动内容

- `src-tauri/src/queue.rs`：`pump_stream` 改为 `read_until(b'\n')` 字节读取
  + `from_utf8_lossy` 宽容解码，任何编码下都能排空管道，不再断管
- `src-tauri/src/queue.rs`：启动 yt-dlp 时注入 `PYTHONUTF8=1`，强制子进程
  UTF-8 输出，顺带修复中文 Windows 下日志与错误信息乱码
- `src-tauri/src/ytdlp/mod.rs`：`run_ytdlp_json` 同步改为字节读取 + 宽容
  解码，避免 GBK 错误文本以 InvalidData 失败而丢失真实错误
- 新增回归测试 `pump_stream_drains_non_utf8_output`：向管道灌入 GBK 字节，
  验证读取端不断管且能读到末行（旧代码跑此测试必失败）

## 验证方式与结果

- **复现**：去掉 `PYTHONUTF8` / `PYTHONIOENCODING` 后，修复前集成测试精确
  报出 `Failed { message: "OSError: [Errno 22] Invalid argument" }`，
  与用户界面所见一致
- **修复后**：回归单测通过；全量 23 个单测通过；用户 GUI 实测下载恢复正常
- 注意：连续高频跑 YouTube 下载会触发临时限流，端到端自动化验证需控制频率

## 遗留事项

- 旧分支 `fix/proxy-download-error`（未合并）曾将 Errno 22 误诊为代理断
  TLS，并引入了网络代理设置新功能；其对 `queue.rs` / `mod.rs` 的改动与本
  修复重叠，将来合并需处理冲突。按用户决定暂时保留不合并
- yt-dlp 的输出编码依赖运行时代码页，`PYTHONUTF8=1` 是针对 Python 子进程
  的通用解法；若将来替换下载引擎，需重新评估该环境变量
