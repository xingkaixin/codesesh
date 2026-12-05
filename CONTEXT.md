# CodeSesh 领域术语

CodeSesh 将多个本地 AI Coding Agent 的原生历史归一为可统一发现、检索和浏览的会话。

- **Agent**：产生并持有原生编码会话历史的本地 AI 编码工具。
- **Session Source**：Agent 持有的一份原生会话记录（文件、目录或数据库记录）。
- **Session**：由一个 Agent 产生、经 CodeSesh 归一化后可统一浏览的编码对话。
- **Session ID**：Agent 在自身命名空间内赋予 Session 的不透明标识，不全局唯一，也不应拆解解释。
- **Session Reference**：唯一标识 Session 的复合身份 `(source_node_id, agent_name, session_id)`。本地节点在线上格式中可省略，反序列化默认 `local`。
- **Session Hierarchy**：由 Session Reference 与 `parent_reference` 表达的亲子关系；缺父或成环的 Session 仍作为未挂载条目保留。
- **Session Head**：用于列表、分组、搜索和统计的轻量摘要，不含完整消息正文；其统计仅归属该 Session，不包含后代汇总。
- **Identified Session Head**：已通过共享投影补全 `Project Identity` 的 Session Head；持久化、Live Snapshot 与公开列表契约仅接收完成态（Rust `SessionHead.project_identity` 与 SQLite `project_identity_kind`/`key` 均为必填）。
- **Inclusive Session Stats**：从 Session Hierarchy 派生的汇总，包含目标 Session 与每个可挂载后代 Session 恰好一次。
- **Session Detail**：包含完整归一化消息与工具活动、用于回放的详细内容。
- **Project Identity**：跨 Agent 聚合同一代码项目的复合身份 `(kind, key)`。
- **Project Group**：按同一 Project Identity 聚合的 Session Head 集合。
- **Live Snapshot**：已提交持久化后发布的不可变 Session Head 视图及其派生统计。
- **Session Alias**：用户为 Session Reference 指定的自定义显示名称，不改变身份。
- **Bookmark**：用户标记的收藏条目，身份始终由 Session Reference 决定。
- **Smart Tag**：根据 Session 内容自动归纳的工作类型标签。
- **File Activity**：Session 中对文件路径发生读取、编辑、写入或删除活动的归一化汇总。
- **Hub**：集中保存、查询和展示多个来源节点 Session 并维护用户状态的运行角色。
- **来源节点（Source Node）**：Session 来源的持久身份，独立于采集进程是否运行；离线或未启用采集时历史仍归属该节点。
- **Worker**：在来源机器采集 Session 并可靠上传到已配对 Hub 的运行角色。
