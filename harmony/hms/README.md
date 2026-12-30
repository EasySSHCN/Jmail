# hms/ — 华为服务隔离模块（HSP 动态加载占位）

> 对齐 docs/06-harmonyos.md §2.1、§6、§8 与 docs/02-技术架构.md **设计决策 / 设计决策 / 设计决策 / 设计决策**。

## 隔离边界（规范）

| 子目录 | 计划内容 | 状态 |
|---|---|---|
| `push/` | Push Kit token 生命周期 + 唤醒消息处理（仅"账户 X 有变化"唤醒信号，设备收到后自行拉取，零邮件内容，设计决策） | 占位 |
| `account/` | 华为账号 Login Kit 可选登录（Pro 权益载体，opt-in；ADR 设计决策 v0.1b 已入白名单，激活码兜底） | 占位 |
| `iap/` | IAP（Pro 订阅）主通道，官网激活码兜底 | 占位 |

## 动态加载约束（设计决策）

1. `hms` 以 **HSP** 形态打包，经运行时 `import(...)` 动态加载；**缺失 HMS 环境（OpenHarmony 发行版）时整层跳过，核心邮件功能（收发/搜索/备份）必须可用**（02 §4 / 06 §8 验收规范）。
2. entry/commons **禁止静态 import** 本目录任何模块——静态引用会在无 HMS 环境直接崩；只能经 feature gate + 动态 import。
3. 推送唤醒属 **opt-in 默认关**（设计决策）：仅「用户同意中继 + 提供方支持 watch（Gmail/Outlook 类）」时启用；QQ/163/126 类账户永不产生推送流量（06 §12-4 消歧口径）。

## 开发阶段 启用时

- 由 DevEco 建 HSP 模块替换本占位目录，`build-profile.json5` 的 `modules` 增加对应条目。
- OpenHarmony 双包发布（06 §8）：AGC HAP（NEXT 商店）+ ohpack 自签 HAP（sideload，不含 hms）。
