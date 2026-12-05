# Rust 原生制品验证

版本以根 `Cargo.toml` workspace 版本为唯一来源；支持的四个原生目标与 `@codesesh/cli-*` 平台包定义在 `crates/codesesh-cli/npm/targets.json`（打包脚本在 `scripts/rust/`）。

## 平台支持边界

- 支持目标：`aarch64-apple-darwin`、`x86_64-apple-darwin`、`x86_64-unknown-linux-gnu`、`x86_64-pc-windows-msvc`。
- **Linux 最低要求 glibc 2.35**：CI 与 Release 固定在 Ubuntu 22.04 原生 runner 构建并校验 `getconf GNU_LIBC_VERSION`；不支持更旧 glibc、musl 或 Linux arm64。npm 平台包的 `libc` 元数据不能替代实际 runner 验收。
- **交叉编译不替代运行验收**：四个目标必须消费同一份先构建好的 Web 静态资源，并在各自目标平台完成构建与验收。

## 打包与验收约束

- **零安装脚本与零回退**：npm 主包模板位于 `crates/codesesh-cli/npm/`，所有 `optionalDependencies` 绑定精确 workspace 版本；launcher 仅定位平台包、校验版本并转发参数/环境/stdio/信号/退出码，无 postinstall、无网络下载、无编译器依赖、无旧后端回退。
- **架构与哈希校验**：`scripts/rust/pack.mjs` 打包前校验 ELF/Mach-O/PE 架构，打包后解压 npm 与原生归档验证与输入二进制 SHA-256 一致；`scripts/rust/packaging.test.mjs` 覆盖错误架构/截断文件负例。
- **脱离仓库的真实安装验收**：`scripts/rust/smoke.mjs`（带 `--contracts`）在带空格与中文的仓库外临时目录以 `--ignore-scripts` 离线安装，同时验证直接二进制与 npm launcher 的版本、帮助、缺包错误、后端进程契约（扫描/HTTP/SSE/持久化/退出）与内嵌 Web 资源；纯安装 smoke 不能替代 `--contracts`。
- **发布集合核验**：汇总四目标产物目录后运行 `scripts/rust/verify-set.mjs`，校验四目标齐全、版本一致、四份主包字节一致及各平台真实 `smoke-report.json` 完整，产出 `release-set.json`。
