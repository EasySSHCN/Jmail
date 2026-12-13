# Jmail v0.8.1 → v0.8.2 发布 Runbook（只读勘察产出 · 可直接照抄执行）

> 产出：release-runbook 子代理 · 2026-12-12T14:12+08:00 · 勘察方式=只读（git 只读、文件只读、HTTP 只读 GET）
> 未执行任何构建 / 部署 / ssh / push / 文件修改（本报告除外）。`reqpool/` 未读取内容，全文不引用任何条目正文。
> 规范依据：`AGENTS.md` 红线 5/7（版本唯一来源、PS5.1 BOM）、`docs/08-engineering-release.md` §7.3 七步 / §8 五条、`docs/09-website-ops.md` §3.1 / §4.1 / §8.2。
> **执行前请先读 §0 基线**：本次勘察发现 6 处「照抄旧脚本会翻车」的实测冲突（§12 R-1~R-6），runbook 已按实测事实改写，**不要直接跑 `push-release.ps1` 或 `publish-v080-finalize.ps1` 了事**。

---

## 0. 现状实测基线（2026-12-12 14:02–14:12 实测，可直接采用的判据）

### 0.1 版本与 git 状态

| 项 | 实测值 | 命令 |
|---|---|---|
| 四处版本 | **0.8.2**（已 bump，未提交） | `verify-version-sync.ps1` → `[PASS] 四处版本一致：0.8.2` |
| tauri.conf.json | `"version": "0.8.2"` | 版本唯一来源（AGENTS 红线 5） |
| core/Cargo.toml | `version = "0.8.2"`（[workspace.package]） | 同上 |
| android build.gradle.kts | `versionCode = 80020` / `versionName = "0.8.2"` | 同上 |
| harmony AppScope/app.json5 | `versionCode: 11` / `versionName: "0.8.2"` | 同上 |
| 工作树脏文件 | 仅上述 4 个（`git status --porcelain` 计数 = 4） | 干净，无其它夹带 |
| tags | `v0.8.1` 已存在（annotated）；无 `v0.8.2` | `git tag --list 'v*'` |
| 远端 | `origin`=github.com/EasySSHCN/Jmail，`gitee`=gitee.com/easyssh/Jmail | `git remote -v` |

### 0.2 产物状态（**关键：0.8.2 产物尚不存在**）

| 产物 | 现状 |
|---|---|
| `releases/v0.8.2/` | **不存在**（`releases/` 最新目录 = v0.8.1，12 文件） |
| `dist\windows\Jmail.exe` | 20,878,848 B · mtime 2026-12-12 04:04:32 → **字节数与 v0.8.1 exe 完全一致**，是 0.8.1 的脱敏副本，**不是 0.8.2 构建物** |
| `windows\src-tauri\target\release\Jmail.exe` | 同上 20,878,848 B · 04:04:30 |
| Android release APK | 仅 v0.8.1 时刻产物（`releases/v0.8.1/*.apk` 25,722,102 / 20,367,812 B） |
| 鸿蒙 HAP | 仅 v0.8.1（23,938,573 B） |
| `website/downloads/` | **只有 0.8.0 的 4 个包 + SHA256SUMS**；但 `SHA256SUMS` 内容已写成 **0.8.1 的 4 条哈希** → **SUMS 与目录不一致（指向不存在的文件）** |

### 0.3 官网现状

| 项 | 本地镜像 | 线上（实测） |
|---|---|---|
| `update/latest.json` | version=**0.8.1**，sha=`f25339b4…4626`，url=`/downloads/Jmail-0.8.1.exe`，`$comment` 仍写「v0.8.0 实值」（陈旧） | version=**0.8.0**，sha=`a673698e…c477`，url=`/downloads/Jmail-0.8.0.exe`，`Last-Modified: Fri, 11 Dec 2026 08:51:27 GMT`，`Content-Length: 673`，**响应头无 Cache-Control** |
| `downloads/Jmail-0.8.1.exe` | 无 | **HTTP 404** |
| `downloads/Jmail-0.8.0.exe` | 有 | HTTP 200 |
| `downloads/SHA256SUMS` | 4 行（0.8.1 哈希） | 4 行（0.8.0 哈希） |
| `changelog.html` | 40343 B，含 0.8.1 命中 1 处（游离 section）、0.8.0 命中 14 | 30807 B，**0.8.1 命中 0**、0.8.0 命中 14 |
| `download.html` | 19449 B，0.8.0 命中 31、0.8.1 命中 15 | 15429 B，0.8.0 命中 31、**0.8.1 命中 0** |

### 0.4 Release 状态

| 仓 | 实测 |
|---|---|
| GitHub | `v0.8.1` Release `id=478896506`，**assets=7**，published `2026-12-11T22:06:41Z`；资产名 = `app-cn-arm64-v8a-release.apk`(5,500,075B) / `app-cn-armeabi-v7a-release.apk`(5,454,199B) / `app-global-arm64-v8a-release.apk` / `app-global-armeabi-v7a-release.apk` / `Jmail.exe`(**22,224,896B**) / `latest.json`(582B) / `SHA256SUMS`(80B) |
| Gitee | **无 v0.8.1 Release**；最新 `v0.8.0` `id=1437813`，资产命名规范 = `Jmail-0.8.0.exe` / `-cn-arm64.apk` / `-cn-armv7.apk` / `-harmony-signed.hap` / `SHA256SUMS.txt`（+ 源码 zip/tar.gz 自动） |

> ⚠️ GitHub v0.8.1 的 exe 22,224,896B ≠ 归档 20,878,848B，APK 5.5MB ≠ release 25.7MB —— **GitHub 附件与 `releases/v0.8.1/SHA256SUMS.txt` 不是同一批产物**。0.8.2 必须按 §2 规范名重传，不得沿用该批（见 §12 R-7）。

### 0.5 凭据 / 工具探测结论（只探测，未推送）

| 项 | 结论 |
|---|---|
| `gh` CLI | **未安装**（`Get-Command gh` 空）→ GitHub Release 只能走 REST API + token |
| `git` | `C:\Program Files\Git\cmd\git.exe` ✅ |
| `ssh` / `scp` | `C:\windows\system32\openssh\ssh.exe` / `scp.exe` ✅ |
| `curl.exe` | `C:\windows\system32\curl.exe` ✅ |
| `minisign` | **未安装** → `latest.json.signature` 只能置空（**绝不伪造**，docs/04 §6.2 / D-20） |
| fleet 密钥 | `P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa` **存在**（2602 B，另有 `.pub` 568 B） |
| `GH_TOKEN` / `GITHUB_TOKEN` | **未设置** |
| `GITEE_TOKEN` / `GITEE_ACCESS_TOKEN` | **未设置** |
| `MINISIGN_SECRET_KEY` / `MINISIGN_PASSWORD` | 未设置 |
| `JMAIL_FTP_HOST/USER/PASS` | 未设置 → `push-website.ps1` 会静默进 DryRun（不报错，**容易误判「已部署」**） |
| `SMTP_*` / `NOTIFY_TO` | 未设置 → `notify-email.ps1` 打印「跳过」并 `exit 0`（不阻断主链） |
| 网络 | `api.github.com` 200 / `uploads.github.com` 302 / `objects.githubusercontent.com` 404(根路径) / `gitee.com` 200 / `api.gitee.com` 302 / `jmail.cn` 200；**`github.com` 一次 12.3s 超时（status=000），Release 附件下载 `size_download=0`** → GitHub 443 抖动确实存在 |

---

## 1. 阶段 A · 产物就绪（缺一不发）

### A-1 版本身份门禁

```powershell
cd B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-version-sync.ps1
# 判据：末行 [PASS] 四处版本一致：0.8.2 ；否则停手先同步
```

### A-2 构建三端（0.8.2 必须重打，0.8.1 的 exe/hap/apk 一律不得复用）

```powershell
# ① Windows（含前端 dist 断言；产出 dist\windows\Jmail.exe + dist\windows\SHA256SUMS）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-windows.ps1
# ② 产物层脱敏（发布口径必须用脱敏后 exe，见 releases/v0.8.1/BUILD-MANIFEST.json "desensitizeNote"）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\desensitize-exe.ps1 -ExePath dist\windows\Jmail.exe
# ③ Android（cn 单 flavor 出包；per-ABI split）
cd android; .\gradlew.bat :app:clean :app:assembleCnRelease; cd ..
# ④ 鸿蒙（so 走 R-036 配方：thin LTO + 8.3 短路径 + 预编译 OpenSSL）
cd harmony; hvigorw assembleHap --mode module -p product=default; cd ..
```

### A-3 功能矩阵门禁（`push-release.ps1` 也会强制跑，先单独跑便于定位）

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-mobile-matrix.ps1 -Scope all -Strict
# 退出码：0 全 PASS / 1 有 FAIL（停发）/ 2 有 SKIP 且 -Strict（未验证=不通过，停发）
```

### A-4 产物定位与哈希（把结果记进 BUILD-MANIFEST）

```powershell
Get-ChildItem dist\windows\Jmail.exe,
  android\app\build\outputs\apk\cn\release\app-cn-arm64-v8a-release.apk,
  android\app\build\outputs\apk\cn\release\app-cn-armeabi-v7a-release.apk,
  harmony\entry\build\default\outputs\default\entry-default-signed.hap |
  ForEach-Object { "{0}`t{1}`t{2}`t{3}" -f $_.Name,$_.Length,$_.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'),(Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
# 附加断言（同源三件）：APK 内 lib/<abi>/libjmail_api.so ≡ jniLibs/<abi>/ 逐字节；
#   HAP 内 libs/arm64-v8a/libjmail_core_ohos.so ≡ stripped_native_libs/；
#   x86_64 APK 若出现（clean+assemble 同跑时）**不得归档**。
```

> 复用 `scripts\publish-v080-finalize.ps1 -ApkArm64 … -ApkArmv7 … -Exe … -Hap … -Version 0.8.2 -SkipDeploy` 可自动做 so 符号校验 + 同源校验 + 归档 + 写 SUMS/latest.json，**但它有 3 个已知偏差**（§12 R-2/R-3/R-4），跑完必须按 §3/§4 复核再发布。

---

## 2. 阶段 B · 归档目录（对照 v0.8.1 实际结构）

```
Jmail/releases/v0.8.2/
├─ Jmail-0.8.2.exe                       # 脱敏后 exe（发布与线上校验一律用此文件哈希）
├─ Jmail-0.8.2-cn-arm64.apk              # 由 app-cn-arm64-v8a-release.apk 改名
├─ Jmail-0.8.2-cn-armv7.apk              # 由 app-cn-armeabi-v7a-release.apk 改名
├─ Jmail-0.8.2-harmony-signed.hap
├─ SHA256SUMS.txt                        # UTF-8 无 BOM、**LF**、4 行、"<sha256>  <name>"
├─ BUILD-MANIFEST.json                   # 三端完整 hash + strip 同源证据（照 v0.8.1 结构）
├─ RELEASE-NOTES.md                      # Release 正文（GitHub/Gitee 描述文件）
├─ RELEASE-CHECKLIST.md                  # 照 v0.8.1 的 0~7 节结构
├─ DELIVERY.md                           # 交付清单 + 阻塞项
└─ （按 v0.8.1 惯例可选）CONFORMANCE-MATRIX.md · COMPLIANCE-CHECK.md · SELF-REVIEW-R*.md · THIRD-PARTY-REVIEW.md
```

- 命名对照：`releases/v0.8.1/` 12 文件、`v0.8.0/` 11 文件；包体命名两版一致（`Jmail-<ver>[-cn-arm64|-cn-armv7|-harmony-signed].<ext>`）。
- `SHA256SUMS.txt` 行序：v0.8.1 = exe → arm64 → armv7 → hap（采用此序，勿用 v0.8.0 的字典序）。
- **不要**把 `reqpool/`、`.so`、`graft/` 任何内容放进归档或提交（AGENTS 红线 3 + `.gitignore`）。

---

## 3. 阶段 C · `website/update/latest.json`（全字段新值 + 纪律）

### C-1 目标内容（0.8.2 实值模板）

```json
{
  "$comment": "v0.8.2 实值（2026-12-12 发布）：version/pub_date/notes/url/sha256 均为真实值；sha256 小写 hex；signature 由 CI minisign 签名（本地置空）。契约见 docs/09 §4.1 与 docs/04 §6.1。",
  "version": "0.8.2",
  "pub_date": "2026-12-12",
  "notes": "v0.8.2：<逐条填本版交付摘要；不得写未取证项为「已通过」>",
  "min_version": "0.1.0",
  "url": "https://jmail.cn/downloads/Jmail-0.8.2.exe",
  "sha256": "<releases/v0.8.2/Jmail-0.8.2.exe 的 sha256，小写>",
  "signature": ""
}
```

字段纪律（逐条）：

| 字段 | 取值 | 纪律 |
|---|---|---|
| `version` | `0.8.2` | 必须 == `tauri.conf.json`（生成后交叉断言，不等即停） |
| `pub_date` | `yyyy-MM-dd` | 与现网同形态（纯日期）；UTC 语义由文档侧说明，不要临时改成带 `T…Z` |
| `notes` | 本版摘要一行 | 与 `RELEASE-NOTES.md` 头段一致；**未取证项不得写成已通过** |
| `min_version` | **`0.1.0`** | **禁止用 `push-release.ps1` 默认值**：它默认 `min_version = version`（=0.8.2），等于把全量用户设为强制更新（§12 R-2） |
| `url` | `https://jmail.cn/downloads/Jmail-0.8.2.exe` | 现网实际契约是 `/downloads/`（0.8.0/0.8.1 本地均为该形态）；`push-release.ps1` 会写成 `/update/<ver>/…` 且复制包到 `website/update/0.8.2/`（§12 R-3） |
| `signature` | `""` | minisign 未安装 → **置空 + 绝不伪造**（docs/04 §6.2、D-20）。客户端「无签名即拒绝」语义未变，需在 DELIVERY 明写「签名缺失」 |
| `$comment` | 更新为 v0.8.2 | 现值仍写「v0.8.0 实值」，属陈旧文案 |

### C-2 编码纪律（实测：本地有 BOM、线上无 BOM）

- 实测：本地 `latest.json` 前 3 字节 = `EF BB BF`（**有 BOM**，785 B）；线上 673 B，首 3 字节 = `123,13,10`（`{`、CRLF，**无 BOM**）。
- 结论：**写盘用 UTF-8 无 BOM**（否则上线即引入 BOM；严格 JSON 解析器会因 BOM 失败）。换行选 LF（与 SUMS 一致），CRLF 亦可解析但要全文件统一。

### C-3 确定性写法（推荐，绕开两个生成器）

```powershell
$R = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail'
$ver = '0.8.2'
$exe = Join-Path $R "releases\v$ver\Jmail-$ver.exe"
$sha = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLowerInvariant()
$tv  = ([string]((Get-Content (Join-Path $R 'windows\src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version)).Trim()
if ($tv -ne $ver) { throw "版本不一致：tauri.conf.json=$tv 期望=$ver" }
$pub = (Get-Date).ToString('yyyy-MM-dd')
$obj = [ordered]@{
  '$comment'  = "v$ver 实值（$pub 发布）：version/pub_date/notes/url/sha256 均为真实值；sha256 小写 hex；signature 由 CI minisign 签名（本地置空）。契约见 docs/09 §4.1 与 docs/04 §6.1。"
  version     = $ver
  pub_date    = $pub
  notes       = "v0.8.2：<摘要>"
  min_version = '0.1.0'
  url         = "https://jmail.cn/downloads/Jmail-$ver.exe"
  sha256      = $sha
  signature   = ''
}
$json = (($obj | ConvertTo-Json -Depth 10) -replace "`r`n","`n")
[System.IO.File]::WriteAllText((Join-Path $R 'website\update\latest.json'), $json + "`n", (New-Object System.Text.UTF8Encoding($false)))
# 三连断言
$b=[System.IO.File]::ReadAllBytes((Join-Path $R 'website\update\latest.json')); "first3=$($b[0]),$($b[1]),$($b[2])  bytes=$($b.Length)"
"parsed.version=" + (Get-Content (Join-Path $R 'website\update\latest.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
"sha matches exe: " + ((Get-Content (Join-Path $R 'website\update\latest.json') -Raw -Encoding UTF8 | ConvertFrom-Json).sha256 -eq $sha)
```

判据：`first3` 不等于 `239,187,191`；`parsed.version=0.8.2`；`sha matches exe: True`。

---

## 4. 阶段 D · `website/downloads/` 上传清单与 SHA256 公示方式

### D-1 上传哪些文件（推荐 12 个包 + 1 个 SUMS）

| 版本 | 文件 | 说明 |
|---|---|---|
| 0.8.2（新） | `Jmail-0.8.2.exe`、`Jmail-0.8.2-cn-arm64.apk`、`Jmail-0.8.2-cn-armv7.apk`、`Jmail-0.8.2-harmony-signed.hap` | 本次主发布 |
| 0.8.1（补） | 同名 4 个 | **补漏**：线上 0.8.1 全 404；changelog 补卡后会有直链，不补会留 404 |
| 0.8.0（保留） | 同名 4 个（已在线上） | 文档 §3.3「stable 全量保留」；**不要删**，否则 0.8.0 历史卡链接转 404 |

### D-2 `SHA256SUMS` 生成（覆盖 downloads 实际存在的全部包体）

```powershell
$R = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail'
$names = @(
  'Jmail-0.8.2.exe','Jmail-0.8.2-cn-arm64.apk','Jmail-0.8.2-cn-armv7.apk','Jmail-0.8.2-harmony-signed.hap',
  'Jmail-0.8.1.exe','Jmail-0.8.1-cn-arm64.apk','Jmail-0.8.1-cn-armv7.apk','Jmail-0.8.1-harmony-signed.hap',
  'Jmail-0.8.0.exe','Jmail-0.8.0-cn-arm64.apk','Jmail-0.8.0-cn-armv7.apk','Jmail-0.8.0-harmony-signed.hap'
)
$rows = foreach ($n in $names) {
  $p = Join-Path $R "website\downloads\$n"
  if (-not (Test-Path $p)) { throw "缺文件：$n（先补齐再生成 SUMS，禁止留悬空行）" }
  "{0}  {1}" -f (Get-FileHash $p -Algorithm SHA256).Hash.ToLowerInvariant(), $n
}
[System.IO.File]::WriteAllText((Join-Path $R 'website\downloads\SHA256SUMS'), (($rows -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
# 断言：LF、无 BOM、行数=12、每行 64hex
$b=[System.IO.File]::ReadAllBytes((Join-Path $R 'website\downloads\SHA256SUMS'))
"BOM=$($b[0] -eq 0xEF)  CRLF=$((($b | ForEach-Object {$_}) | Where-Object {$_ -eq 13}).Count)"
"lines=" + ((Get-Content (Join-Path $R 'website\downloads\SHA256SUMS') -Encoding UTF8 | Where-Object {$_ -match '\S'}).Count)
```

**SUMS 纪律**：`deploy-v081.ps1` 预检里有一条 `SHA256SUMS contains CRLF, must be LF` → **CRLF 会被判 FAIL**。`publish-v080-finalize.ps1` 恰恰用 `` `r`n `` 写 SUMS（§12 R-4），所以用它的产出必须过一遍上面的生成器。

### D-3 SHA256 公示方式（三处，值必须同源同值）

| 公示位 | 形态 | 值来源 |
|---|---|---|
| `download.html` 三张平台卡的 `<code class="inline">` | 64 位小写 hex 明文 | SUMS 同行 |
| `changelog.html` 版本卡 `.cl-sha` 段 | Windows exe / Android arm64 / 鸿蒙 HAP 三段 | SUMS 同行 |
| `downloads/SHA256SUMS`（可下载） | `"<sha>  <name>"` LF | 上面生成器 |
| `update/latest.json`（`sha256` 字段） | 仅 Windows exe | sha256 由 `update/latest.json` 的 `sha256` 字段承载（不再单独发布 `latest.json.sha256`） |

---

## 5. 阶段 E · `changelog.html` 版本卡（含 0.8.1 补卡）

### E-0 先删掉现有的「游离 0.8.1 块」（这是头号结构缺陷）

实测：`changelog.html` 第 **55 行** 有一段裸 `<section id="v081">…</section>`，位置在 `</head>` 之后、`<header class="site-header">` 之前：

```html
<section id="v081"><h2>v0.8.1 <small>2026-12-12</small></h2><ul>…</ul><p><strong>已知限制</strong>…</p></section>
```

后果（实测依据）：分页脚本的选择器是 `document.querySelectorAll("main section .cl-entry")`（changelog.html L440）→ 该块**不在 `main` 内、不是 `.cl-entry`**，因此①渲染在页头之上 ②不参与折叠 ③不被分页计数 ④无三语键、无 SHA 公示。

**动作**：整行删除（第 55 行，含其后的空行不影响）。

### E-1 插入位置

在 `<section class="section container" style="padding-top:0;max-width:880px;">`（现 L87）之后、`<!-- ============ v0.8.0 ============ -->`（现 L88）之前，按 **v0.8.2 → v0.8.1 → v0.8.0** 倒序插入两张卡。

### E-2 v0.8.2 卡模板（照现有 `.cl-entry/.cl-head/.cl-ver/.cl-tag/.cl-meta/.cl-sha` 真实结构）

```html
    <!-- ============ v0.8.2 ============ -->
    <div class="cl-entry">
      <div class="cl-head">
        <span class="cl-ver">v0.8.2</span>
        <span class="cl-tag stable" data-i18n="an.tag.stable">正式版</span>
        <span class="cl-tag latest" data-i18n="an.tag.latest">最新</span>
        <span class="cl-meta">2026-12-12 · Windows 20.9MB / Android 24.6MB（arm64）/ 鸿蒙 HAP 23.9MB · Stable</span>
      </div>
      <h4 data-i18n="an.added">✨ 新增 / 优化</h4>
      <ul>
        <li data-i18n="cl.v082.add1">__逐条填：本版交付项 1__</li>
        <li data-i18n="cl.v082.add2">__逐条填：本版交付项 2__</li>
      </ul>
      <h4 data-i18n="an.fixed">🛠 修复</h4>
      <ul>
        <li data-i18n="cl.v082.fix1">__逐条填：本版修复 1__</li>
      </ul>
      <h4 data-i18n="an.sec">🔒 安全 / 工程</h4>
      <ul>
        <li data-i18n="cl.v082.sec1">SHA-256 三产物取 releases/v0.8.2/ 归档实发值；latest.json 同步 0.8.2 实值</li>
      </ul>
      <h4 data-i18n="an.known">⚠️ 已知限制（本次未包含，如实披露）</h4>
      <ul>
        <li data-i18n="cl.v082.limit1">__逐条填：未取证/未启用项（禁止写成已通过）__</li>
      </ul>
      <div class="cl-sha">SHA-256（Windows exe）：<code class="inline">__exe_sha__</code><br>SHA-256（Android APK arm64）：<code class="inline">__apk64_sha__</code><br>SHA-256（鸿蒙 HAP）：<code class="inline">__hap_sha__</code>　·　<a href="download.html" data-i18n="nav.download">下载页</a> · <a href="https://jmail.cn/downloads/Jmail-0.8.2.exe">exe</a> · <a href="https://jmail.cn/downloads/Jmail-0.8.2-cn-arm64.apk">APK</a></div>
    </div>
```

### E-3 v0.8.1 补卡模板（历史补记，标注「补记」以免读者误认为新发版）

```html
    <!-- ============ v0.8.1（补记：2026-12-12 发布，官网版本卡此前缺失） ============ -->
    <div class="cl-entry">
      <div class="cl-head">
        <span class="cl-ver">v0.8.1</span>
        <span class="cl-tag stable" data-i18n="an.tag.stable">正式版</span>
        <span class="cl-meta">2026-12-12 · Windows 20.9MB / Android 24.5MB（arm64）/ 鸿蒙 HAP 22.8MB · Stable</span>
      </div>
      <h4 data-i18n="an.added">✨ 新增 / 优化</h4>
      <ul>
        <li data-i18n="cl.v081.add1">鸿蒙端首次纳入正式发布（NAPI so 在 Windows 宿主重建成功，冷启零 panic 已取证）</li>
        <li data-i18n="cl.v081.add2">免费额度 UI（账户管理 已用/上限）；core schema v10（HTML 草稿）</li>
      </ul>
      <h4 data-i18n="an.fixed">🛠 修复</h4>
      <ul>
        <li data-i18n="cl.v081.fix1">Android 底部导航无障碍修复（contentDescription 挂可点击节点，bounds 非零 + 点击可达双判据）</li>
        <li data-i18n="cl.v081.fix2">POP3 账户不再误写 IMAP 字段；OAuth2 凭据来源校验</li>
      </ul>
      <h4 data-i18n="an.sec">🔒 安全 / 工程</h4>
      <ul>
        <li data-i18n="cl.v081.sec1">搜索性能：1 万封 p95 362ms → 23ms</li>
      </ul>
      <div class="cl-sha">SHA-256（Windows exe）：<code class="inline">f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626</code><br>SHA-256（Android APK arm64）：<code class="inline">4628fb526dae6b703cab9d363f7a29e22c681f75a900d44725982c568f2760ac</code><br>SHA-256（鸿蒙 HAP）：<code class="inline">2e8c32c399ec9153f4f010821b27beae656cc319b3380cad5e3470047db0362f</code>　·　<a href="download.html" data-i18n="nav.download">下载页</a> · <a href="https://jmail.cn/downloads/Jmail-0.8.1.exe">exe</a> · <a href="https://jmail.cn/downloads/Jmail-0.8.1-cn-arm64.apk">APK</a></div>
    </div>
```

（上面 3 个 SHA 取自 `releases/v0.8.1/SHA256SUMS.txt` 实发值，可直接用。）

### E-4 卡内纪律

1. **历史卡一个字都不改**：v0.8.0 及更早的 `.cl-ver/.cl-meta/.cl-sha/cl.v0xx.*` 全部保持原样（`docs/09`/AGENTS R-003 口径「版本历史不改写」）。
2. 新卡必须挂 `data-i18n`（三语键见 §7），否则切繁/英时中文残留。
3. 已知 `v0.7.0` 卡（现 L146）里 exe 链接指向 `Jmail-0.8.0.exe`、APK 指向 `Jmail-0.7.0-cn.apk`（自相矛盾）—— 属历史卡既有瑕疵，**本次不动**，只在 DELIVERY 留一行挂账。

---

## 6. 阶段 F · 全站版本串**语义分类替换清单**

### 6.1 语义分类定义

| 类 | 语义 | 处置 |
|---|---|---|
| **A 最新版本身份** | 描述「当前发布版本」的徽章/版本行/按钮/结构化数据/下载直链 | **必须替换为 0.8.2** |
| **B 历史记录** | 历史版本卡、历史 SHA、历史 changelog 文案键 | **禁止改写** |
| **C 下载链接** | 指向具体版本包体的 URL | 当前版链接→0.8.2；历史卡内→原样 |
| **D 缓存戳** | `?v=YYYYMMDD` | 本轮改动文件的引用戳必须递增 |
| **E 陈旧引用** | 手册/对比表/安全表里「对应当前版本」的表述（非历史记录） | **建议更新**，但需 LEAD 确认（也可当历史证据保留） |

### 6.2 逐文件清单（实测计数，可直接当断言基线）

| 文件 | 模式 | 命中数（实测） | 类 | 是否替换 | 备注 |
|---|---|---|---|---|---|
| `website/update/latest.json` | `0.8.1` / `$comment` | 3（+1 陈旧） | A | **整体重写**（§3） | 现值 0.8.1 |
| `website/downloads/SHA256SUMS` | 4 行 0.8.1 哈希 | 4 | A | **整体重写**（§4） | 与目录不一致 |
| `website/index.html` | `0.8.0` | 7 | A | **是→0.8.2** | 明细见 6.3 |
| `website/download.html` | `0.8.0` | 31 | A/C | **是→0.8.2** | 三张平台卡全套 |
| `website/download.html` | `0.8.1` | 15（=3×<li>×5 处引用） | — | **删除这 3 个 `<li>`** | 页脚污染，见 6.4 |
| `website/assets/site.js` | `0.8.0` + 1 个 sha64 | 11+1 | A/C | **是→0.8.2**（含 sha） | 会覆盖 HTML 静态值 |
| `website/changelog.html` | `0.8.0` | 14 | **B（历史卡）** | **否** | v0.8.0 卡内容 |
| `website/changelog.html` | `0.8.1` | 1（游离 section） | — | **删除 + 改插卡（§5）** | — |
| `website/changelog.html` | 19 个 sha64 | 19 | B 混合 | **仅新卡新增 3 个** | 旧卡 16 个不动 |
| `website/changelog.html` | `cl.sub`/`cl.badge`/`cl.title` 静态文本（`v0.1.1 → v0.8.0 十二版`、`当前版本：v0.8.0`） | 4 | A | **是→v0.8.2 十四版** | 但真正生效的是 i18n 键（§7） |
| `website/assets/i18n.js` | `0.7.0` | **75** | A/B 混合 | **部分替换**（§7 逐键） | 头号陷阱：覆盖 HTML |
| `website/assets/data/site-updates.json` | `0.7.0` + `current` | 4 | A | **建议更新**（current=0.8.2 + 追加 0.8.1/0.8.2 卡） | 后台「更新记录」数据源；可列为本次可选项 |
| `website/security.html` | `v0.7.0`（响应表当前版本行） | 1 | E | 建议→0.8.2 | 需 LEAD 确认口径 |
| `website/compare.html` | `cp.th5` = `Jmail v0.7.0`（对比表列头） | 1 | E | 建议→0.8.2 | 同上 |
| `website/manual.html` | `v0.7.0 正式版` + `Jmail-0.7.0.exe` | 2 | E | 建议→0.8.2 | 手册对应版本声明 |
| `website/features.html` | `ft.badge` = `全部特性已在 v0.7.0 正式版（Stable）中可用` | 1 | A | **是→0.8.2** | 特性页当前版本徽章 |
| `website/docs.html` | `v0.1.1 → v0.7.0 十一个已发布版本` / `Jmail-0.7.0.exe` | 2 | A | **是→v0.1.1 → v0.8.2 十四版** / `Jmail-0.8.2.exe` | 文档页版本区间 |
| `website/contributing.html` | `如 v0.7.0 正式版` | 1 | E | 建议→0.8.2 | 举例文案 |

### 6.3 `index.html` 逐处（7 处 `0.8.0`，全部 A 类→0.8.2）

| 行 | 现内容 | 动作 |
|---|---|---|
| L38 | JSON-LD `"softwareVersion": "0.8.0"` | → `"0.8.2"` |
| L39 | JSON-LD `"fileSize": "20.7MB"`、L40 `"datePublished": "2026-12-10"` | → 实测体积 / `2026-12-12` |
| L43 | JSON-LD `"downloadUrl": "…/Jmail-0.8.0.exe"` | → `0.8.2` |
| L105 | `<span class="btn-ver" data-latest-ver>v0.8.0</span>` | → `v0.8.2`（运行时会被 `site.js` 的 `fillLatestVer()` 用 latest.json 覆盖；静态兜底仍必须对） |
| L140 | `v0.8.0 正式版已包含的全部大特性…` | → `v0.8.2` |
| L187/L188 | `idx.badge.win` / `idx.badge.android` 静态文本 `v0.8.0` | → `v0.8.2` **且** 同步 `i18n.js` 同名键（现仍写 v0.7.0） |
| L201 | 更新历史首卡 `v0.8.0` + `an.v070.note`（0.7.0 的文案挂在 0.8.0 卡上，且缺 0.7.0 卡） | 新增 v0.8.2 卡在最前；v0.8.0 卡保留为历史；文案键需与卡对应（历史不改写 ⇒ 只新增不复改） |

### 6.4 `download.html` 的 3 个页脚污染 `<li>`（实测 3 处，与 parts 模板 diff 出）

- 行 200 / 211 / 225，形态一致：`<li><strong>v0.8.1</strong>（2026-12-12）… <a href="/downloads/Jmail-0.8.1.exe">Windows</a> …</li>`，分别插在「产品」「资源」「社区」三列 `<ul>` 的**第一个位置**（把页脚导航推开）。
- 实测：`download.html` 是**唯一** footer 与 `website/parts/footer.html` 不一致的页面（其余 15 页 footer 逐字符相同）。
- 处置（二选一）：
  1. **推荐**：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts\sync-website-parts.ps1` —— 以 `parts/footer.html` 为权威整块替换，实测应只输出 `SYNC download.html dp=download`（其余页 no-op）；脚本按各文件原 BOM 状态写回，安全。
  2. 手删这 3 行；删后必须回读断言 `Select-String -Path website\download.html -Pattern 'Jmail-0\.8\.1'` 命中 **0**，且 footer 与 parts 一致。
- 注意：`sync-website-parts.ps1` 同时会重写 `<header>`（实测 16 页 header 已与 parts 完全一致，故 header 不会变）。

### 6.5 替换执行的通用纪律（本项目已两次踩坑）

```powershell
# 必须：显式 UTF-8 读、CRLF 容错正则、写回同编码无 BOM、逐文件命中计数断言
$enc = New-Object System.Text.UTF8Encoding($false)
$p = 'B:\…\Jmail\website\download.html'
$t = [System.IO.File]::ReadAllText($p, $enc)
$hits = ([regex]::Matches($t, '0\.8\.0')).Count        # 先记基线（本例 31）
$t2 = [regex]::Replace($t, '0\.8\.0', '0.8.2')
if (([regex]::Matches($t2,'0\.8\.0')).Count -ne 0) { throw '替换后仍有残留' }
[System.IO.File]::WriteAllText($p, $t2, $enc)
```

- **`Get-Content` 默认按 ANSI 读**：本项目 `download.html/changelog.html/index.html` 均为 UTF-8 **无 BOM**，用默认 `Get-Content` 会看到 `涓嬭浇` 类乱码——那不是文件坏了（实测 16 个页面/JS/JSON 全部 `VALID-UTF8`），**千万别去「修乱码」**，也别用 `Out-File` 默认编码写回（会把中文写成 ANSI，真损坏）。
- 命中计数必须前后各打一次；「0 处命中」和「没跑到」在日志上无法区分（AGENTS 教训）。

---

## 7. 阶段 G · `assets/i18n.js`（**运行时覆盖 HTML，最易漏的一环**）

机制实测（`i18n.js` apply()）：所有 `[data-i18n]` 元素在 DOMContentLoaded 后 `textContent = 字典值`；`[data-i18n-html]` 走 `innerHTML`；`<title data-i18n-doc>` 覆盖标题。
⇒ **只改 HTML 不改字典，页面加载后仍显示旧版本号**。当前字典里 `0.7.0` 命中 **75** 处。

### 7.1 必须替换的键（A 类，全部三语 zh/hant/en）

| 键 | 行号 | 现值片段 | 目标 |
|---|---|---|---|
| `cl.title` | 478 | `版本更新记录 · Jmail（v0.1.1 → v0.7.0 完整日志）` | `…（v0.1.1 → v0.8.2 完整日志）` |
| `cl.sub` | 480 | `v0.1.1 → v0.7.0 十一版完整日志…` | `v0.1.1 → v0.8.2 十四版完整日志…` |
| `cl.badge` | 481 | `📌 当前版本：v0.7.0 正式版（Stable）· 2026-12-10 发布 · …` | `… v0.8.2 … 2026-12-12 发布 · Windows … / Android … / 鸿蒙 HAP …` |
| `an.badge` | 214 | `📌 当前版本：v0.7.0 正式版（Stable）· 2026-12-10 发布` | 同上口径 |
| `idx.badge` | 72 | `v0.7.0 正式版 · Windows 20.7MB（Stable）` | `v0.8.2 正式版 · Windows <实测>MB（Stable）` |
| `idx.badge.win` | 128 | `🪟 Windows · v0.7.0 正式版已发布…` | `… v0.8.2 …` |
| `idx.badge.android` | 129 | `🤖 Android · v0.7.0 已发布（官网 APK 直下）` | `… v0.8.2 …` |
| `idx.features.lead` | 82 | `v0.7.0 正式版已包含的全部大特性…` | `v0.8.2 …` |
| `dl.status` | 154 | `🚀 当前状态：v0.7.0 正式版（Stable）已发布…` | `… v0.8.2 …` |
| `dl.win.ver` | 159 | `v0.7.0（正式版 Stable）· 2026-12-10` | `v0.8.2（正式版 Stable）· 2026-12-12` |
| `dl.win.btn` | 162 | `下载 Jmail-0.7.0.exe` | `下载 Jmail-0.8.2.exe` |
| `dl.android.ver` | 165 | `v0.7.0（正式版 Stable · cn 包）· 2026-12-10` | `v0.8.2（正式版 Stable · cn 包，按 ABI 分包）· 2026-12-12` |
| `dl.android.btn` | 167 | `下载 Jmail-0.7.0-cn.apk` | `下载 Jmail-0.8.2-cn-arm64.apk（64 位 · …MB）` |
| `dl.harmony.ver` | 171 | `v0.7.0（signed HAP sideload）· 2026-12-10` | `v0.8.2（signed HAP sideload）· 2026-12-12` |
| `msg.dlStarted` / `msg.dlStartedApk` / `msg.dlStartedHap` | 57/58/59 | `Jmail-0.7.0.exe` / `-cn.apk` / `-harmony-signed.hap` | 对应 0.8.2 文件名 |
| `ft.badge` | 38 | `📌 全部特性已在 v0.7.0 正式版（Stable）中可用` | `… v0.8.2 …` |
| `docs.card2.p` | 278 | `v0.1.1 → v0.7.0 十一个已发布版本的完整变更…` | `v0.1.1 → v0.8.2 十四个已发布版本…` |
| `docs.qs1.p` | 286 | `从下载页获取 Jmail-0.7.0.exe（20.7MB）…` | `Jmail-0.8.2.exe（<实测>MB）` |
| `mn.note.html` | 502 | `手册对应 <strong>v0.7.0 正式版</strong>` | `… v0.8.2 正式版 …`（E 类，建议） |
| `cp.th5` | 569 | `Jmail v0.7.0` | `Jmail v0.8.2`（E 类，建议） |
| `ct.s2a` | 630 | `如 v0.7.0 正式版` | `如 v0.8.2 正式版`（E 类，建议） |

### 7.2 **禁止改**的键（B 类历史记录）

`cl.v070.add1/add2/fix1/sec1/sec2`（L222–226）、`cl.v060.*`、`cl.v050.*`、`cl.v040.*`… 全部历史版本条目键；`an.v070.note`（历史卡摘要）。改这些=改写版本历史。

### 7.3 新增键（插在 L226 `cl.v070.sec2` 之后，格式照抄现有三语对象）

```js
    "cl.v081.add1": { zh: "鸿蒙端首次纳入正式发布（NAPI so 在 Windows 宿主重建成功，冷启零 panic 已取证）", hant: "鴻蒙端首次納入正式發布（NAPI so 在 Windows 宿主重建成功，冷啟零 panic 已取證）", en: "HarmonyOS ships in the stable channel for the first time (NAPI so rebuilt on a Windows host; zero-panic cold start evidenced)" },
    "cl.v081.add2": { zh: "免费额度 UI（账户管理 已用/上限）；core schema v10（HTML 草稿）", hant: "免費額度 UI（帳戶管理 已用/上限）；core schema v10（HTML 草稿）", en: "Free-quota UI (used / limit in account management); core schema v10 (HTML drafts)" },
    "cl.v081.fix1": { zh: "Android 底部导航无障碍修复（contentDescription 挂可点击节点，bounds 非零 + 点击可达双判据）", hant: "Android 底部導覽無障礙修復（contentDescription 掛可點擊節點，bounds 非零 + 點擊可達雙判據）", en: "Android bottom-navigation accessibility fixed (contentDescription on the clickable node; non-zero bounds plus tap-reachable dual criterion)" },
    "cl.v081.fix2": { zh: "POP3 账户不再误写 IMAP 字段；OAuth2 凭据来源校验", hant: "POP3 帳戶不再誤寫 IMAP 欄位；OAuth2 憑證來源校驗", en: "POP3 accounts no longer write IMAP fields; OAuth2 credential-origin validation" },
    "cl.v081.sec1": { zh: "搜索性能：1 万封 p95 362ms → 23ms", hant: "搜尋效能：1 萬封 p95 362ms → 23ms", en: "Search performance: p95 362 ms → 23 ms on 10k messages" },
    "cl.v082.add1": { zh: "__填__", hant: "__填__", en: "__fill__" },
    "cl.v082.add2": { zh: "__填__", hant: "__填__", en: "__fill__" },
    "cl.v082.fix1": { zh: "__填__", hant: "__填__", en: "__fill__" },
    "cl.v082.sec1": { zh: "SHA-256 三产物取 releases/v0.8.2/ 归档实发值；latest.json 同步 0.8.2 实值", hant: "SHA-256 三產物取 releases/v0.8.2/ 歸檔實發值；latest.json 同步 0.8.2 實值", en: "SHA-256 for all three artifacts is the shipped releases/v0.8.2/ value; latest.json carries the 0.8.2 values" },
    "cl.v082.limit1": { zh: "__填：未取证/未启用项__", hant: "__填__", en: "__fill__" },
```

### 7.4 缓存戳（D 类）

实测现网/本地统一为：`assets/i18n.js?v=20261218`、`assets/site.js?v=20261218`、`assets/style.css?v=20261217`（`features.html` 为 `20261216`）。
本轮改了 `i18n.js` 与 `site.js` ⇒ **16 页的这两处戳必须升**（建议 `v=20261219`）：

```powershell
$enc = New-Object System.Text.UTF8Encoding($false)
Get-ChildItem 'B:\…\Jmail\website' -Filter *.html | Where-Object { $_.Name -ne 'admin.html' } | ForEach-Object {
  $t=[System.IO.File]::ReadAllText($_.FullName,$enc); $o=$t
  $t = $t -replace 'assets/i18n\.js\?v=\d+', 'assets/i18n.js?v=20261219'
  $t = $t -replace 'assets/site\.js\?v=\d+' , 'assets/site.js?v=20261219'
  if ($t -ne $o) { [System.IO.File]::WriteAllText($_.FullName,$t,$enc); "BUMP $($_.Name)" }
}
# 断言：无残留旧戳
Select-String -Path 'B:\…\Jmail\website\*.html' -Pattern 'i18n\.js\?v=(?!20261219)'
```

---

## 8. 阶段 H · fleet SSH 部署（四步，可直接照抄）

### 8.0 参数

| 项 | 值 |
|---|---|
| 密钥 | `P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa`（实测存在，2602 B） |
| 主机 | `root@198.2.231.95` |
| webroot | `/www/wwwroot/jmail.cn` |
| 备份目录 | `/root/bak-jmail-v082-$(date +%Y%m%d%H%M%S)` |
| 权限 | `www:www` + `644`（目录 755） |

### 8.1 PowerShell 一体化（照 `publish-v080-finalize.ps1` L133-178 已验证模式改写：本地暂存 → scp → base64 远端脚本）

```powershell
$R  = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail'
$ver= '0.8.2'
$key= 'P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa'
if (-not (Test-Path $key)) { throw "缺密钥：$key" }

# ① 本地暂存（只放要动的文件，杜绝整站覆盖）
$stage = Join-Path $env:TEMP ("jmv082-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $stage | Out-Null
$web = @('download.html','changelog.html','index.html','security.html','compare.html','manual.html','docs.html','features.html','contributing.html',
         'update/latest.json','downloads/SHA256SUMS','assets/site.js','assets/i18n.js')
foreach ($f in $web) {
  $src = Join-Path $R "website\$f"; if (-not (Test-Path $src)) { throw "缺文件 website\$f" }
  $dst = Join-Path $stage ($f -replace '/','\')
  New-Item -ItemType Directory -Force -Path (Split-Path $dst -Parent) | Out-Null
  Copy-Item $src $dst -Force
}
foreach ($n in @("Jmail-$ver.exe","Jmail-$ver-cn-arm64.apk","Jmail-$ver-cn-armv7.apk","Jmail-$ver-harmony-signed.hap")) {
  $src = Join-Path $R "website\downloads\$n"; if (-not (Test-Path $src)) { throw "缺包体 $n" }
  Copy-Item $src (Join-Path $stage "downloads\$n") -Force
}

# ② Step1 备份 + Step2 上传落位 + Step3 权限 + Step4 回读（远端脚本，set -e 严格失败）
$remote = @'
set -e
ROOT=/www/wwwroot/jmail.cn
BAK=/root/bak-jmail-v082-$(date +%Y%m%d%H%M%S)
mkdir -p $BAK
for f in download.html changelog.html index.html security.html compare.html manual.html docs.html features.html contributing.html update/latest.json downloads/SHA256SUMS assets/site.js assets/i18n.js; do
  if [ -f "$ROOT/$f" ]; then mkdir -p "$BAK/$(dirname "$f")"; cp -a "$ROOT/$f" "$BAK/$f"; fi
done
echo "[1/4] 备份完成: $BAK"

cd /tmp/jmv082
for f in download.html changelog.html index.html security.html compare.html manual.html docs.html features.html contributing.html; do cp -f "$f" "$ROOT/$f"; done
cp -f assets/site.js assets/i18n.js "$ROOT/assets/"
cp -f downloads/* "$ROOT/downloads/"
# 清单最后原子替换（先包后清单：包体已落位，再切清单）
cp -f update/latest.json /tmp/latest.json.v082.new
mv -f /tmp/latest.json.v082.new "$ROOT/update/latest.json"
cp -f downloads/SHA256SUMS "$ROOT/downloads/SHA256SUMS"
echo "[2/4] 上传+原子替换完成"

chown -R www:www "$ROOT/downloads" "$ROOT/update" "$ROOT/assets"
chown www:www $ROOT/*.html
chmod 644 $ROOT/*.html "$ROOT/update/latest.json" "$ROOT/downloads/"* "$ROOT/assets/site.js" "$ROOT/assets/i18n.js"
echo "[3/4] 权限 www:www/644 完成"

echo "[4/4] 服务端回读"
sha256sum "$ROOT/update/latest.json" "$ROOT/downloads/SHA256SUMS" "$ROOT/downloads/Jmail-0.8.2.exe" "$ROOT/downloads/Jmail-0.8.2-cn-arm64.apk" "$ROOT/downloads/Jmail-0.8.2-cn-armv7.apk" "$ROOT/downloads/Jmail-0.8.2-harmony-signed.hap"
grep -o '"version"[^,]*' "$ROOT/update/latest.json"
stat -c '%n  size=%s  Change=%z  Modify=%y' "$ROOT/update/latest.json"
ls -l "$ROOT/downloads" | tail -8
echo "BAK=$BAK"
'@

# ③ 传输（quote 密钥路径含空格）
scp -i "$key" -o StrictHostKeyChecking=accept-new -r $stage "root@198.2.231.95:/tmp/jmv082"
# ④ 执行（base64 传脚本，避开 Windows→bash 的引号/换行地狱）
$b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($remote))
ssh -i "$key" -o StrictHostKeyChecking=accept-new root@198.2.231.95 "echo $b64 | base64 -d | bash"
```

### 8.2 双端 sha256 比对（部署门禁，必做）

```powershell
$R='B:\…\Jmail'; $key='P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa'
$files = @('update/latest.json','downloads/SHA256SUMS','downloads/Jmail-0.8.2.exe','downloads/Jmail-0.8.2-cn-arm64.apk','downloads/Jmail-0.8.2-cn-armv7.apk','downloads/Jmail-0.8.2-harmony-signed.hap')
# 本地
$local = @{}; foreach ($f in $files) { $local[$f] = (Get-FileHash (Join-Path $R "website\$($f -replace '/','\')") -Algorithm SHA256).Hash.ToLowerInvariant() }
# 远端
$remoteOut = ssh -i "$key" -o StrictHostKeyChecking=accept-new root@198.2.231.95 "cd /www/wwwroot/jmail.cn && sha256sum $($files -join ' ')"
$remote = @{}; foreach ($line in $remoteOut) { if ($line -match '^([0-9a-f]{64})\s+(.+)$') { $remote[$Matches[2].Trim()] = $Matches[1] } }
# 比对
$bad = 0; foreach ($f in $files) { $ok = ($local[$f] -eq $remote[$f]); if (-not $ok) { $bad++ }; "{0,-46} local={1}  remote={2}  {3}" -f $f,$local[$f],$remote[$f],$(if($ok){'MATCH'}else{'DIFF'}) }
if ($bad -gt 0) { throw "双端哈希不一致 $bad 项：停止发布（回滚见 8.3）" } else { '双端 sha256 全等 ✅' }
```

### 8.3 回滚（清单即开关）

```bash
ssh -i "<KEY>" root@198.2.231.95
RESTORE=/root/bak-jmail-v082-<时间戳>
cp -a $RESTORE/update/latest.json       /www/wwwroot/jmail.cn/update/latest.json
cp -a $RESTORE/downloads/SHA256SUMS     /www/wwwroot/jmail.cn/downloads/SHA256SUMS
# 页面类按需回滚（bak 内保留原相对路径）
cp -a $RESTORE/download.html $RESTORE/changelog.html /www/wwwroot/jmail.cn/
chown www:www /www/wwwroot/jmail.cn/update/latest.json /www/wwwroot/jmail.cn/downloads/SHA256SUMS
chmod 644 /www/wwwroot/jmail.cn/update/latest.json /www/wwwroot/jmail.cn/downloads/SHA256SUMS
```

---

## 9. 阶段 I · 部署后必查项（逐条给命令与判据）

```powershell
# 1) latest.json 内容 + 头
curl.exe -s  --max-time 20 'https://jmail.cn/update/latest.json' | Out-String
curl.exe -s -I --max-time 20 'https://jmail.cn/update/latest.json'
```
| # | 检查 | 判据 |
|---|---|---|
| 1 | `version` | `0.8.2`；`sha256` == 本地 exe 哈希；`url` == `/downloads/Jmail-0.8.2.exe`；`min_version` == `0.1.0`；`signature` == `""` |
| 2 | 响应头 | `HTTP/1.1 200`、`Content-Type: application/json`、`Content-Length` 与本地字节数一致；**注意现网无 `Cache-Control`**（升级入口建议 `no-cache, must-revalidate`，本轮可作建议项交运维） |
| 3 | 判定「已上线」 | **不得只看 `Last-Modified`**（`scp -p`/`cp -a` 会保留 mtime）。用 §8.1 远端 `stat -c %z`（Change）或部署脚本时间戳 + 内容哈希三线互证 |
| 4 | downloads 可达性 | 4 个 0.8.2 包 + 4 个 0.8.1 包 HEAD 全 200：`curl.exe -s -o NUL -w "%{http_code}`n" https://jmail.cn/downloads/Jmail-0.8.2.exe`（另 7 个同法） |
| 5 | SHA256SUMS 可校验 | 下载 SUMS 后 `sha256sum -c` 全 OK（行尾 LF）：`cd website/downloads; sha256sum -c SHA256SUMS` |
| 6 | changelog 渲染 | 线上 `changelog.html` 含 `0.8.2` 与 `0.8.1` 各 ≥1；`.cl-entry` 计数 = 14；无 `<section id="v081">` 游离块；三语切换后 `cl.badge` 显示 0.8.2（人工或 headless 各切一次） |
| 7 | 版本串残留扫描 | 见下 |
| 8 | 首页/下载页 | `index.html` 的 `data-latest-ver` 静态兜底 + JS 回填均为 `v0.8.2`；`download.html` 三卡版本/哈希/按钮全为 0.8.2 |
| 9 | 池回写 | 本版条目 `releaseVersion=0.8.2`；`已开发未发布` 条数前后对比（**只计数，不读正文**） |

```powershell
# 7) 版本串残留扫描（线上）
$pages = 'index.html','download.html','changelog.html','features.html','docs.html','manual.html','compare.html','security.html','contributing.html'
foreach ($p in $pages) {
  $c = (curl.exe -s --max-time 20 "https://jmail.cn/$p") -join "`n"
  "{0,-20} 0.8.2={1,-3} 0.8.1={2,-3} 0.8.0={3,-3} 0.7.0={4}" -f $p,
    ([regex]::Matches($c,'0\.8\.2')).Count,([regex]::Matches($c,'0\.8\.1')).Count,
    ([regex]::Matches($c,'0\.8\.0')).Count,([regex]::Matches($c,'0\.7\.0')).Count
}
# 期望：0.8.2 命中在所有页 >0（changelog 最多）；0.8.0 仅出现在 changelog 历史卡与 index 历史卡；
#       0.7.0 仅出现在 changelog 历史卡（不受 i18n 覆盖影响的静态区）+ compare/manual/security 若未纳入 E 类更新则保留
```
> 注：页面里 `0.7.0` 命中由 **i18n.js 运行后**才可见，纯 HTML 抓取抓不到 —— 残留扫描必须**分别在「原始 HTML」与「渲染后」两处做**（渲染后可用无头浏览器或人工切到繁/英各看一次）。

---

## 10. 阶段 J · GitHub / Gitee Release 与 tag

### J-1 分支与 tag（照 v0.8.1 红线：annotated + 作者 jmail-executor）

```powershell
cd B:\…\Jmail
git status --porcelain                     # 期望仅 4 个版本文件 + 本次 website/docs 改动
git add windows/src-tauri/tauri.conf.json core/Cargo.toml android/app/build.gradle.kts harmony/AppScope/app.json5 `
        website docs releases/v0.8.2
# 红线自查：不得 git add -f 任何 .so / reqpool / graft
git -c user.name="jmail-executor" -c user.email="jmail-executor@jmail.cn" tag -a v0.8.2 -m "Jmail v0.8.2"
git push origin main; git push origin v0.8.2
git push gitee  main; git push gitee  v0.8.2
# 回读
git ls-remote --tags origin v0.8.2
git ls-remote --tags gitee  v0.8.2       # 两个 SHA 必须相同
```

### J-2 GitHub Release（`gh` 未安装 → REST；需先注入 `GH_TOKEN`）

```powershell
$env:GH_TOKEN = '<GITHUB_PAT_WITH_repo_scope>'      # 仅当前会话；禁 setx / 禁入库
$h = @{ Authorization = "Bearer $env:GH_TOKEN"; Accept = 'application/vnd.github+json' }

# ① 建 Release（拿 id）
$body = @{ tag_name='v0.8.2'; name='Jmail v0.8.2'; body=(Get-Content releases\v0.8.2\RELEASE-NOTES.md -Raw -Encoding UTF8); draft=$false; prerelease=$false } | ConvertTo-Json -Depth 5
$rel = Invoke-RestMethod -Method Post -Uri 'https://api.github.com/repos/EasySSHCN/Jmail/releases' -Headers $h -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($body))
"release id = $($rel.id)"

# ② 上传 5 个资产（规范名，与归档一致；不要用 app-cn-*-release.apk 这种 gradle 原名）
$assets = 'Jmail-0.8.2.exe','Jmail-0.8.2-cn-arm64.apk','Jmail-0.8.2-cn-armv7.apk','Jmail-0.8.2-harmony-signed.hap','SHA256SUMS.txt'
foreach ($a in $assets) {
  $p = Join-Path 'releases\v0.8.2' $a
  $uri = "https://uploads.github.com/repos/EasySSHCN/Jmail/releases/$($rel.id)/assets?name=$a"
  $r = Invoke-RestMethod -Method Post -Uri $uri -Headers $h -ContentType 'application/octet-stream' -InFile $p
  "{0}  size={1}  state={2}" -f $r.name,$r.size,$r.state
}
```

### J-3 Gitee Release（需 `access_token`；当前**未配置**）

```powershell
$env:GITEE_TOKEN = '<GITEE_PRIVATE_TOKEN>'          # 仅当前会话
$T = $env:GITEE_TOKEN
# ① 建 Release（v0.8.2）
$form = @{ access_token=$T; tag_name='v0.8.2'; name='Jmail v0.8.2'; body=(Get-Content releases\v0.8.2\RELEASE-NOTES.md -Raw -Encoding UTF8); prerelease=$false }
$gr = curl.exe -s --max-time 60 -X POST 'https://gitee.com/api/v5/repos/easyssh/Jmail/releases' `
        --data-urlencode "access_token=$T" --data-urlencode "tag_name=v0.8.2" --data-urlencode "name=Jmail v0.8.2" `
        --data-urlencode "body@releases\v0.8.2\RELEASE-NOTES.md" | ConvertFrom-Json
"gitee release id = $($gr.id)"

# ② 逐资产上传（multipart）
foreach ($a in 'Jmail-0.8.2.exe','Jmail-0.8.2-cn-arm64.apk','Jmail-0.8.2-cn-armv7.apk','Jmail-0.8.2-harmony-signed.hap','SHA256SUMS.txt') {
  curl.exe -s --max-time 300 -X POST "https://gitee.com/api/v5/repos/easyssh/Jmail/releases/$($gr.id)/attach_files" `
    -F "access_token=$T" -F "file=@releases\v0.8.2\$a" | Out-Null
}
# ③ 回读
curl.exe -s --max-time 30 "https://gitee.com/api/v5/repos/easyssh/Jmail/releases/$($gr.id)" | ConvertFrom-Json | ForEach-Object { $_.assets.name }
```

### J-4 0.8.1 缺口处置（本次必须给口径）

- 现状：GitHub 有 v0.8.1（7 资产，但内容与归档不符）；**Gitee 无 v0.8.1**（最新 v0.8.0 `id=1437813`）。
- 建议（推荐 A）：
  - **A（推荐）**：只发 v0.8.2 一套规范资产，并在 RELEASE-NOTES 明写「v0.8.1 未在 Gitee 建 Release，其产物见官网 `/downloads/Jmail-0.8.1.*`（本次已补齐）与 `releases/v0.8.1/SHA256SUMS.txt`」。理由：避免用错产物建 Release（GitHub v0.8.1 的 7 个资产与归档不一致，二手补建会放大不一致）。
  - **B**：给 Gitee 补建 v0.8.1（用 `releases/v0.8.1/` 4 件套 + SUMS），同时**重建** GitHub v0.8.1 Release 资产为规范名。成本高，需删旧资产。
- 决策归 LEAD/LB；本 runbook 默认按 A 执行并留一句挂账。

---

## 11. 交付前自检（执行者用）

```powershell
# 本地四断言（部署前）
Select-String -Path website\update\latest.json -Pattern '"version":\s*"0\.8\.2"'
Select-String -Path website\downloads\SHA256SUMS -Pattern 'Jmail-0\.8\.2\.exe'
(Select-String -Path website\changelog.html -Pattern 'class="cl-entry"').Count   # 期望 14
Select-String -Path website\download.html -Pattern 'Jmail-0\.8\.1'               # 期望 0 命中
node --check website\assets\site.js
node --check website\assets\i18n.js
```

---

## 12. 风险与坑清单（逐条：现象 / 根因 / 规避）

### R-1 PS 5.1 编码：站点文件是 UTF-8 **无 BOM**，默认 `Get-Content` 会显示乱码，`Out-File` 会真损坏
- 现象：`Get-Content website\download.html` 出现 `涓嬭浇`；有人以为文件坏了。
- 实测：16 个页面 + `i18n.js` + `site-updates.json` + `latest.json` 全部 `VALID-UTF8`（`latest.json` 带 BOM，其余不带）。
- 规避：读用 `[IO.File]::ReadAllText($p, (New-Object System.Text.UTF8Encoding($false)))` 或 `Get-Content -Encoding UTF8`；写用 `[IO.File]::WriteAllText(...UTF8Encoding($false))`；**禁用 `Out-File` 默认编码**。含中文的 `.ps1` 必须带 BOM（本项目 5 个发布脚本实测均 `EF BB BF` ✅）。

### R-2 `push-release.ps1` 默认 `min_version = version` = 全员强制更新
- 现象：不传 `-MinVersion` 时 `min_version=0.8.2`，低于该线的所有客户端被强制升级（不可跳过）。
- 规避：**不要用它生成本次 latest.json**（或用 `-MinVersion 0.1.0`），并回读断言 `min_version == "0.1.0"`。

### R-3 两个 latest.json 生成器 `url` 口径打架
- `push-release.ps1`：`https://jmail.cn/update/<ver>/Jmail-<ver>.exe`（并把 exe 复制到 `website/update/<ver>/`、写 **BOM**）。
- `publish-v080-finalize.ps1`：`https://jmail.cn/downloads/Jmail-<ver>.exe`（无 BOM）。
- 现网/本地历史值都是 `/downloads/`。
- 规避：统一 `/downloads/`（§3），若跑过 `push-release.ps1` 必须改成 `/downloads/` 并删掉 `website/update/0.8.2/`。

### R-4 `SHA256SUMS` CRLF vs 预检 LF
- `publish-v080-finalize.ps1` 用 `` `r`n `` 写 SUMS；`deploy-v081.ps1` 预检明确 `SHA256SUMS contains CRLF, must be LF` → 直接 FAIL。
- 规避：统一用 §4 的 LF 生成器，并断言 `CRLF=0`。

### R-5 CRLF 批量替换静默 no-op（本项目已两次踩）
- `download.html` / `changelog.html` / `index.html` / `site.js` 是 **CRLF**；`i18n.js` / `sitemap.xml` / `SHA256SUMS` 是 **LF**。
- 规避：正则一律 `\r?\n` 容错；替换前后各打一次命中计数（替换后必须为 0 或等于预期写入数）；跨行匹配尤其危险。

### R-6 `Write-Host` 不走 stdout
- `deploy-v081.ps1` 的 `Log/Ok/Fail` 与末尾「线上 version/sha256/一致」三行全是 `Write-Host`（stream 6）。
- 规避：父脚本捕获用 `*>&1`（不是 `2>&1`）；机器判据用显式标记行（如 `VERDICT=PASS`），不要 match 自然语言句子。

### R-7 GitHub v0.8.1 资产与归档不是同一批产物
- 实测：`Jmail.exe` 22,224,896 B（归档 20,878,848 B）；APK 名为 `app-cn-*-release.apk` 且仅 5.5MB（release 25.7MB）；`SHA256SUMS` 仅 80 B。
- 规避：0.8.2 一律按规范名 + 归档文件上传（§10）；不要复用 v0.8.1 的资产清单。

### R-8 GitHub 443 抖动
- 实测：`github.com` 一次 12.3 s 超时（status=000）；Release 资产下载 `size_download=0`。`api.github.com` / `uploads.github.com` 可达。
- 规避：上传走 `uploads.github.com`（api 域），单资产失败**手工重试一次**（禁自动重试循环，AGENTS 发布纪律）；上传后用 API 逐资产核对 `size`。

### R-9 Gitee 需 `access_token`，且**缺 v0.8.1 Release**
- 实测未配置 token；Gitee 最新 Release = v0.8.0（id=1437813）。
- 规避：先注入 `GITEE_TOKEN`（仅会话）；按 §10.4-A 口径发布并在 notes 说明 0.8.1 归档位置；未认证 GET 有速率限制，回读别刷。

### R-10 `downloads/SHA256SUMS` 与目录不一致（当前已悬空）
- 实测：SUMS 写 0.8.1 四行，目录只有 0.8.0 四文件 → 任何人 `sha256sum -c` 必失败。
- 规避：先补齐 0.8.1/0.8.2 包体再生成 SUMS；生成器里 `if (-not (Test-Path)) { throw }` 防悬空行。

### R-11 changelog 游离 `<section id="v081">`（L55）
- 在 `</head>` 后、`<header>` 前、`main` 外 → 渲染位置错、不折叠、不分页、无三语/无 SHA。
- 规避：删除并按 §5 插入标准 `.cl-entry`；断言 `cl-entry` 计数 14 且 `section id="v081"` 为 0。

### R-12 i18n 运行时覆盖 HTML
- 字典里 `0.7.0` 命中 75 处（`cl.sub`/`cl.badge`/`dl.*`/`idx.badge.win` 等），HTML 写 0.8.2 也会被覆盖回 0.7.0。
- 规避：§7 逐键替换 + 三语齐改；上线后**切繁/英各验一次**。

### R-13 `site.js` 覆盖 `data-download` 的 href 与徽章
- `bindPlaceholderActions()` 会把三平台按钮 `href` 改成代码里的 `WIN_DL/APK_DL/HAP_DL`，并写 `download` 文件名与 `dl-sha` 徽章；`WIN_SHA` 目前是 **0.7.0 的 `c83328b1…`**。
- 规避：§6 已列 `site.js` 11 处 + 1 个 sha 必须同步；只改 HTML 会被 JS 改回去。

### R-14 版本历史改写风险
- `changelog.html` 12 张历史卡（v0.8.0…v0.1.1）与 `index.html` 历史卡、`i18n.js` 的 `cl.v0xx.*` 属 B 类。
- 规避：只新增，不复改；替换脚本按「只匹配 A 类行号/模式」执行，并在 diff 里逐张卡确认未变。

### R-15 `Last-Modified` ≠ 上线时间
- `scp -p`/`cp -a` 保留 mtime；HTTP `Last-Modified` 取自 mtime。
- 规避：断言上线用三线交叉：远端 `stat -c %z`（Change）+ 部署日志时间 + 内容哈希（§9-3）。

### R-16 升级入口无 `Cache-Control`
- 实测线上 `latest.json` 响应头无 `Cache-Control`（只有 ETag/Last-Modified）。
- 规避：本轮作为运维建议项提出（`no-cache, must-revalidate`）；不要自行改 nginx 配置（超出本 runbook 与只读范围）。

### R-17 发布脚本并发/自动重试
- 纪律：同一项目同一时刻只允许 1 个发布实例；失败**中止留痕**，人工确认后重跑一次；`release.ps1` 类脚本不得自动重试。
- 检查：`Get-CimInstance Win32_Process | ? CommandLine -match 'push-release|publish-v0' | Measure-Object` 必须 ≤1。

### R-18 `reqpool/` 机密
- 红线：不入库、不外泄、不写进任何对外文档/Release notes；写入只经 `pool-add.ps1`，回写只经 `pool-status-update.ps1`。
- 本报告全文未读取/未引用任何池条目正文；回写期间只需统计 `releaseVersion` 与状态计数（§9-9）。

### R-19 合规自检（docs/08 §7.3 第 4 步，失败即停）
- 需记录：①SDK 清单是否变更（影响 App 备案）②隐私政策版本同步（当前 v1.1）③软著/备案号（内测豁免，正式分发前必须恢复）④D-22 SDK 白名单比对。
- 写入 `releases/v0.8.2/COMPLIANCE-CHECK.md`（照 v0.8.0 结构）。

### R-20 版本号一致性（发布三端同源）
- `verify-version-sync.ps1` 只比 3 处（tauri.conf 为源）；Android `versionCode=80020`、鸿蒙 `versionCode=11` 需人工确认递增；`dumpsys`/`bm dump`/exe 属性三端回读 = 0.8.2。

### R-21 产物脱敏
- 必须用 `desensitize-exe.ps1` 后的 exe 发布（否则 vendored OpenSSL 的 `OPENSSLDIR` 与 Rust panic 路径泄漏本机绝对路径）。发布/线上校验一律用脱敏后哈希（v0.8.1 已有明文先例：`buildOutputSha256` ≠ 发布 sha）。

### R-22 不要跑整站上传
- `push-website.ps1` 全量模式会上传 `website/` **全部文件**（仅排除 `DEPLOY-UPDATE.md`），包括 `parts/`、`admin.html`、`*-admin.js`、`api/`（本地为服务器专属镜像）。
- 规避：本次用 §8 的**文件白名单暂存 + scp**，不要 `push-website.ps1` 全量。若必须用它：`-UpdateOnly` 且仅切清单。

---

## 13. 交回 LEAD 的决策点（执行前需明确，否则按默认值执行）

| # | 决策 | 默认（未回复时） |
|---|---|---|
| D1 | 0.8.1 的 Gitee Release 补建 or 只在 notes 说明 | §10.4 **A**（只发 0.8.2 + notes 说明） |
| D2 | E 类陈旧引用（`security.html` / `compare.html` / `manual.html` / `ct.s2a`）是否更新到 0.8.2 | **更新**（否则手册/对比表仍写 0.7.0） |
| D3 | `downloads/` 是否补齐 0.8.1 四件套 | **补齐**（修线上 404 + 支撑 changelog 直链） |
| D4 | 0.8.0 包是否保留 | **保留**（stable 全量保留，删则历史卡 404） |
| D5 | `signature` 缺失是否可接受发版 | **置空发版并在 DELIVERY/notes 明写**（客户端「无签名即拒绝」语义照旧） |
| D6 | `assets/data/site-updates.json`（后台更新记录）是否同步 | **本轮跳过，挂账**（该文件需整体重排，风险高于收益） |

---

## 14. 本报告的证据索引（可复算）

| 证据 | 来源 |
|---|---|
| 版本四处 = 0.8.2 | `scripts\verify-version-sync.ps1` 实跑输出 |
| 工作树仅 4 文件脏 | `git status --porcelain`（计数 4）+ `git diff --stat` |
| 0.8.2 产物不存在 | `releases/` 目录列表（最新 v0.8.1）；`dist\windows\Jmail.exe` 20,878,848 B = v0.8.1 同字节 |
| 线上仍 0.8.0 / 0.8.1 404 | `curl https://jmail.cn/update/latest.json`（version=0.8.0, `Last-Modified: Fri, 11 Dec 2026 08:51:27 GMT`）；`curl -o NUL -w %{http_code}` → `404` |
| 线上 changelog/download 无 0.8.1 | 抓取后正则计数：`hits_0.8.1=0` |
| GitHub v0.8.1 = 7 资产（内容不符） | `api.github.com/repos/EasySSHCN/Jmail/releases/tags/v0.8.1`（id=478896506） |
| Gitee 缺 v0.8.1 | `gitee.com/api/v5/repos/easyssh/Jmail/releases?per_page=100` → 8 条，末条 v0.8.0（id=1437813） |
| 凭据/工具缺失 | `Get-Command gh|minisign` 空；`$env:GH_TOKEN/GITEE_TOKEN/MINISIGN_*/JMAIL_FTP_*` 均空；fleet 密钥存在 |
| 站点文件 UTF-8 无 BOM | 逐文件 `UTF8Encoding($false,$true).GetString()` 严格解码成功；BOM 探测仅 `latest.json` 为 True |
| footer/header 与 parts 一致 | 逐页正则提取 + 空白归一比较：16/16 header 相同；15/16 footer 相同（唯一例外 `download.html`，含 12 处 `Jmail-0.8.1`） |
| i18n 覆盖机制 | `assets/i18n.js` apply()：`[data-i18n]→textContent`、`[data-i18n-doc]→document.title` |
| 分页选择器 | `changelog.html` L440 `querySelectorAll("main section .cl-entry")` |
