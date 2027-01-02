# 文档地图

- [product.md](./product.md)：定位、核心任务、非目标与取舍原则
- [architecture.md](./architecture.md)：运行模式、职责边界与一致性约束
- [design/scanning-and-caching.md](./design/scanning-and-caching.md)：扫描、回填、checkpoint、定价重算与刷新
- [design/sqlite-storage.md](./design/sqlite-storage.md)：schema 迁移、恢复、搜索索引与数据目录迁移
- [design/hub-worker.md](./design/hub-worker.md)：多机采集的数据所有权、协议语义、恢复与安全边界
- [agents/antigravity-cli.md](./agents/antigravity-cli.md)：Antigravity Desktop / CLI / T3 ACP 逆向格式证据与兼容边界
- [agents/dim.md](./agents/dim.md)：Dim 多渠道 SQLite 时间线存储、工具解析与兼容边界
- [agents/minimax-code.md](./agents/minimax-code.md)：MiniMax Code 上游表结构证据与兼容边界
- [agents/opencode-v2.md](./agents/opencode-v2.md)：OpenCode V2 上游迁移游标与兼容边界
- [agents/pi-roam.md](./agents/pi-roam.md)：Pi Roam 两层 SQLite 存储、子代理会话树与兼容边界
- [guides/hub-worker.md](./guides/hub-worker.md)：Hub/Worker 部署、后台服务、模式切换与恢复（用户运维）
- [engineering/testing.md](./engineering/testing.md)：测试取舍与原生平台测试边界
- [engineering/performance.md](./engineering/performance.md)：性能测量口径与手动基准入口
- [engineering/rust-packaging.md](./engineering/rust-packaging.md)：原生制品平台边界与验收要求
- [engineering/release-guide.md](./engineering/release-guide.md)：版本发布授权、产品更新日志与渠道分发

## 维护原则

- 文档只记录当前事实、设计决策与外部格式证据；计划、进度和验收过程留在 PR 中，历史文档直接删除不建归档。
- 代码路径与本页登记由 `node scripts/check-docs-paths.mjs` 自动检查，源码事实由 `node scripts/check-docs-facts.mjs` 检查。
