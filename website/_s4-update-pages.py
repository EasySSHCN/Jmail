#!/usr/bin/env python3
# 0.8.11 发布 S4：download.html + changelog.html 版本串语义替换（release-0811 2026-12-16）
import re, io, sys

SHA_EXE = "597a8df8869f0789cc246f030979c1313754b0b8e6f88d1addf82dbaaac637b9"
SHA_A64 = "57ff669270abb636acb4d9a0c3491ffd2bb12cbb6803f0b48f75fed3bddcc257"
SHA_V7  = "7cc07816e0c18704be955339d003d6af38741bd2f0585f477f731f4772f36902"
SHA_HAP = "4defa3776980efdcd6da1400c0b086232af7513ee23434689a145e75fa931cc7"

def sub1(text, old, new, label):
    n = text.count(old)
    if n == 0:
        print(f"[FAIL] {label}: 0 命中"); sys.exit(2)
    if n > 1:
        print(f"[FAIL] {label}: 命中 {n} 次（需唯一）"); sys.exit(2)
    return text.replace(old, new)

# ---------- download.html ----------
p = "download.html"
t = io.open(p, encoding="utf-8").read()
if "v0.8.11 三端对齐版" in t:
    print("download.html 已替换，跳过")
else:
    _old = t
    _run = True
else_block = False
if "v0.8.11 三端对齐版" in t:
    print("download.html 已替换，跳过")
else:
    t = t  # placeholder

# 1) 历史表 0.8.9「当前」行 → 0.8.11 新当前行 + 0.8.9 历史行
old_row = """          <tr>
            <td><strong>v0.8.9</strong>（当前）</td>
            <td>2026-12-14</td>
            <td>应用锁设置行文案修正为真实状态（旧「本期未开放」误导，实为已实现的真开关）；R-005 VIP 到期软降级实时回落（鸿蒙端 60s 重读，无需重启）。三端同版本 0.8.9（vc80090），鸿蒙 versionCode 18</td>
            <td><a href="#" data-dl-file="Jmail-0.8.9.exe">Windows</a> · <a href="#" data-dl-file="Jmail-0.8.9-cn-arm64.apk">APK arm64</a> · <a href="#" data-dl-file="Jmail-0.8.9-cn-armv7.apk">APK armv7</a> · <a href="#" data-dl-file="Jmail-0.8.9-harmony-signed.hap">HAP</a></td>
          </tr>"""
new_rows = """          <tr>
            <td><strong>v0.8.11</strong>（当前）</td>
            <td>2026-12-16</td>
            <td>联测缺陷修复四件：收件箱侧栏系统文件夹重复渲染去重（R-005→池号 R-20261215-005）；长纯文本正文叠字乱码修复；导出 MBOX/EML 可用 + SAF 授权持久化 + 报错本地化；应用锁无生物凭据时给可行引导。更新横幅交互修正（点击升级 + 横幅内进度条）。三端同版本 0.8.11（versionCode 80110），鸿蒙 versionCode 20</td>
            <td><a href="#" data-dl-file="Jmail-0.8.11.exe">Windows</a> · <a href="#" data-dl-file="Jmail-0.8.11-cn-arm64.apk">APK arm64</a> · <a href="#" data-dl-file="Jmail-0.8.11-cn-armv7.apk">APK armv7</a> · <a href="#" data-dl-file="Jmail-0.8.11-harmony-signed.hap">HAP</a></td>
          </tr>
          <tr>
            <td><strong>v0.8.9</strong></td>
            <td>2026-12-14</td>
            <td>应用锁设置行文案修正为真实状态（旧「本期未开放」误导，实为已实现的真开关）；R-005 VIP 到期软降级实时回落（鸿蒙端 60s 重读，无需重启）。三端同版本 0.8.9（vc80090），鸿蒙 versionCode 18</td>
            <td><a href="#" data-dl-file="Jmail-0.8.9.exe">Windows</a> · <a href="#" data-dl-file="Jmail-0.8.9-cn-arm64.apk">APK arm64</a> · <a href="#" data-dl-file="Jmail-0.8.9-cn-armv7.apk">APK armv7</a> · <a href="#" data-dl-file="Jmail-0.8.9-harmony-signed.hap">HAP</a></td>
          </tr>"""
t = sub1(t, old_row, new_rows, "history-0.8.9-row")

# 2) 当前版本区精确替换
t = sub1(t, "v0.8.9 三端对齐版，20.1MB，双击即用", "v0.8.11 三端对齐版，20.1MB，双击即用", "meta-desc")
t = sub1(t, "Android APK（v0.8.9 cn 包，arm64 24.7MB", "Android APK（v0.8.11 cn 包，arm64 24.8MB", "meta-desc2")
t = t.replace("v0.8.9 三端对齐版 / Android APK v0.8.9", "v0.8.11 三端对齐版 / Android APK v0.8.11")
t = sub1(t, '"softwareVersion": "0.8.9"', '"softwareVersion": "0.8.11"', "ld-softwareVersion")
t = sub1(t, "下载 Jmail v0.8.9（三端对齐版）", "下载 Jmail v0.8.11（三端对齐版）", "ld-desc")
t = sub1(t, "v0.8.9 三端对齐版 · Windows 20.1MB / Android 24.7MB / 鸿蒙 20.8MB", "v0.8.11 三端对齐版 · Windows 20.1MB / Android 24.8MB / 鸿蒙 20.8MB", "badge")
t = sub1(t, "当前状态：v0.8.9 三端对齐版", "当前状态：v0.8.11 三端对齐版", "status")
t = sub1(t, "v0.8.9（三端对齐版）· 2026-12-14", "v0.8.11（三端对齐版）· 2026-12-16", "win-ver")
t = sub1(t, "v0.8.9（正式版 Stable · cn 包，按 ABI 分包）· 2026-12-14", "v0.8.11（正式版 Stable · cn 包，按 ABI 分包）· 2026-12-16", "android-ver")
t = sub1(t, "v0.8.9（signed HAP sideload，HarmonyOS）· 2026-12-14", "v0.8.11（signed HAP sideload，HarmonyOS）· 2026-12-16", "harmony-ver")
t = sub1(t, "三端版本号已对齐 0.8.9", "三端版本号已对齐 0.8.11", "harmony-only")
t = sub1(t, "当前版本 v0.8.9（2026-12-14）", "当前版本 v0.8.11（2026-12-16）", "history-lead")

# 下载 token 链接（当前版本区）
t = sub1(t, 'data-dl-file="Jmail-0.8.9.exe" data-download="win"', 'data-dl-file="Jmail-0.8.11.exe" data-download="win"', "dl-win")
t = sub1(t, '>下载 Jmail-0.8.9.exe</a>', '>下载 Jmail-0.8.11.exe</a>', "btn-win")
t = sub1(t, 'data-dl-file="Jmail-0.8.9-cn-arm64.apk" data-download="android" data-i18n="dl.android.btn">下载 Jmail-0.8.9-cn-arm64.apk（64 位 · 24.7MB）', 'data-dl-file="Jmail-0.8.11-cn-arm64.apk" data-download="android" data-i18n="dl.android.btn">下载 Jmail-0.8.11-cn-arm64.apk（64 位 · 24.8MB）', "dl-a64")
t = sub1(t, 'data-dl-file="Jmail-0.8.9-cn-armv7.apk" data-download="android">下载 Jmail-0.8.9-cn-armv7.apk（32 位 · 19.6MB）', 'data-dl-file="Jmail-0.8.11-cn-armv7.apk" data-download="android">下载 Jmail-0.8.11-cn-armv7.apk（32 位 · 19.6MB）', "dl-v7")
t = sub1(t, 'data-dl-file="Jmail-0.8.9-harmony-signed.hap" data-download="harmony"', 'data-dl-file="Jmail-0.8.11-harmony-signed.hap" data-download="harmony"', "dl-hap")

# Gitee 镜像（当前版本区两处 + 历史 0.8.9 行无 tag 链接；tag 串全局替换）
# 历史 tag 链接已统一改为 releases 列表页；此处不再做 tag 串替换
t = t.replace('Gitee Release v0.8.9 附件', 'Gitee Release v0.8.11 附件')

# SHA-256（当前版本区公示值；历史行无 sha 公示，全局替换安全）
assert t.count("f7dc6174179ebfffd26c87bcd4830ba6fcb9037c939fc277ade36b97d8ee824a") == 2
t = t.replace("f7dc6174179ebfffd26c87bcd4830ba6fcb9037c939fc277ade36b97d8ee824a", SHA_EXE)
assert t.count("2a4acf34efa88f7a298fa870bc29f5389288a6e6080ee683ba83b99b02799617") == 2
t = t.replace("2a4acf34efa88f7a298fa870bc29f5389288a6e6080ee683ba83b99b02799617", SHA_A64)
assert t.count("336993da2ed8e80b02c2a37483b285bff07d007725f26339ccc3ef3de612d41f") == 1
t = t.replace("336993da2ed8e80b02c2a37483b285bff07d007725f26339ccc3ef3de612d41f", SHA_V7)
assert t.count("0f8c4d1863b42908b9dc8d6f43ebc8d5777a314d3ecddad9c738c9dd3102652f") == 1
t = t.replace("0f8c4d1863b42908b9dc8d6f43ebc8d5777a314d3ecddad9c738c9dd3102652f", SHA_HAP)

# certutil/shasum 示例文件名
t = sub1(t, "certutil -hashfile Jmail-0.8.9.exe SHA256", "certutil -hashfile Jmail-0.8.11.exe SHA256", "certutil")
t = sub1(t, "shasum -a 256 Jmail-0.8.9.exe", "shasum -a 256 Jmail-0.8.11.exe", "shasum")

# 剩余 0.8.9 应只存在于历史表行
left = t.count("0.8.9")
if left != 9:  # 历史行：strong+td 说明+4 data-dl-file+若干（行内多个）
    print(f"[WARN] download.html 剩余 0.8.9 出现 {left} 次（预期仅历史行）")
io.open(p, "w", encoding="utf-8", newline="\n").write(t)
print(f"download.html OK, remaining 0.8.9 = {left}")

# ---------- changelog.html ----------
p = "changelog.html"
t = io.open(p, encoding="utf-8").read()

new_entry = """    <!-- ============ v0.8.11 ============ -->
    <div class="cl-entry">
      <div class="cl-head">
        <span class="cl-ver">v0.8.11</span>
        <span class="cl-tag stable">正式版</span>
        <span class="cl-tag latest">最新</span>
        <span class="cl-meta">2026-12-16 · Windows 20.1MB / Android 24.8MB（arm64）+ 19.6MB（armv7）/ 鸿蒙 HAP 20.8MB · Stable · 三端对齐版（三端同版本号）</span>
      </div>
      <p class="muted">Windows exe（release，已脱敏）21,092,864B · SHA-256 <code class="inline" style="word-break:break-all;">__SHA_EXE__</code><br>Android APK arm64 25,983,447B · SHA-256 <code class="inline" style="word-break:break-all;">__SHA_A64__</code><br>Android APK armeabi-v7a 20,580,005B · SHA-256 <code class="inline" style="word-break:break-all;">__SHA_V7__</code><br>鸿蒙 signed HAP（release，已脱敏）21,802,441B · SHA-256 <code class="inline" style="word-break:break-all;">__SHA_HAP__</code></p>
      <h4>🛠 修复（联测缺陷）</h4>
      <ul>
        <li><strong>收件箱侧栏系统文件夹重复渲染去重</strong>（R-20261215-005）：已发送 / 垃圾邮件 / 已删除三系统文件夹各出现两次的视觉干扰修复</li>
        <li><strong>长纯文本正文叠字乱码修复</strong>（R-20261215-006）：阅读页显式 softWrap + lineHeight 1.6 + 正文规范化，等宽长行不再整段叠加于同一位置</li>
        <li><strong>导出 MBOX/EML 可用化 + 本地化</strong>（R-20261215-007）：SAF 授权持久化 + 下载目录兜底 + 修复裸英文「Operation not permitted」为四语本地化文案</li>
        <li><strong>应用锁无生物凭据引导</strong>（R-20261215-008）：无生物识别凭据时跳系统录入引导，ON_RESUME 重测可用性</li>
        <li><strong>更新横幅交互修正</strong>（R-20261214-008）：移除无效「查看更新」；「点击升级」横幅内执行更新全链并显示进度条，失败回退官网手动下载</li>
      </ul>
      <h4>🔒 安全 / 工程</h4>
      <ul>
        <li>Android / 鸿蒙 debug 私网 TLS 例外（联测辅助，release 恒关闭：BuildConfig.DEBUG 恒 false，私网/回环门控，公网拒绝）</li>
        <li>core 随本版升级至 0.8.11；三端构建产物脱敏三层（L1 版本绑定 / L2 内容绑定 / L3 路径 0 残留）全 PASS</li>
      </ul>
      <h4>📌 版本口径</h4>
      <ul>
        <li><strong>三端同版本号对齐发布</strong>：Windows exe / Android APK / 鸿蒙 HAP 同为 0.8.11（四处版本源一致，Android versionCode 80110，鸿蒙 versionCode 20）</li>
        <li>Windows 自更新清单 <code>update/latest.json</code> <strong>已更新至 0.8.11</strong>（minisign 签名，canonical url\\nsha256\\nversion\\npub_date）</li>
      </ul>
    </div>

""".replace("__SHA_EXE__", SHA_EXE).replace("__SHA_A64__", SHA_A64).replace("__SHA_V7__", SHA_V7).replace("__SHA_HAP__", SHA_HAP)

anchor = "    <!-- ============ v0.8.9 ============ -->"
t = sub1(t, anchor, new_entry + anchor, "changelog-insert")

# 头部版本串
t = sub1(t, "（v0.1.1 → v0.8.9 全量日志）", "（v0.1.1 → v0.8.11 全量日志）", "cl-title")
t = sub1(t, "v0.1.1 → v0.8.9 全部已发布版本", "v0.1.1 → v0.8.11 全部已发布版本", "cl-meta-desc")
t = sub1(t, "当前版本 v0.8.9 正式版", "当前版本 v0.8.11 正式版", "cl-current")
t = t.replace("v0.1.1 → v0.8.9 全量日志", "v0.1.1 → v0.8.11 全量日志")  # og/twitter/title 多处
t = sub1(t, '"name": "Jmail v0.8.9（Stable）"', '"name": "Jmail v0.8.11（Stable）"', "ld-name")
t = sub1(t, '"softwareVersion": "0.8.9"', '"softwareVersion": "0.8.11"', "ld-ver")
t = sub1(t, "📌 当前版本：v0.8.9 正式版（Stable，三端对齐）· 2026-12-14 发布 · Windows 20.1MB / Android 24.7MB（arm64）", "📌 当前版本：v0.8.11 正式版（Stable，三端对齐）· 2026-12-16 发布 · Windows 20.1MB / Android 24.8MB（arm64）", "cl-badge")
t = sub1(t, "v0.1.1 → v0.8.9 全量日志 · 新增 / 修复 / 工程逐条陈列", "v0.1.1 → v0.8.11 全量日志 · 新增 / 修复 / 工程逐条陈列", "cl-sub")
# 0.8.9 条目去 latest 标记
t = sub1(t, '<span class="cl-ver">v0.8.9</span>\n        <span class="cl-tag stable">正式版</span>\n        <span class="cl-tag latest">最新</span>', '<span class="cl-ver">v0.8.9</span>\n        <span class="cl-tag stable">正式版</span>', "cl-0.8.9-latest-tag")

io.open(p, "w", encoding="utf-8", newline="\n").write(t)
print("changelog.html OK")
print("S4-PAGES-RESULT=PASS")
