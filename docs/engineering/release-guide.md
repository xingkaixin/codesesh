# Release guide

代码合并、生成候选制品与正式发布是不同动作；完成构建或 smoke 不代表已发布。`.github/workflows/release.yml` 仅监听 `v*` tag，正式发布须获明确授权。打包与平台边界见 [rust-packaging.md](./rust-packaging.md)。

## 版本同步与预检

根 `Cargo.toml` 的 workspace version 是唯一版本号来源（CLI 版本在编译期读取，源码不另建常量）。修改 `Cargo.toml` 后运行 `pnpm sync:version` 同步 `packages/contract/package.json`、`apps/web/package.json`、`apps/www/package.json` 与 `Cargo.lock`，再执行 `node scripts/release-preflight.mjs vX.Y.Z` 校验一致性。

版本策略：`x.y.Z` 为 bugfix/小改进/仅版本文案更新；`x.Y.0` 为新功能、新 Agent 或明显行为/API 变化。

## 发布前清单

1. **技术变更日志**：同步更新 `CHANGELOG.md` 与 `CHANGELOG_CN.md`（日期使用 tag 对应的 `YYYY-MM-DD`）。
2. **产品更新日志**：在 `apps/www/src/data/changelog.ts` 顶部新增同版本的英/中/日三条记录，并验证 `pnpm --filter @codesesh/www build` 产出三语页面与 `/sitemap.xml`：
   - `title` 用用户可感知结果命名，不用内部模块名。
   - `summary` 先给对速度、可靠性、安全、工作流或支持范围的实际影响。
   - `highlights` 选 2–4 项核心变化（纯重构仅在有可感知结果时写入）。
   - `direction` 说明长期判断，不把未承诺功能写成路线图；三语按各自自然语言改写，不逐字直译，不堆叠关键词，不编造无法证明的数字。
3. **README 与落地页（按需）**：仅在用户可见能力、Agent 列表或 CLI 行为变化时同步 `README.md`、`README_CN.md`、`crates/codesesh-cli/README.md` 与 `apps/www/src`。

## npm 发布与失败恢复

`scripts/rust/publish.mjs` 仅由 Release 工作流调用：先校验并跳过注册表中摘要一致的已有版本，依次发布缺失平台包，每 10 秒轮询（平台包共用 5 分钟上限）直至全部元数据与 tarball 完整性校验通过，再发布主包 `codesesh`（独立 5 分钟上限）。

- 暂时性网络错误 / 404 / 429 / 5xx 继续轮询；权限或完整性错误立即失败。
- 超时不撤回已发布包；确认 npm 已可查询后直接重跑 Release 工作流即可跳过一致的已发版本，不覆盖、不自动盲重试结果不明确的 publish。

## curl / Homebrew / Scoop 分发

三个渠道复用 GitHub Release 原生归档：安装脚本位于 `apps/www/public/install.sh`（curl 支持 macOS 与 Linux x64 glibc 2.35+），Homebrew 仅支持 macOS，Scoop 支持 Windows x64。

- `scripts/rust/distribution.mjs` 基于 `release-set.json` 重新计算四份归档 SHA-256 并生成 `SHA256SUMS`、`codesesh.rb` 与 `codesesh.json`；严禁手填哈希或替换已发布二进制。
- `.github/workflows/distribution.yml` 使用仅授权目标仓库 Contents 读写的 `DISTRIBUTION_TOKEN` 同步到 `xingkaixin/homebrew-tap` 与 `xingkaixin/scoop-bucket`；该工作流只允许最新稳定版 tag，防止重跑旧版本降级分发渠道，文件无变化时不提交。
- 同步失败不影响已发布的 npm 与 GitHub Release，修复后手动重跑 “Sync installation channels” 即可。脚本单测见 `node --test scripts/rust/install.test.mjs`；Homebrew / Scoop 更新行为仍须在真实 macOS / Windows 上核验。
