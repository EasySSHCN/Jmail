# 发布冒烟 10 条 checklist（固化版 · 2026-12-23，演练缺口 G5 收口）

> 依据：`AGENTS.md` 发布闸门五条新措施①（项目负责人 2026-12-22 确认，10 项为下限）。
> 权威脚本：`scripts/verify-release-smoke.ps1`（`-ListOnly` 输出与本文一致；本文件与其互为镜像，改一处必同步另一处）。

## 执行窗与证据路径约定（全条目通用）

- **执行窗**：真机项（DEVICE）一律在 **Windows 测试机发布窗**内执行；静态项（STATIC）在构建后/发布前任意时点由脚本当场跑。
- **证据路径**：`evidence\chd-<版本>-smoke\<执行日期 yyyymmdd>\S<NN>\`（每条目一个子目录，截图/日志/台账行全部落此）。
- **台账**：每次真机执行在真机通道监管台账申请区留开工/释放行；任一条目 FAIL/UNVERIFIED 按 `AGENTS.md` 措施②口径放行（核心路径不得随批，非核心须 项目协调 记名豁免）。

## 10 条判据（S01–S10）

| # | 条目 | 类型 | 判据/指针 | 证据约定 |
|---|---|---|---|---|
| S01 | 右键转移到 | STATIC（核心） | `verify-move-chain.ps1`：①a-i 单封右键未打开态（moveAskThreadId 透传+渲染门+runMoveAsk 优先级） | 脚本输出留档 |
| S02 | 拖拽移动 | STATIC（核心） | `verify-move-chain.ps1`：③a-e 拖拽单次批量 IPC（x-jmail-threads MIME 往返）；真机拖拽行为=Windows 测试机 补 | 脚本输出留档；真机部分落 S02\ |
| S03 | 多选批量 | STATIC（核心） | `verify-move-chain.ps1`：②a-e 多选逐封 N 调用+失败项保留；辅证 `verify-batch-move.ps1` | 脚本输出留档 |
| S04 | 收发信 | DEVICE（核心） | 添加测试账户→收信（新邮件入列表）→发信（SMTP 回执+已发送可见）；logcat/hilog 无 ERROR | `S04\{收信截图.png,发信回执截图.png,logcat.txt}` |
| S05 | 搜索 | DEVICE | 搜索框输入关键字→结果命中已知邮件主题；静态辅证：core compile_search_query 单测（verify-mobile-matrix C06） | `S05\{输入截图.png,命中截图.png}` |
| S06 | 设置切换 | DEVICE | 主题/语言切换立即生效+重启保持；静态辅证：四语言 i18n 键位 verify 脚本 | `S06\{切换前.png,切换后.png,重启保持.png}` |
| S07 | 账户添加 | STATIC | `verify-harmony-wizard-hint.ps1`：hint 化断言（other 端口空+placeholder 993+QQ/163 预填不变）；真机补添加向导全流程（WizardProgress） | 脚本输出留档；真机部分落 S07\ |
| S08 | 升级链 | STATIC（核心） | 脚本内联断言（verify-upgrade-regression.ps1 在位+SHA256 主判据+-Execute 开关）；`-Execute` 真升级链=Windows 测试机发布窗必跑（N-1/N-2 双基线） | Windows 测试机 证据目录见 `docs/08-engineering-release.md §7.3.1` |
| S09 | 启动失败恢复 | DEVICE | 坏 data 目录/损坏配置→启动进恢复/重建路径不白屏；指针：verify-upgrade-regression 失败回滚段口径复用 | `S09\{坏数据注入前.png,恢复路径截图.png}` |
| S10 | 设置分组渲染 | DEVICE | 设置页分组卡片完整渲染无空组；静态辅证：verify-mobile-matrix H01（设置页四行有回调） | `S10\{设置页全分组截图.png}` |

## 快捷调用

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-release-smoke.ps1            # 静态项全跑 + 真机清单
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-release-smoke.ps1 -ListOnly  # 只打印清单（判据指针逐条）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-release-smoke.ps1 -Strict    # 有 DEVICE-STUB 即 fail-closed
```

> 附：W7 线上产物校验固化脚本 `scripts/verify-remote-range.ps1`（16 路 Range GET+sha 断言，演练 G4 收口），用法见脚本头注释。
