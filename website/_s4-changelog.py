#!/usr/bin/env python3
# 0.8.11 S4 收尾：仅 changelog.html（download.html 已替换完成）
import io, sys

def sub1(text, old, new, label):
    n = text.count(old)
    if n == 0: print(f"[FAIL] {label}: 0 命中"); sys.exit(2)
    if n > 1: print(f"[FAIL] {label}: 命中 {n} 次"); sys.exit(2)
    return text.replace(old, new)

SHA_EXE = "597a8df8869f0789cc246f030979c1313754b0b8e6f88d1addf82dbaaac637b9"
SHA_A64 = "57ff669270abb636acb4d9a0c3491ffd2bb12cbb6803f0b48f75fed3bddcc257"
SHA_V7  = "7cc07816e0c18704be955339d003d6af38741bd2f0585f477f731f4772f36902"
SHA_HAP = "4defa3776980efdcd6da1400c0b086232af7513ee23434689a145e75fa931cc7"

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
t = sub1(t, "（v0.1.1 → v0.8.9 全量日志）", "（v0.1.1 → v0.8.11 全量日志）", "cl-title")
t = sub1(t, "v0.1.1 → v0.8.9 全部已发布版本", "v0.1.1 → v0.8.11 全部已发布版本", "cl-meta-desc")
t = sub1(t, "当前版本 v0.8.9 正式版", "当前版本 v0.8.11 正式版", "cl-current")
t = t.replace("v0.1.1 → v0.8.9 全量日志", "v0.1.1 → v0.8.11 全量日志")
t = sub1(t, '"name": "Jmail v0.8.9（Stable）"', '"name": "Jmail v0.8.11（Stable）"', "ld-name")
t = sub1(t, '"softwareVersion": "0.8.9"', '"softwareVersion": "0.8.11"', "ld-ver")
t = sub1(t, "📌 当前版本：v0.8.9 正式版（Stable，三端对齐）· 2026-12-14 发布 · Windows 20.1MB / Android 24.7MB（arm64）", "📌 当前版本：v0.8.11 正式版（Stable，三端对齐）· 2026-12-16 发布 · Windows 20.1MB / Android 24.8MB（arm64）", "cl-badge")
# cl-sub 已由全局 replace 覆盖
t = sub1(t, '<span class="cl-ver">v0.8.9</span>\n        <span class="cl-tag stable">正式版</span>\n        <span class="cl-tag latest">最新</span>', '<span class="cl-ver">v0.8.9</span>\n        <span class="cl-tag stable">正式版</span>', "cl-0.8.9-latest-tag")

io.open(p, "w", encoding="utf-8", newline="\n").write(t)
print("changelog.html OK")
print("S4-PAGES-RESULT=PASS")
