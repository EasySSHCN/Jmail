# jmail-rules

**职责**：规则/过滤器引擎——条件匹配（subject/from/has_attachment/risk_flags）、动作描述（move/mark/label/notify/delete_local）、优先级排序与 `stop_processing` 短路；trigger ∈ {incoming, manual, both}（02 §5.1 `rule` 表；account_id NULL = 全局规则）。

**边界**：
- 只依赖 `jmail-model`；条件/动作以 JSON 存 `rule.conditions_json` / `actions_json`。
- 规则评估输入由 `jmail-api` 组装（消息最小投影），动作执行回调经 `jmail-api`/`jmail-store` 落地。

**不得做什么**（红线）：
- 规则不得直接读写 DB、不得联网（纯内存评估）。
- 未知条件/动作一律不匹配、不执行（宁缺勿滥，防规则注入）。
- 规则为纯本地数据，禁止参与任何服务器同步（D-14 冲突表）。
