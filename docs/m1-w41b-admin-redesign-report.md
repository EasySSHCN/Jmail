# M1-W41b · jmail.cn admin.html 红皮品牌版重写与部署报告

> 版本 v1.0 · 2026-12-08 · 执行 项目协调（单文件改版专项）
> 指令：把 jmail.cn admin.html 按 EasySSH site-server/site/admin.html 的结构样式功能菜单重写为红皮品牌版并部署。
> 改动域：`website/admin.html` 单文件全量重写（13445B → 58898B）；其余 16 页与 API 零改动。

## 1. 交付结论

| 项 | 结果 |
|---|---|
| 结构对齐 | site-header（品牌区 logo 双形态 + bw-j/bw-mail 双 span）→ `#login-box` 登录卡（验证码行内 + 忘记密码）→ `#admin-box`（fb-toolbar + admin-tabs + tab-panel）→ site-footer（友链 + 版权行），与 EasySSH admin.html 同构 |
| 功能菜单 | admin-tabs 双页签：📊 反馈概览（4 统计卡 + 类型/版本分布 bar + 留置率 + 近 7 天趋势列图 + 最近 8 条动态，纯前端聚合零新 API）/ 💬 使用反馈（筛选按钮组、全选+批量删除、客户端分页（页码/每页条数/跳页记忆）、条目级 回复/编辑/公开/删除、新增反馈表单） |
| API 接通 | admin.php 全部 13 个 action：login/list/add/edit/delete/reply/setpublic/changepwd/profile/setemail_request/setemail_confirm/forgot_request/forgot_reset（旧版仅接 6 个） |
| 红皮品牌 | 动作色一律 `--brand-red`/`--brand-red-deep`（LOGO 定稿派生 tokens）；浅色红底白字、暗色红底深字（对齐官网 `.btn-primary` dark 规则）；站点统一 `assets/style.css` 变量体系 + `html.dark` 双皮肤；弹窗/徽章/分页器全套红皮化 |
| 红线 8 | 页头与登录卡品牌区均 `bw-j`/`bw-mail` 双 span；暗色「J」白/「mail」红经截图实证与 DESIGN.md §4 一致 |
| 部署 | <DEPLOY_KEY_NAME> 密钥 SSH → <DEPLOY_USER>@<DEPLOY_HOST>，四步（备份 bak-202612082120 → /tmp 原子 mv → chown www:www + 644 → 校验） |

## 2. 验证台账（verify-change 全通过）

- **UI 层 40/40 PASS**（mock fetch 注入副本 + 同文档断言，Playwright 真实 Chromium 131）：登录页渲染/品牌区/双 tab/验证码预取/错密拒绝/登录/欢迎名/页脚版本/tab 切换+记忆/新增/徽章/总数/概览 7 项聚合/回复/公开/编辑/筛选三态/全选批量删/分页器/改密弹窗+自动登出/新密码重登/邮箱弹窗+当前绑定+错误文案/退出/找回弹窗+统一响应/暗色类切换。
- **API 层 19/19 PASS**（pwsh 直打 PHP 内置服务器真实端点）：未授权 401/坏验证码拒/登录/add×2/list+字段/非法类型兜底「其他」/reply/setpublic/edit/delete/profile/setemail 错误链（本地无 SMTP）/forgot 统一响应/changepwd/旧 token 吊销/新密码登录/改回/闭环。
- **视觉双皮肤截图**：浅色（红顶条登录卡+红按钮+红胶囊横幅）/暗色（深底+暗色品牌撞色）均达标。
- **部署校验**：远端 sha256 `e8f0b09f…7922d9` = 本地 = 线上（200，58898B）；`api/feedback/admin.php` 401 存活。

## 3. simplify-review 三视角评审（GLM-5.4 ×3 并行）

rev-reuse / rev-quality / rev-perf 共 27 条发现，裁决：**修复 17 处**（post 网络兜底、loadProfile 登出分支、批删 aborted 短路、loadList(keepMsg) 保留动作提示、sel 幽灵项修剪、pageSize 收敛 200、同步提示按成功、bindCd 死代码、distRows total 参数与 contactRows 硬编码回写重构、captcha-img 150×46+contain 防裁切、msg 三同构 makeMsg 工厂化+弹窗 13 处两行式收编、pad2 顶层化、FB_TYPES 唯一权威渲染双 select、自动刷新仅成功提示、emoji 码点截断、grid 列定义 CSS 类化去 !important、注释色值口径修正）；**保留 2 类**（服务端消息嗅探 isAuthErr/频控正则——服务端消息格式为 W36 既定协议，前端单侧无法改协议；三倒计时合并——回归风险大于收益，缺口已补）。修复后回归 **40/40 零回归**。

## 4. E2E 基建沉淀（本会话配方）

- mock-fetch 注入：临时副本 `?e2emock=1` 拦截 fetch 返回状态机 JSON，生产文件零污染；`?e2eassert=1` 同文档断言块跑全链并 POST log.php 落盘。
- 真实 API E2E 用 PS 5.1 直打：**中文 body 必须 UTF-8 字节**（`[Text.Encoding]::UTF8.GetBytes`），凭据文件 keys.php 测试版本地生成；验证码明文经 helper 读 `captcha-store.json`；登录失败 5 次锁 15 分钟（`login-fail.json` 清除即重置）。
- 注入器已存档 `inject-e2e.js`（标签配平自检 5/5）。

## 5. 回滚

远端 `admin.html.bak-202612082120`（旧版 13445B）一条 `mv` 即回滚；改版为纯前端静态文件，不涉 API/数据。
