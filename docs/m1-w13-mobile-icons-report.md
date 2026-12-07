# M1-W13 移动端图标工程化报告（m1-w13-mobile-icons-report）

> 版本 v1.0 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w13-mobile-icons）· 权威服从：AGENTS.md、R-20261204-029 任务书、docs/m1-w9-report.md（占位现状与板式语义在案）
> 结论：**W9 移动端图标占位全部升级为真实 LOGO1 资产——Android 五密度 ic_launcher + 可选 round 变体 ×10、鸿蒙 app_icon(216) + entry icon(96) ×2、官网 favicon 族 ×4 新增，共 16 文件落位；像素尺寸/PNG 格式/板式三重校验 16/16 全 PASS；四端引用路径核对全过**。纯资源改动，回归 N/A。

---

## 1. 尺寸清单表（全部落位文件）

> 源语义（W9 报告 §3/v1.2 在案）：canonical **LOGO1 = 红板白 J = logo-z12-inv.svg 渲染产物**——本报告移动端 12 个应用图标直接以该 SVG 矢量源经 resvg 渲染（与 LOGO1.png 同源等价，矢量缩放零损失，避免 PNG 重采样模糊）；官网 favicon 族 4 个与现有 favicon.png **同板白板红 J（logo-z12.svg）**，保持 W9 已确认的官网视觉族。

### 1.1 Android（android/app/src/main/res/）

| 路径 | 尺寸 | 源 | 板式判定（红%/白%） |
|---|---|---|---|
| mipmap-mdpi/ic_launcher.png | 48×48 | logo-z12-inv.svg | 54.1/11.8 ✅ |
| mipmap-hdpi/ic_launcher.png | 72×72 | logo-z12-inv.svg | 54.5/11.6 ✅ |
| mipmap-xhdpi/ic_launcher.png | 96×96 | logo-z12-inv.svg | 53.3/11.8 ✅ |
| mipmap-xxhdpi/ic_launcher.png | 144×144 | logo-z12-inv.svg | 53.0/12.1 ✅ |
| mipmap-xxxhdpi/ic_launcher.png | 192×192 | logo-z12-inv.svg | 52.7/12.3 ✅ |
| mipmap-{五密度}/ic_launcher_round.png | 48/72/96/144/192 | logo-z12-inv.svg + 圆形 clipPath（cx256 r256） | 51.1~52.5 红 ✅ |

- 五密度 ic_launcher 为**覆盖**（W9 占位→真实资产）；round 变体为**新增**（任务书可选项，静态圆裁剪版，为 M2 自适应图标铺路）。
- **Manifest 未引用 roundIcon**（W9 只引 `@mipmap/ic_launcher`；AndroidManifest.xml 在本任务文件域外，未改动）——round 为备用资产，M2 自适应图标工程化时启用。

### 1.2 鸿蒙（harmony/）

| 路径 | 尺寸 | 源 | 板式判定 |
|---|---|---|---|
| AppScope/resources/base/media/app_icon.png | 216×216（hvigor 常见要求，与 W9 占位同尺寸） | logo-z12-inv.svg | 红 53.2 ✅ |
| entry/src/main/resources/base/media/icon.png | 96×96（与占位同尺寸，module.json5 icon/startWindowIcon 同引） | logo-z12-inv.svg | 红 53.3 ✅ |

### 1.3 官网（website/）

| 路径 | 尺寸 | 源 | 板式判定 |
|---|---|---|---|
| favicon-16.png（新增） | 16×16 | logo-z12.svg（白板红 J） | 白 66.4 ✅ |
| favicon-32.png（新增） | 32×32 | logo-z12.svg | 白 59.0 ✅ |
| favicon-48.png（新增） | 48×48 | logo-z12.svg | 白 57.8 ✅ |
| apple-touch-icon.png（新增） | 180×180 | logo-z12.svg | 白 53.9 ✅ |
| favicon.png（**保留不动**） | 32×32 | W9 原件（YG/lead 确认官网现状） | — |
| favicon-light.png（**保留不动**） | 32×32 | W9 原件 | — |

## 2. 引用核对（四端全过）

| 引用点 | 引用值 | 目标文件 | 结果 |
|---|---|---|---|
| android/app/src/main/AndroidManifest.xml | `android:icon="@mipmap/ic_launcher"` | 五密度 ic_launcher.png ×5 | ✅ 全存在 |
| harmony/AppScope/app.json5 | `"icon": "$media:app_icon"` | AppScope/resources/base/media/app_icon.png | ✅ 存在 |
| harmony/entry/src/main/module.json5 | `"icon"` + `"startWindowIcon"` = `$media:icon` | entry/src/main/resources/base/media/icon.png | ✅ 存在 |
| website/index.html `<head>` | favicon-16/32/48 + favicon.png 兜底 + apple-touch-icon 180 | website/ 下 5 文件 | ✅ 全存在（引用链已补全，5 行 link） |

## 3. 校验方法与结果

1. **像素尺寸 + 格式**：Pillow 全清单校验（verify-icons.py，存档 design/logo/.tools/）——16/16 尺寸精确匹配 + PNG 格式 + RGBA，`ALL PASS`。
2. **板式像素判定**（W9 同口径：R>150 且 R>G×1.7 且 R>B×1.7 计红；白=三通道>220）：移动端 12 文件红板主导（红 51.1%~54.5% > 白）、favicon 族 4 文件白板主导（白 53.9%~66.4% > 红）——两族板式各归其位。
3. **视觉抽验**：read_image 抽查 ic_launcher_round(192) 与 favicon-48——红板白 J 圆形裁剪 / 白板红 J hairline 形态正确。
4. **写入核验**（W9 坑 5 教训沿用）：拷贝后逐一核对产物字节数与时间戳（16 文件 19:59 全新），零静默未写入。
5. **渲染工具**：复用 design/logo/.tools/render.js 的 resvg 工具链（@resvg/resvg-js 2.6.2），新增临时脚本 render-multi.js（同目录）+ 产物暂存 out-icons/ 再拷入目标——任务书授权位。

## 4. 遗留（如实标注）

1. **Android 自适应图标前景层**：现为静态 PNG 阶段（任务书口径：骨架阶段静态 png 即可）；adaptive icon（foreground/background layer + XML）留待 M2 工程化，届时 round 变体与 Manifest roundIcon 引用一并接入。
2. **iOS**：未在路线图（apple-touch-icon.png 已按任务书为官网补齐，供 iOS Safari 收藏/添加主屏场景使用）。
3. **website 六个次级页面**（404/docs/download/feedback/privacy/pro）head 仍只有原 favicon.png 单引用——本任务文件域限定 index.html 补全；次级页面引用补全为同构小改，待 lead 裁决是否扩散（favicon.png 兜底语义下浏览器行为正常）。
4. **favicon 族板式说明**：任务书源资产段指定 LOGO1（红板）为"主图标源"（移动端语义）；官网 favicon 族按 W9 在案口径（§3 #3「官网/favicon = 白板红 J，YG/lead 确认保持现状」+ ADR v0.1z 建议「官网/favicon/页头 = 白板红 J」）与现有 favicon.png 同板渲染，避免站内两种板混用。若 YG 裁决 apple-touch-icon（iOS 主屏=应用图标语义）应改红板 LOGO1，为单文件单点替换。

## 5. 遵循声明

- **文件域独占**：android/app/src/main/res/（mipmap）、harmony/AppScope/resources/ + harmony/entry/src/main/resources/、website/favicon 族 + apple-touch-icon + index.html head、docs/m1-w13-mobile-icons-report.md；design/logo/.tools/ 仅任务书授权的临时渲染脚本与产物（render-multi.js / verify-icons.py / out-icons/）。**禁触清单（core/、windows/、website/ 其他文件、scripts/、reqpool/、.github/、design/ 其他、docs/ 其他）零写入**。
- 禁 git commit/push：全部改动停留工作区。
- 纯资源改动：零代码、零选型、零 tokens 变更；回归 N/A（构建产物不受影响，Manifest/app.json5/module.json5 引用值未变）。
- 占位符纪律 N/A（纯资产，零凭据）。

——报告完（v1.0 · 2026-12-04 · m1w13-mobile-icons）
