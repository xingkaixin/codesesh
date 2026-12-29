---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: kimi-session-history
---

Kimi-Cli 将本地会话保存在 `~/.kimi/sessions/`（可用 `KIMI_SHARE_DIR` 覆盖根目录），Kimi-Code 将会话保存在 `~/.kimi-code/sessions/`（可用 `KIMI_CODE_HOME` 覆盖根目录）。在终端恢复对话可运行 `kimi -r <session-id>`；如需在本地 Web 界面跨仓库搜索消息、工具输出、推理过程与估算成本，运行 `npx codesesh --agent kimi,kimi-code --days 0`。

## Kimi-Cli 与 Kimi-Code 的会话存储位置

CodeSesh 会自动发现两种本地目录：

- **Kimi-Cli（`kimi`）：** `~/.kimi/sessions/`（设置 `KIMI_SHARE_DIR` 替换 `~/.kimi`）
- **Kimi-Code（`kimi-code`）：** `~/.kimi-code/sessions/`（设置 `KIMI_CODE_HOME` 替换 `~/.kimi-code`）

两者均保存在本地磁盘上，CodeSesh 全程以只读方式解析建立索引。

## 在命令行恢复 Kimi 会话

已知会话 ID 时，可直接在终端恢复：

```sh
kimi -r <session-id>
```

只记得报错信息或改过的文件路径时，先在 CodeSesh 里跨项目全文搜索，再从详情页一键复制带目录上下文的 `kimi -r <session-id>` 命令。

## 用 CodeSesh 搜索和回放 Kimi 历史

同时扫描 Kimi-Cli 与 Kimi-Code 全部历史：

```sh
npx codesesh --agent kimi,kimi-code --days 0
```

仅查看当前仓库：

```sh
npx codesesh --agent kimi,kimi-code --days 0 --cwd .
```

打开 `http://localhost:4521` 后，你可以：

- **跨仓库全文搜索：** 检索提示词、助手回复、工具输出和文件路径。
- **完整回放工具调用与推理：** 按发生顺序查看命令执行、工具失败记录与思考步骤。
- **核对 Token 与估算费用：** 汇总 Kimi-Cli（含子 Agent 用量）与 Kimi-Code 的 Token 消耗并按模型单价估算成本。

## 找不到 Kimi 会话时怎么排查

- **检查 `KIMI_SHARE_DIR` 与 `KIMI_CODE_HOME`。** 确保启动 CodeSesh 的终端导出了与 Kimi 一致的目录变量。
- **加上 `--days 0`。** 默认只展示最近 7 个本地日历日内活跃的会话。
- **同时包含两个 Agent 名称。** 如果混用过 Kimi-Cli 和 Kimi-Code，请使用 `--agent kimi,kimi-code` 或去掉 `--agent` 参数。

对比其他工具路径见[跨 Agent 历史路径总表](/zh/guides/session-history/)，查看成本报表见 [Token 用量与成本指南](/zh/guides/usage-and-costs/)。
