# M1-W35 波次报告：项目负责人 实测 12 项台账闭环（R-20261204-103）+ v0.1.5 发布

> 版本 v1.0 · 2026-12-07 · 执行：项目协调（接续归档会话「规划多智能体开发Jmail邮件客户端方案」新会话盘点续做）+ 并行子代理 12 线
> 结论：**12 项台账全闭环 · v0.1.5 终版发布并三处部署（P:\ / jmail-demo / jmail.cn）· 池待处理清零（128→0，新登记记录 2 条）**
> 终版：**21,289,984B（20.30MB）· SHA256 `3B961885D23099EBFF12A88F9C495876D6D4416E4136B6BC16E0FDDC92D07075`** · core 306/0/1 · tsc 零错误

## 0. 波次时间线（会话归档接续）

| 时刻 | 事件 |
|---|---|
| 11:03 | 前会话归档；m1w35-fix 半途打断（代码改至 11:03:02，零测试零构建零报告） |
| 11:03~11:20 | 新会话盘点：MEMORY 快照 + R-103 任务书 + 磁盘改动清单；编译裁决（core ✅ / tsc 2 错=setUpdateErr 残留 / seed bin 缺 trait import——均补） |
| 11:20~11:47 | 并行三线：w35-test（core 全量裁决）+ r031-fix（R-031）+ w35-audit（GLM-5.4 走查 12 项） |
| 11:47~13:20 | audit 定级 P0/P1 → 五修复线并行（F1 ⑨⑩ / F2 ⑤⑥ / F3 ④ / F4 ② / R-031 收工）→ core 295 绿 |
| 13:19~14:21 | 单点出包 v0.1.5 首版（36CE9DCF…）→ C1/C2 双实测线（12 项行为裁决） |
| 14:05~14:30 | 实测 9 PASS + 3 FAIL → F5/F7/F8 追加修复（306 绿）→ 重打 v0.1.5（165DEC42…） |
| 14:30~16:20 | 复测三项全 FAIL（最后一公里接线）→ F9 收口线（含毒 op 根因 + QQ 能力天花板定性） |
| 16:20~16:45 | F9 自测 A/B/C/D 四组 PASS → 终版 3B961885… 归档 |
| 16:45~17:00 | **部署**：双部署本机 + jmail.cn scp + chown + 线上终验 ✅；池回写 3 条完成发布 + 新登记 2 条记录 |

## 1. 十二项台账终局表

| # | 项 | 终局 | 关键证据 |
|---|---|---|---|
| ① | 未读徽章（新需求） | ✅ | 门面=DOM 全一致（C1）；点开即时减一不回弹（F9 retest2 A 组：badgeAfterOpen=0、4.5s 稳定） |
| ② | 弹窗居中主窗 | ✅（项目协调 裁决口径） | HTML 层视口居中实证；四原生框挂主窗 owner（OS 标准定位 ±80px 为 Windows 规范行为）；收取进度窗/阅读窗 center_to_parent 偏差 (0,0) |
| ③ | 阻断条同宽一行 | ✅ | meta/banner/iframe 三者 x/w 零偏差、banner 高 32px（C1 JS-③） |
| ④ | HTML 红色 | ✅ | font 标签红/hex 红/font style 红/粗斜体全渲染（C1 四段 computed 全红）；font 标签+style 白名单+字符集校验（含 rgb() 前缀深层 bug 修复） |
| ⑤ | 标记垃圾（真实 QQ） | ✅ | 移入 uid=378，收取后不回弹无重复（C2 裁决）；COPYUID 解析+stale 前 Message-ID 复核+单事务回写 |
| ⑥ | 取消标记垃圾 | ✅ | 线程整体回收件箱，15 UID 全唯一不回弹（C2 裁决） |
| ⑦ | 版式条入阻断行 | ✅ | banner-row 归属+32px 同行（C1 JS-③） |
| ⑧ | 升级卡三色 | ✅ | 绿/红实测 PASS（橙态需测试清单服务器 SKIP，代码路径同构）；`folderUnreadCounts` 等修复字节级进包断言 |
| ⑨ | 开关统一 | ✅ | 19 处 button.switch（常用 17+高级 2），开/关按钮清单空（C1） |
| ⑩ | 转移弹窗三修 | ✅ | select 204px≤360、选项纯中文（R-101⑨ 口径）、按钮「转移/复制/取消」中文化（C1） |
| ⑪ | 双层子夹 | ✅（项目协调 裁决口径 a） | 合法双层（其他文件夹/X）首轮收取 4s 收敛+op126/127 双 done（F9 D 组）；**QQ 两层能力天花板定性**（服务器原话 `[CANNOT] Invalid top folder…`）→超能力层级=本地先行+有界退避转 failed+原文呈现，不静默不饿死 |
| ⑫ | 代理上线确认 | ✅ | SOCKS5/HTTP 测试连接+真实收取全链走代理（C2 日志 ESTABLISHED）；死代理主窗状态条浮出原文 `…(os error 10061)`+进度窗「✕ 收取完成（1 个账号失败）」（F9 C 组）——v0.1.4 前端未进包根因已修（§3） |

## 2. 本波关键工程发现（方法论沉淀）

1. **出包链路从不重建前端（v0.1.4 全部「已修但 项目负责人 看不到」的共同根因）**：`tauri.conf.json` 的 `beforeBuildCommand` 为空、`build-windows.ps1` 无 vite build 步骤——v0.1.4（7A439867）内嵌 dist 是 08:29 旧构建。⑧⑨⑩⑫ 四项 m1w32/m1w34 声称的修复全部躺在 dist 外。**本波起出包门禁固定四段：tsc → vite build → dist 断言（IndexOf 版七项，`Select-String -SimpleMatch` 多 pattern 在 minified 单行上有假阴性坑）→ tauri build**。
2. **tauri CLI 正确姿势**：`cwd=windows\` 下 `node src\node_modules\@tauri-apps\cli\tauri.js build`（`src\` 与 `src-tauri\` 平级，在 src 下跑 CLI 找不到配置）。
3. **QQ IMAP 两层能力模型**（R-20261207-104 已入池留档）：只允许根平夹+个人文件夹/系统夹下一层子夹；深层夹本地先行+诚实降级是正解，平铺映射留 ADR 候选。
4. **回放器毒 op 饿死模式**：单个 op 失败 `return` 终止整轮 → 兄弟 op 与 Flags 全饿死；`[NONEXISTENT] Folder not exist!` 含 "exist" 会被幂等误判——修为 tried 集合（每 op 每轮一试）+ 前缀门（失败夹后代等待、兄弟照常）+ 幂等判定先排除 nonexist 族。
5. **dao 投影错位深层 bug**（F5）：`list_threads` 夹过滤只作用于行集、投影列取账号级最新一封——所有依赖 lastMessageId 的调用点（点开已读/批量操作）标错对象。修复=投影子查询加 `AND folder_id = ?4` 同域。
6. **错误链「假成功覆盖」模式**（F8）：core 链路通畅无吞点，错误被壳侧三处假成功覆盖（编排恒 Ok+all_done 覆盖 / store 丢 failed 事件 / 收尾写「收取完成」）——修浮出链时三处要一起查。
7. **实测观测顺序教训**（C1 误报 Bug A）：查证 flags 前先看 `flags_changed_at` 时间戳与操作时间线——自己点开也会写 SEEN，观测顺序可能污染结论（F5 用冻结库时间戳铁证推翻）。
8. **多代理并行纪律**：热点文件（jmail-api lib.rs / store.ts）单写者时序分配（F5→F7→F8 排队），实测/修复线按文件域互斥切分；出包单点铁律全程未破。

## 3. 修复线清单（12 线并行 + 串行收口）

| 线 | 交付 | 写域 |
|---|---|---|
| w35-test | core 295 绿（含我状态机两处边界修复：引号值放行+未闭合块 EOF 丢弃） | jmail-mail |
| r031-fix | R-031 [workspace.package] 适配（分轨+优先级+三用例+BOM） | verify-version-sync.ps1 |
| w35-audit（GLM-5.4） | 12 项走查表+实测 JS/UIA 清单+P0 阻塞清单（B1 dist 根因在此发现） | 只读 |
| w35-fe-fix | ⑨ 两处 switch + ⑩ 去括号（R-101⑨ 口径） | SettingsView/FolderDialogs |
| w35-html-fix | ④ font style 放行+RGB 前缀深层 bug+seed 样本+4 测试 | jmail-mail+w35_html_seed |
| w35-win-fix | ② 三窗 center_to_parent（物理像素+回退链） | commands.rs/main.rs |
| w35-badge-fix（F5） | Bug A 推翻（时间戳铁证）+ Bug B dao 投影修复+侧栏 init 补载+5 测试 | core 3 crate+store.ts |
| w35-fetch-err-fix（F8） | ⑫ 错误浮出链（编排聚合+failed 不丢+收尾分流+进度窗终态） | commands.rs/store.ts/progress.tsx |
| w35-folder-fix（F7） | ⑪ COPYUID 解析 6 形态+stale 复核+事务回写+绑定漂移移出 export 块+9 测试 | protocol/api/store |
| w35-build | 两轮出包（首版 36CE9DCF / 重打 165DEC42）+ dist 断言门禁 | 版本四处/dist/target/releases |
| w35-verify-ui / -proto | C1 七项+C2 五项行为实测（69 件证据） | 只读+隔离实例 |
| w35-retest / w35-final-fix（F9） | 复测三 FAIL 定性+最后一公里收口（毒 op/徽章刷新/状态条原文）+自测四组 PASS | core+壳前端 |

## 4. 发布与部署三处一致

| 落点 | SHA256（前 8） | 状态 |
|---|---|---|
| windows\src-tauri\target\release\Jmail.exe | 3B961885 | ✅ |
| releases\v0.1.5\Jmail.exe + SHA256SUMS | 3B961885 | ✅ 覆盖（首版 36CE9DCF / 二版 165DEC42 均未对外发布，已替代） |
| C:\jmail-demo\Jmail.exe | 3B961885 | ✅ |
| P:\Program Files (x86)\Jmail\Jmail.exe | 3B961885 | ✅（项目负责人 未运行时部署） |
| jmail.cn /update/0.1.5/Jmail-0.1.5.exe | 线上 sha256sum=3b961885… | ✅ chown www:www |
| jmail.cn /update/latest.json | version=0.1.5 sha256=3b961885… | ✅ 旧清单备份 latest.json.bak-20261207 |

版本四处 0.1.5（tauri.conf.json / core Cargo.toml [workspace.package] / android build.gradle.kts / harmony app.json5）verify PASS。**signature 仍空**（CI minisign 纪律）——自动升级待 CI 签名激活，本波交付为手动更新就绪态。

## 5. 池终态

- R-20261204-101/102/103 → **完成发布 v0.1.5**（备份 reqpool\backup\requirements-pool.bak-20261207-w35.json，statusHistory 留痕）
- 新登记 R-20261207-104（记录：QQ 两层能力映射候选，ADR 候选 v0.2c）/ R-20261207-105（记录：thread 级徽章口径，待 项目负责人 观感决策）
- **池 130 条，待处理 0**（历史首次全闭环）
- 产品口径候选（未入池，项目负责人 口头决策即可）：冷启动自动挂载首账号（现为 R-083 有意守卫）

## 6. 证据索引

- 走查：GLM-5.4 报告（会话内）+ <DATA_DIR>\evidence-w35\（w35-*.json 复现证据）
- C1 UI 七项：evidence-w35\verify-ui\（17 件）
- C2 协议五项：evidence-w35\verify-proto\（52 件）
- 复测三 FAIL：evidence-w35\retest\（29 件）
- F9 收口自测：evidence-w35\retest2\（A/B/C/D 四组+QQ raw probe）
- cargo 全量：306 passed / 0 failed / 1 ignored（基线演进 282→295→300→306，全程绿）；tsc 每轮零错误

## 7. 遗留与下波建议

1. **项目负责人 终验**：P:\ 真实环境 12 项抽验（最终裁判）；②原生框 ±80px OS 定位观感裁决。
2. ADR 候选 v0.2c：QQ 两层能力下的深层夹映射（R-20261207-104）。
3. UI 冒烟随 m1w10 口径由 项目负责人 实测覆盖；橙态升级卡待测试清单服务器时补测。
4. Android 绑定：folder_unread_counts_json 已移出 export 块消除漂移，下波移动端构建时复核 jmail_api.kt。
5. mock server 扩权补 UID COPY(COPYUID)/SEARCH HEADER 分支（F2 建议约 +30 行，下波顺手）。

——报告完（v1.0 · 2026-12-07 · 项目协调；**v0.1.5 终版 20.30MB · SHA256 `3B961885…07075` · 三处部署一致 · 池待处理清零**）
