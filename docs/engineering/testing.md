# 测试取舍与平台边界

## 保留什么、不保留什么

测试只保留两类：
1. **证明产品或逻辑假设**：一旦破坏会导致产品走样或数据出错的规则（真实格式解析与用量、增量刷新不丢不重、迁移保数据、费用不重算）。
2. **保证打包、安装与发布**：原生制品格式、内嵌资源、launcher 与进程生命周期。

不保留只验证实现写法的测试：组件接线、mock 调用次数、渲染次数、文案、CSS 类名、DOM 结构、格式化辅助函数、快照式特征测试、性能预算及测试工具自测。同一假设只在最接近真实数据或用户行为的一层验证一次；不按覆盖率补齐用例，也不设覆盖率门槛。

## 平台与 CI 边界

完整 CI 矩阵以 `.github/workflows/ci.yml` 为事实源；以下记录跨平台设计的取舍理由：

- **按影响面跳过重任务**：过滤写在 `changes` job 上，不用 `paths-ignore`（工作流被跳过时必需检查不会上报，PR 会卡死）；必需检查只配置汇总的 `CI OK`。仅改文档只跑 `docs`；仅改 `apps/www/` 只跑 `docs` 与 `web`（含 `www` 浏览器验收，改到 `install.sh` 时加跑 `installer`），不触发 Rust 构建与桌面端 E2E；仅改 `crates/codesesh-cli/README.md` 不触发跨平台 Rust Clippy/单测。
- **原生平台子集（`pnpm test:rust:platform`）**：纯逻辑由 Linux 全量套件验证；macOS arm64 与 Windows x64 仅在改动 Rust 或构建配置时运行存在 OS 差异的测试子集（文件元数据、监听、权限、锁、原子替换、SQLite、子进程与 Hub/Worker 恢复）；代码无 CPU 架构分支，故 macOS x64 不重复跑 Clippy 与平台单测。改名或新增平台相关模块时，须同步 `package.json` 的过滤条件。
- **CI 与 Release 的 macOS 分工**：日常 CI 仅保留 `rust-platform` 单个 `macos-latest` runner，避免排队超时；原生打包与 Node 22 安装验收在 CI 覆盖 Linux 与 Windows，macOS 双架构制品打包、安装验收与四目标 `verify-set` 统一在 Release 工作流执行。
- **CI 与 Release 的编译优化分工**：CI 产物不发布，关闭 LTO 并将 `release` 优化级别设为 `0` 加速构建，同时各 Rust job 统一使用 `Swatinem/rust-cache` 避免增量缓存突破 10 GiB 上限互相淘汰；Release 工作流构建全优化 thin LTO 二进制并执行四目标安装与后端契约验收。
