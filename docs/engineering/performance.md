# 性能验证

性能结论必须实测，不能凭语言或单文件推断。CI 不设性能预算、bundle 大小或增长率门禁；发现问题时用手动基准测量后再决定是否优化。

## 测量口径与红线

- 每份结果必须记录 commit、工具链、平台、CPU、样本规模、冷暖缓存状态与测量次数，并保留原始样本；真实本机历史与缓存副本不提交到仓库（默认输出到忽略跟踪的 `artifacts/`）。
- **先核对业务等价**：比较前必须确认响应内容、消息数、费用与增量游标一致，避免把漏解析当提速。
- **指标不混用**：SQLite 文件大小、WAL 与进程 RSS 分别报告；采样峰值 RSS 不等同 OS 高水位；会话头消息数与实际物化消息条数不混用；`coreReadyMs` 仅计首页核心 API，不含 React 渲染与未匹配模型统计；单个 fixture 结果不能代表所有来源的真实历史。
- **构建前提**：后端基准必须使用完整 Web 构建 + Rust release 二进制（`CODESESH_SKIP_WEB_ASSETS=1` debug 构建不得作为性能依据）；发布前须在目标平台实测而非只做交叉编译。

## 手动基准入口

参数细节以各脚本源码为准：

- **API 热点与成对对照**：`pnpm bench:api`（`scripts/bench/benchmark-api.mjs`）。以 SQLite Backup API 只读复制 `~/.codesesh/codesesh.db` 到临时隔离 Hub 进程（不采集、不连 Worker），每轮重启并区分聚合缓存冷/暖命中。`--base=<before> --binary=<after>` 按轮交替先后顺序做配对对照，任何业务摘要差异直接失败。
- **原生调用栈采样**：构建带行号符号的 release 二进制（`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_PROFILE_RELEASE_STRIP=false`），与正式计时分开采样；macOS 原生采样是调用栈计数，不可直接换算为函数耗时。
- **增长率与浏览器基准**：`pnpm perf:check`（`scripts/bench/perf-scale.mjs`）检查规模数量级退化；`pnpm bench:perf`（`scripts/bench/benchmark-performance.mjs`）观察浏览器首屏与详情渲染。
- **历史基线对照**：`pnpm prepare:reference` + `pnpm bench:rust`（`scripts/rust/benchmark.mjs`），迁移前 Node 参考基线存于 `docs/benchmarks/rust-migration-node-p0.json`（仅作追溯，非容量承诺）。
