---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: droid-session-history
---

Factory Droid 将本地会话以 JSONL 文件保存在 `~/.factory/sessions/`（设置 `FACTORY_HOME_OVERRIDE` 可替换 `~` 主目录，从而读取 `$FACTORY_HOME_OVERRIDE/.factory/sessions/`）。在终端恢复旧会话可运行 `droid --resume <session-id>`；如需在本地跨仓库搜索提示词、工具输出、子 Agent 与文件路径，运行 `npx codesesh --agent droid --days 0`。

## Factory Droid 会话文件的存储位置

- **会话记录：** `~/.factory/sessions/`（扫描两层目录内的 `*.jsonl` 文件）
- **自定义模型映射：** `~/.factory/settings.json`（CodeSesh 会自动解析其中的 `customModels` 映射）
- **环境变量覆盖：** 设置 `FACTORY_HOME_OVERRIDE` 替换主目录 `~`，改读 `$FACTORY_HOME_OVERRIDE/.factory/sessions/`

## 在命令行恢复 Factory Droid 会话

已知会话 ID 时，直接在终端恢复：

```sh
droid --resume <session-id>
```

只记得改过的文件或报错关键词时，先在 CodeSesh 里跨项目搜索，再在详情页一键复制 `droid --resume <session-id>`。

## 用 CodeSesh 搜索和回放 Droid 历史

扫描本机全部 Droid 会话：

```sh
npx codesesh --agent droid --days 0
```

仅查看当前仓库：

```sh
npx codesesh --agent droid --days 0 --cwd .
```

打开 `http://localhost:4521` 后，你可以：

- **跨仓库检索消息与命令输出：** 按正文、命令结果或文件路径快速定位历史对话。
- **查看嵌套子会话树：** 将子 Agent 记录挂在父会话下方按时间线回放。
- **查看会话级用量与估算成本：** Droid 按会话级保存 Token 用量，Dashboard 会将会话及子 Agent 的用量和估算费用计入根会话的最后活跃日。

## 找不到 Droid 会话时怎么排查

- **核对 `FACTORY_HOME_OVERRIDE`。** 该变量指向包含 `.factory/` 的主目录，而不是直接指向 `sessions/`。
- **加上 `--days 0`。** 默认命令只显示最近 7 个本地日历日内活跃的会话。
- **检查缺少模型或目录字段的旧记录。** 未记录模型名或工作目录的旧会话仍可阅读，但不会计算估算费用或自动归组到仓库。

对比其他工具见[跨 Agent 历史路径总表](/zh/guides/session-history/)，查看用量报表见 [Token 用量与成本指南](/zh/guides/usage-and-costs/)。
