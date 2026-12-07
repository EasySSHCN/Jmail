---
title: Jmail 品牌双皮肤统一方案（LOGO 切图 + Jmail 字符撞色）
author: DSH
date: 2026-12-07
branch: main
id: l-0fe79933
scope: repo
status: active
alwaysFollow: true
src: agent
touches:
  - windows/src/src/styles.css
  - website/assets/style.css
  - DESIGN.md
  - windows/src/src/components/TopBar.tsx
  - website/index.html
---

## Decided
Jmail 品牌「LOGO 图标 + Jmail 字符」在双皮肤下的统一搭配方案（LB 2026-12-08 明令：项目有用到就必须按此执行，永久规范）：

**LOGO 图标（J 图形）**：浅色皮肤用 `logo-light.png`（透明红渐变 J，适配浅底）；暗色皮肤用 `logo-dark.png`（适配暗底）——双图随主题切换（ADR v0.2a Z12 双形态分工的延续）。

**「Jmail」字符（双字符撞色，对齐软件端 TopBar styles.css `.brand .bw-j/.bw-mail`）**：
- 浅色皮肤：「J」= `#ef5350`（红）+「mail」= 主题正文色（`var(--c-text)` / 官网 `var(--text)`）
- 暗色皮肤：「J」= `#ffffff`（白）+「mail」= `#ef5350`（红）

## 为何
LB 2026-12-08 指定为 Jmail 项目品牌统一方案，要求全项目任何出现「LOGO+Jmail 字符」的场景必须按此执行，杜绝各处颜色各自为政。

## 适用面（必须执行的既有与未来场景）
- 软件端 TopBar（windows/src/src/styles.css `.brand` 区块，原生已是本方案=参照基准）
- 官网页头 brand（website/ 全部 7 页 `>Jmail</a>` 已改 `bw-j/bw-mail` 双 span + style.css 尾部四规则含 `html.dark` 变体，commit 557c80b）
- 未来场景：admin.html、下载页卡片、移动端/鸿蒙应用内品牌区、README/文档品牌区、营销物料——一律按本方案双皮肤搭配。

## Watch out
- 官网暗色锚点是 `html.dark`（class 切换），软件端是 `[data-theme="dark"]`（attr 切换）——两套选择器写法不同勿混用。
- 官网 pro.html 是「调整中」占位页无页头 brand，不适用。
- LOGO 图与字符撞色是两个独立维度：图标切图（light/dark 双 png），字符切色（CSS 双皮肤）——缺一不可。
- i18n/文案变更不得覆盖 brand 双 span 结构（如 i18n.js 整节点重写文本时保留 bw-j/bw-mail 拆分）。
