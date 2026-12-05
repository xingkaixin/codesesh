# CodeSesh Oxlint & anti-slop policy

以规则防止的维护问题而非历史违规数决定是否启用。所有启用规则统一为 `error`（含测试），不设历史 baseline、测试目录豁免或 warning 过渡期；实际启用的规则列表以根 `.oxlintrc.json` 为准。

## 明确关闭的规则及理由

### anti-slop（6 条）

| 规则 | 关闭原因 |
| --- | --- |
| `no-array-filter-map` | 额外一次线性遍历本身不是维护缺陷，强行合并会掩盖意图并改变回调顺序与稀疏数组语义；累加器拷贝规则已覆盖实质性能风险。 |
| `no-conditional-empty-object-spread` | 条件省略在 API payload、options 和 JSX props 中语义清晰，一刀切无法区分有意结构与意外空展开。 |
| `no-shape-in-symbol-names` | 禁用 `Map`/`Set` 等词不能保证领域命名更准确。 |
| `no-unknown-parameters` | JSON、SQLite、worker 消息与错误边界需要诚实的 `unknown` 输入，AST 规则无法区分边界输入与内部契约擦除。 |
| `no-unknown-returns` | 边界读取器和递归工具 payload 透传合法返回 `unknown`，强行包装只会增加无意义概念。 |
| `no-runtime-typeof` | 不可信历史文件、网络 payload 和浏览器能力需要运行时校验，规则无法判断校验边界。 |

### `@shadcn/lint`（4 条）

`apps/web/src` 仅启用 `shadcn/no-raw-colors` 与 `shadcn/no-unknown-classes`（例外按具体类名加入 `allow`，不用通配符）；Astro 产品站不在该范围。**不启用** `no-restyle`、`no-arbitrary-values`、`no-inline-styles`、`require-static-classes`，因为图表和虚拟列表需要动态尺寸。

## 例外与升级

- 例外写在最小作用域：`oxlint-disable-next-line anti-slop/<rule> -- <具体原因>`；不安全类型断言另需在附近写 `SAFETY:` 说明不变量，仅写 “legacy” 不可接受。`reportUnusedDisableDirectives: "error"` 自动拒绝过期豁免。
- 升级 `@oxlint/plugins` 或 vendored anti-slop 时，与 `UPSTREAM.md` 记录的上游修订比对，保留上述本地决策并逐条复审新诊断，不引入 baseline。
