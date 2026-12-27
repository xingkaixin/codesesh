# Hub / Worker 使用与恢复

设计决策和数据语义见 [Hub/Worker 设计](../design/hub-worker.md)。

## 启动方式

```bash
# 保持原来的单机方式
codesesh

# 只提供查询和 Web UI，不采集本机
codesesh hub

# 采集 Hub 所在机器：另起独立 Worker，同样先创建配对令牌
codesesh worker --hub http://127.0.0.1:4521 --pair-token-stdin

# 在 Hub 的“来源节点”中创建一次性配对令牌，然后在另一台机器输入
codesesh worker --hub https://history.example.com --name laptop --pair-token-stdin

# 配对后重启，不需要再次提供令牌
codesesh worker --hub https://history.example.com
```

生产部署应固定 Hub 地址。默认仍监听回环地址；对外监听沿用现有 `--host`（支持逗号分隔多个 IP 或主机名，例如 `127.0.0.1,192.168.1.20,mac.tailnet.ts.net`，全部监听器共用同一端口）、`--remote-access`、`--tls-cert`、`--tls-key` 或 `--trust-proxy`、`--public-url` 配置。本机、可信局域网和 Tailscale 私网 Worker 可以使用 HTTP；公网 Worker 必须使用 HTTPS。HTTP 地址必须是回环、私有 IPv4、RFC 6598 共享地址段（`100.64.0.0/10`，含 Tailscale IPv4）、IPv6 ULA 或链路本地地址；内网域名的全部解析结果也必须满足该条件。Worker 固定已校验的 HTTP 解析地址并绕过代理，域名地址变更后需重启 Worker。Worker 不跳过 HTTPS 证书校验，不跟随重定向。

局域网示例：Hub 执行 `codesesh hub --host 0.0.0.0 --remote-access`（或显式列出 `--host 127.0.0.1,<Hub 内网 IP>`），其他机器的 Worker 使用 `http://<Hub 内网 IP>:4521`。仍需配对和凭据验证，防火墙需允许该端口；HTTP 连接未加密。

Tailscale 示例：
- 直连 MagicDNS（保留原有本机 `127.0.0.1` 和局域网 Worker 不变）：Hub 执行 `codesesh hub start --host 127.0.0.1,<Hub 内网 IP>,<节点>.<tailnet>.ts.net --remote-access --port 4521`；其他 Tailscale 设备通过 `http://<节点>.<tailnet>.ts.net:4521/?access_token=<token>` 打开 Web，异地 Tailscale Worker 也可直连 `http://<节点>.<tailnet>.ts.net:4521`。若使用 Surge 内置 Tailscale（开启 `allow-peer-access`）等将入站直接转发到 `127.0.0.1` 的用户态实现，则不要在 `--host` 中填写 Tailscale IP/域名，直接执行 `codesesh hub start --host 127.0.0.1 --remote-access --port 4521` 即可。
- `tailscale serve` 反代 HTTPS（不暴露局域网，自动证书）：Hub 执行 `codesesh hub start --remote-access --trust-proxy --public-url https://<节点>.<tailnet>.ts.net --port 4521` 并运行 `tailscale serve --bg http://127.0.0.1:4521`；浏览器与本机/远端 Worker 均使用 `https://<节点>.<tailnet>.ts.net`。

`--agent codex,claudecode` 可以限制采集范围；不指定时启用全部受支持 Agent。Worker 会采集其可发现的全部历史，Hub 的时间窗口控制查询范围。Worker 不提供 Web UI，也不下载价格表。

配对令牌有效期 10 分钟，仅使用一次。建议通过标准输入粘贴，避免写进 shell 历史。首次配对也可使用 `CODESESH_PAIRING_TOKEN` 环境变量。长期凭据保存在本机 `worker.db`，Hub 只保存凭据摘要。

## 后台服务与终端进度

不带动作的 `codesesh hub` / `worker --hub ...` 保持前台运行。后台运行使用：

```bash
codesesh hub start
codesesh hub status
codesesh hub status --watch
codesesh hub open
codesesh hub restart
codesesh hub stop

codesesh worker start --hub https://history.example.com --name laptop --pair-token-stdin
codesesh worker status
codesesh worker restart
codesesh worker stop
```

`start` 注册当前用户的后台任务，保存当前可执行文件路径、工作目录、参数和允许的来源环境变量。配对令牌独立临时保存，配对成功后删除，不写入服务参数文件。迁移、初始化失败可通过 `status` 查看最后一次退出原因。

`start` 和 `status` 会显示两类日志的位置：

- `Service stdout/stderr`：`~/.codesesh/services/hub.log` 或 `worker.log`，收集后台进程的标准输出和标准错误，主要包含启动提示、配对信息和部分错误。正常运行时内容较少是预期行为。
- `Application logs`：默认在 `~/.codesesh/logs/`，保存应用 logger 写入的结构化日志。Hub 和 Worker 都使用 `codesesh-<PID>-<运行ID>-active.log` 命名，各进程分别写入，并自动轮转。设置 `CODESESH_LOG_DIR` 后，后台服务使用启动时保存的目录配置；相对路径以保存的工作目录为基准。

排查运行问题时应同时查看这两类日志。

项目和 Dashboard 查询超过 500 毫秒时，结构化日志记录 `perf.query`，包含缓存是否命中、读取等待、会话头读取、成本事实读取和响应构建耗时，并通过 `request_id` 与 `http.request` 关联。响应构建包含聚合计算；Dashboard 还包含活跃时间和最近文件活动查询。设置 `CODESESH_LOG_LEVEL=debug` 后，也记录较快的查询。Web 的 `app.load.done` 等待会话、Agent、项目、Dashboard 和收藏的初次加载结束，失败时记录 `app.load.error`。

Worker 的结构化日志记录连接状态变化：`worker.connected` 表示与 Hub 建立或恢复连接，`worker.paused`、`worker.recovery.pending`、`worker.recovery.done` 对应暂停和数据纪元恢复，`worker.request.failed` 记录 hello、恢复或上传请求失败（`status` 为空表示网络层失败），`worker.scan.failed` 记录来源扫描失败，`worker.lease.unreleased` 表示退出时未能释放 Hub 租约。Hub 返回的错误码记录在 `error_code`，其余错误文本按日志规则只保留指纹。

`start` 最多等待约 10 秒并显示进度，较长初始化继续在后台执行；`status --watch` 跟随初始化，直到就绪或 Worker 进入已连接、离线、暂停状态。Ctrl+C 退出观察，不停止服务。备份进度来自 SQLite 实际复制页数；迁移显示当前表和索引重建阶段，没有可靠百分比的阶段只显示活动指示与耗时。非交互输出保留阶段、周期进度和完成信息。完成的备份以 `.db` 结尾，未完成副本为 `.db.partial`。

Hub Web 服务在数据库初始化后才就绪并尝试打开浏览器；浏览器启动失败会输出原因，控制台地址仍可使用。`start` 和 `status` 输出完整控制台链接，可直接点击。本地访问默认免 token；使用 `--auth` 可显式开启认证，`--remote-access` 默认要求认证，在 Tailscale 等可信私网或已有前置鉴权的反代后可同时传入 `--no-auth` 关闭浏览器/API 的 token 检查（与 `--auth` 互斥，Worker 配对与上传凭据不受影响）。启用认证时，控制台链接包含访问 token。`--no-open` 禁止自动打开，`hub open` 可稍后打开已运行后台 Hub。进程自动重启不会重复弹出浏览器。

`restart` 复用保存的后台配置；停止后不带配置参数的 `hub start` / `worker start` 也复用配置。Worker 之前只在前台配对、尚无后台配置时，`worker start` 和 `worker restart` 会自动复用 `worker.db` 中的 Hub 地址与配对凭据，创建后台配置，不必重新配对。旧的前台命令参数没有保存；首次转后台时按本次参数和默认值配置采集范围，需限制 Agent 时显式传 `--agent`。修改服务配置时先 `stop`，再用完整参数执行 `start`。升级可执行文件后，同样执行 `stop` 和新二进制的 `start`，重新注册路径。

| 平台 | 当前实现 | 运行边界 |
| --- | --- | --- |
| macOS | 当前登录用户的 launchd job | 退出终端后继续；异常退出后重启；需要 GUI 用户会话 |
| Linux | systemd user unit | 需要可用的用户 systemd 会话；异常退出后重启 |
| Windows | 当前用户 Task Scheduler，InteractiveToken，最低权限 | PowerShell 隐藏窗口启动并保存日志；用户必须已登录；不需要管理员权限 |

这些命令不启用开机或登录自启动。Windows 不是跨用户 Windows Service，注销后持续运行不在当前支持范围。`stop` 优先请求进程正常退出；正在执行的数据库操作可能需要等待，超时会明确报告，不能据此认为已经停止。Windows 控制端失联但任务仍运行时，会拒绝报告停止成功。

后台控制端只绑定随机回环端口并校验独立令牌。不要分享 `services/*.json` 文件，它们可能包含访问凭据和本机路径。Unix 文件按当前用户私有权限创建；Windows 沿用用户目录 ACL。

## 模式切换

同一数据目录中，单机模式与 Hub/Worker 模式互斥。检查发生在迁移之前，`--json` 也不能绕过。Hub 和同机独立 Worker 可以并行。Hub 始终不采集，已移除 `--scan-local`；同一数据目录只允许一个 Worker 采集。已注册后台服务即使暂时退出等待重启，也会阻止单机启动；先运行对应 `stop`。

停止 Hub 和 Worker 后可以直接运行 `codesesh`。Hub 上已保存的历史与用户映射保留。若同机 Worker 配对的正是本机 Hub，会先接收该 Worker 的未确认队列，再使用其来源 ID 和扫描基线继续采集，避免创建一套重复来源。没有同机 Worker 的 Hub 使用原 `local` 来源。只有 Worker 的机器从仍存在的源日志重建本地历史，原待上传队列保留，不承诺找回已删除且已确认上传的源正文。

## 旧用户升级

启动角色前先执行既有的旧路径检测和迁移，这是 PR #651 的流程。若发现旧目录，非交互启动会提示停止旧版本后使用 `--migrate-data` 确认；Hub 与 Worker 都不能绕过这一步。迁移失败时不会启动角色。

旧路径迁移完成标记与数据库 schema 版本分别判断。已经完成 PR #651 的机器不会重复旧目录迁移，但仍可能需要后续 schema 升级；当前 schema 再次启动不重复备份。

迁移后：

- Hub 复用 `codesesh.db` 和用户状态库，存储 schema 分别升级到 38 和 4。旧会话、收藏、自定义标题都归属于 `local`。纯 Hub 也能浏览这些历史，但不会自动扫描。
- 本机采集由独立 Worker 完成。同一数据目录的 Worker 配对本机 Hub 后沿用 `local`，自动读取采集基线，不需要选择 `--history`，也不会把旧归档重新上传成另一个来源。
- Worker 连接其他 Hub 且发现旧单机数据库时，第一次采集前必须明确使用 `--history import` 或 `--history ignore`。导入会把旧数据库中的本机来源会话写入待上传队列，即使源日志已不存在也可以上传。忽略只跳过该旧归档，仍采集可发现的源日志。
- 两个选择都保留旧数据库和用户状态文件。Worker 不上传旧收藏、自定义标题或项目分组，也不自动清理用户旧文件。上传确认只清理 Worker 自己的待确认内容。

升级涉及 SQLite schema 变化。需要回退旧版本时，应恢复升级前的整套备份，不能直接让旧程序打开已升级的数据库。

## 同机来源识别

“同机”在实现中指共享同一 CodeSesh 数据目录和持久安装身份。不能仅凭回环地址、主机名或相同源路径认定，因为代理和其他用户也可能使用相同地址或路径。

Hub 创建私有 `local-worker-key`。Worker 配对时对 Hub 身份、一次性令牌和自己的上传流生成 HMAC 证明；Hub 校验成功才分配保留的 `local` 来源，仍要求有效配对令牌。证明不发送私钥，错误证明不能取得本机来源。其他机器/数据目录保持独立来源。

同机 Worker 只读 Hub 旧库，事务保存自己的会话基线及 checkpoint，不改 Hub 归档，不生成旧库导入队列。随后所有变化通过普通同步接口交给 Hub 写入。若还有未确认上传或正在恢复，不用旧库覆盖这些 Worker 状态；Hub 数据代号变化仍走原恢复流程。重新配对同一本机来源会更换凭据，保留 `local` 的历史和用户映射。

升级后先重启 Hub，再启动 Worker，以加载本机身份支持。已经由旧实现以其他来源 ID 导入的重复数据不会被自动删除或合并。

## 同步与状态

普通断网或 Hub 停机时，Worker 持续扫描，将变化持久写入 `worker.db`。Hub 关停期间，握手或上传可能收到可重试的 503。Worker 在 Hub 恢复后补传。第一版没有积压容量上限；实际磁盘写入失败会保留原 checkpoint，并报告错误。明确的版本不兼容、凭据拒绝或流冲突会暂停上传和采集，保留队列，低频重新握手；暂停原因跨进程重启保存。

正文变化使用分片完整快照，单片原始数据 256 KiB。标题等元数据独立上传，不重传正文。第一版没有追加消息的差分补丁优化，因此大型会话频繁追加时的带宽应在真实环境验收。

Hub 内容写入与确认水位在同一个事务里提交；Worker 收到匹配的序号、流和摘要后才确认。分片即使已单独确认，也保留到整个快照提交确认，以便恢复时重放。Worker 确认后保留轻量扫描基线，SQLite 文件的物理大小不保证立刻缩小，空闲页会复用。

常规心跳 15 秒，版本或凭据暂停后 60 秒。Worker 与单机模式使用同一套文件监听，只重新扫描监听到变化的 Agent，同一 Agent 两次扫描至少间隔 5 秒；历史未扫完的 Agent 连续分页，采集失败的 Agent 每 5 秒重试。监听无法启动时退回每 5 秒轮询全部 Agent。扫描在独立 blocking 任务中逐个处理 Agent，不阻塞心跳与已有积压上传；一个 Agent 失败不阻止其他 Agent。恢复、重采集或暂停后，旧扫描结果不会推进新 checkpoint。失败重试有退避和随机延迟。每 Worker 一个上传在途，成功确认后立即发送下一条，队列为空时等待扫描或恢复操作产生待上传数据。Hub 最多同时处理 8 个上传请求，容量忙时返回可重试响应。控制请求与上传共享现有单 writer，但为控制请求保留队列空间。

同一节点的进程实例有 60 秒活动租约，防止复制 Worker 状态后两个进程同时写入。正常停止 Worker 会释放自己的租约；Hub 停机期间释放失败时，Hub 在持有独占进程锁、开始接收请求前清理上次进程遗留的租约，因此先停 Hub、先启动 Worker 也可以恢复。Hub 持续运行而 Worker 未能释放租约时，仍需等待旧租约到期；实例冲突响应要求 2 秒后重试，Worker 加少量随机延迟，不再固定暂停一分钟。节点身份、上传确认和持久化队列保持不变；不要通过删除数据库绕开此保护。

节点列表每 5 秒查询一次，并独立更新离线时间判断；超过 60 秒没有心跳或上传，显示离线。正常前台浏览时，离线状态会在最后一次联系后的约 60–65 秒内显示，收到新心跳后恢复。

节点列表显示队列批次数、字节、最早积压时间、最近联系与最近确认时间。采集详情包括当前 Agent、最近一次成功扫描时间和各 Agent 的错误，并提供处理建议。Agent 没有变化时不扫描，成功扫描时间也不前进；成功时间跨 Worker 重启保留。采集状态单独标记 Hub 收到上报的时间，超过 60 秒的状态不会当作实时状态。旧 Worker 未上报时明确显示详情不可用。批次数是协议操作数，不是会话或消息数。离线时数字是最后一次心跳报告，不代表当前机器的实时积压。

## 版本与重采集

Worker 产品版本必须在 Hub 声明的最低版本与 Hub 当前版本之间，并通过协议版本与 payload 版本检查。当前初始最低版本为 `1.1.1`；后续发布必须显式维护该下限。建议先升级 Hub，再升级 Worker。预发布版本只允许完全相同的版本配对。

“来源节点”可以对单个或全部已配对且未撤销的 Worker 发起重采集，并选择 Agent 范围。空范围表示每个 Worker 启动时启用的全部 Agent。指定未启用 Agent 或解析修订不匹配时，任务失败并给出原因，不能显示成功。

任务保存在 Hub；离线 Worker 回来后领取。同一节点、同一 Agent 范围的未结束手动任务会复用，不重复排队。仅尚未派发的任务可以取消；Hub 派发时立即标记，避免取消与领取同时发生。面板优先展示活动任务和排队数量，历史按需分页加载，节点轮询只返回活动任务及每个节点最近结束的任务。同一任务不会重复重置扫描；只有扫描结束且任务对应的上传水位已被 Hub 确认，任务才完成。正常解析器修订变更沿用原扫描器的基线失效机制。

任务显示手动、Hub 数据恢复或 Worker 替换等触发原因。Worker 通过可选采集状态上报一个待完成 Agent 的 checkpoint 进度，显示已扫描的来源项数和本轮总数；来源项可能是文件或数据库中的会话，不代表上传批次或任务总体百分比。只展示与当前任务 ID 匹配且未过期的在线进度；旧 Worker 未上报时仍显示待完成 Agent。扫描结束后显示等待上传确认，积压批次与字节沿用节点的待上传信息。

同机 Worker 与远程 Worker 使用相同的上传、确认、心跳和持久重采集任务机制。Hub 不再有内置采集器。

## 来源隔离

会话身份是来源节点、Agent、来源会话 ID 的组合。两台机器相同 ID、相同项目路径不会合并。旧本机会话继续使用原 URL，远程会话路径增加 `/nodes/{node}/...`。

收藏、自定义标题和项目分组由 Hub 管理；来源标题更新和重采集不能覆盖用户映射。路径只是来源机器的描述，不传输实际图片、附件或路径文件。远程会话隐藏在 Hub 本机继续会话的按钮。

来源节点面板以 Hub / Worker 连接概览展示状态，选中节点可查看积压、最近心跳、兼容性和重采集任务。会话浏览保留在主页面，通过来源筛选切换。重采集操作在确认窗口中选择 Agent 范围并确认目标节点；批量重采集和撤销访问也必须确认。配对窗口区分本机、局域网和公网，公开地址已配置时优先预填。可选择前台运行或后台服务，生成对应命令，不启用自启动。窗口通过当前令牌对应的配对结果确认成功并显示来源 ID；令牌过期可直接重新生成。配对码复制成功显示“已复制”，失败显示手动复制提示，过期后禁用复制。

节点改名不改变身份。Hub 地址改变时，使用新 `--hub` 地址启动 Worker；Worker 使用原凭据验证仍是同一个 Hub，验证成功后保存新地址。

撤销节点只拒绝后续接入，保留已归档历史，同时使之前生成的替换令牌失效。已撤销且无任何归档会话的非本机空节点可以移除。

更换机器或恢复丢失的 Worker 凭据时，在原节点选择“替换 Worker”，确认后生成绑定该来源的一次性令牌，再在替代 Worker 上执行配对命令。令牌有效期 10 分钟；重新生成会使该节点前一个替换令牌失效。生成令牌不会中断旧 Worker，替代 Worker 配对成功后才轮换凭据、释放旧实例租约，并安排重采集。旧凭据及仍在排队的旧请求不能继续写入。原来源 ID、节点名称、归档和 Hub 上的收藏、标题、分组保持不变。已撤销节点也可通过新的替换令牌恢复访问。本机 `local` 来源仍要求此 Hub 数据目录中的安装证明，不能交给其他机器冒认。

普通“添加 Worker”配对仍创建新的远程来源。若确实需要重新配对，创建新令牌，在已配对 Worker 上显式使用 `--pair-token-stdin` 或 `--pair-token`；新来源身份不会冒认旧节点。待确认内容保留、重新编号，并触发恢复重采集。旧节点历史仍属于旧身份，因此重新配对可能让同一源历史以新来源再次出现，这是显式重新建立来源的结果。

## Hub 数据恢复

文件位于 `~/.codesesh`：

| 文件 | 作用 |
| --- | --- |
| `codesesh.db` | Hub 会话、搜索、同步水位、恢复代号与任务 |
| `hub-control.db` | 独立保存配对节点、凭据摘要与撤销状态 |
| `hub-identity` | Hub 安装身份 |
| `local-worker-key` | 同机来源证明的私钥，不通过网络发送 |
| `state.db` | 收藏、自定义标题、模型价格覆盖规则等，沿用当前单机布局 |
| `worker.db` | 仅 Worker 使用的绑定、扫描基线和未确认内容 |

备份时先停止 CodeSesh，再备份完整 `~/.codesesh`，包括仍存在的 SQLite WAL/SHM 文件；不要复制一部分活跃 SQLite 文件当作一致备份。源日志不包含在 CodeSesh 备份中。

恢复流程：

1. 停止 Hub，恢复完整备份，保留正确的 `hub-identity`、`hub-control.db` 与用户状态。
2. 使用 `codesesh hub --recover-data` 启动一次，生成新的数据代号。以后普通启动不再传这个参数。
3. Worker 发现数据代号变化后，先重放仍保留的未确认内容，再重新扫描可读取源历史。
4. 在节点面板检查恢复任务、积压和缺失正文数量；不能只看在线状态。

仅内容数据库丢失、身份和配对注册库仍存在时，会自动创建新数据代号，并复用原节点身份。普通重启不改变代号。

恢复旧备份不能总靠接收水位判断丢失，因此必须使用 `--recover-data`。如果完整身份或凭据注册库也丢失，需要明确重新配对。Worker 已确认并清理的正文若源日志也删除，只能依靠 Hub 备份恢复；系统不能保证重采集找回已不存在的数据。恢复期间收到没有正文的元数据，或 Hub 缺少基线而无法应用的差分快照，会保留为待修复记录，并显示缺失数量；收到该会话的完整快照后清除。

## 当前实现的接口与边界

Worker 入口为 `POST /api/worker/pair`、`hello`、`upload`、`recover`。管理入口为 `/api/nodes`、`/api/nodes/pairing-token`、`/api/nodes/rescan`、`/api/nodes/{node}/name`、`/api/nodes/{node}/revoke`、`DELETE /api/nodes/{node}`。Worker 与浏览器使用不同授权边界。

系统级常驻服务、开机自启动、通用消息中间件、多 Hub、副本选举、附件传输、远程 shell、自动删除旧归档均不在第一版范围内。
