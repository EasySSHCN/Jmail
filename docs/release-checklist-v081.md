# Jmail v0.8.1 发布执行清单

> 前置：全量测试绿 → 三端产物重打 → 自复审通过 → LEAD 派审核通过 → **方可执行本清单**。
> 每条都有"回读判据"，不靠印象。

## 0. 发版前门禁（缺一不发）

| # | 门禁 | 判据 | 状态 |
|---|---|---|---|
| 0.1 | core 全量测试 | `cargo test --workspace` 全绿（0 FAIL） | ⏳ |
| 0.2 | 五个新测试 | r026(3) / r027(2) / r028(1) / r030(3) / r034(3) 全 PASS | ⏳ |
| 0.3 | 矩阵门禁 | `verify-mobile-matrix.ps1` = 42/42 PASS | ✅（上一轮） |
| 0.4 | 版本同步 | `verify-version-sync.ps1` = `[PASS] 四处版本一致：0.8.1` | ✅ |
| 0.5 | 自复审 | `docs/self-review-v081.md` 四维度全 ≥3 | ⏳ |
| 0.6 | LEAD 审核 | LEAD 指定审核子代理通过 | ⏳ |

## 1. 重打三端产物（版本号变更 + 无障碍加固 + v10 迁移都需重打）

```
# 1.1 Android（版本 80010 / 0.8.1）
cd android && .\gradlew.bat :app:clean :app:assembleCnRelease

# 1.2 鸿蒙（versionCode 10 / 0.8.1）
cd harmony/rust && （用 R-036 配方重建 so：thin LTO + 8.3 短路径 + 预编译 OpenSSL）
cd harmony && hvigorw assembleHap --mode module -p product=default

# 1.3 Windows
scripts\build-windows.ps1 -SkipTests
```

**回读**：三个产物各自的 `sha256 / bytes / mtime`，写入 `docs/build-manifest-v0.8.1.json`。

## 2. 产物一致性（发版前必查）

| 产物 | 判据 |
|---|---|
| APK arm64 | APK 内 `lib/arm64-v8a/libjmail_api.so` ≡ `jniLibs/arm64-v8a/` 逐字节 |
| APK armv7 | 同上 |
| HAP | HAP 内 `libs/arm64-v8a/libjmail_core_ohos.so` ≡ `stripped_native_libs/` 逐字节；且 `stripped mtime > 源 so mtime > records.rs mtime` |
| 三端版本 | 均为 0.8.1（`dumpsys` / `bm dump` / exe 属性） |

## 3. 真机判据（关账项）

| 通道 | 判据 | 状态 |
|---|---|---|
| CH-A | ①无障碍：`dump` 中「设置」tab **非零 bounds** 且能进设置页 ②`imapHost=null` 回归 ③crash 0 行 | ⏳ 需窗口 |
| CH-B | ①冷启无 panic（**已 PASS**）②F-37 语言菜单连开两次 ③F-38 通知开关椭圆滑拨 | ①✅ ②③⏳ |

**收尾第 4 步（新规）**：`pm list packages | grep jmail` / `bm dump -a | grep jmail` **必须只命中一个包**。

## 4. 发布落位

```
# 4.1 归档
releases/v0.8.1/{exe, apk×2, hap, SHA256SUMS.txt, BUILD-MANIFEST.md, RELEASE-NOTES.md}

# 4.2 官网
website/download.html / changelog.html / update/latest.json / downloads/SHA256SUMS

# 4.3 双仓
git tag -a v0.8.1 -m "..."（annotated，作者 jmail-executor）
git push origin main && git push origin v0.8.1
git push gitee  main && git push gitee  v0.8.1

# 4.4 Release
GitHub Release + Gitee Release，各挂 5 个资产
```

**回读**：GitHub/Gitee 的 tag SHA 一致；官网 `latest.json` 内 version=0.8.1 且 hash 与新产物一致；线上 `sha256sum -c` 通过（LF 行尾）。

## 5. 池与文档回写

| 项 | 动作 |
|---|---|
| 需求池 | 本版涉及条目 `releaseVersion=0.8.1`；R-036 已 `完成发布`；保留 4 条"记录" |
| `docs/release-notes-v081.md` | 两数（M2 88.5%/96.2%、M3 77.8%/81.5%）+ 范围内未完成项 + B 档缺件 + 未取证项单列 |
| `docs/build-manifest-v0.8.1.json` | 三端完整 hash + strip 同源证据 |
| `coord/inbox/Jmail.md` | 发布结果一行（版本/时间/产物 hash 前缀/是否上线） |

## 6. 红线（发版时逐条确认）

- [ ] 鸿蒙 `bundleName` 仍为 `com.jmail.app`（未重签 `cn.jmail.app`，已在 notes 明示）
- [ ] 未把"代码级验证"写成"真机通过"
- [ ] 未把"可用率"单独报而不报"完成率"
- [ ] 未用 `git add -f` 提交 `.so`（`.gitignore` 有意排除）
- [ ] tag 用 annotated，作者 `jmail-executor`（不用 `lead`）
- [ ] 未 squash 提交历史
---

## 7. 发布后回执四项（LEAD 2026-12-12 指定，缺一不可）

发版完成后，回执必须逐项贴**实测值**，不接受"已完成"这类描述：

| # | 项 | 必须贴什么 |
|---|---|---|
| ① | **三端产物哈希** | 4 个产物的 sha256 完整值 + 字节数 + mtime（APK×2 / HAP / exe） |
| ② | **线上四文件回读** | `website/update/latest.json`（version + sha256）、`website/downloads/SHA256SUMS`（`sha256sum -c` 结果）、`download.html` / `changelog.html`（是否已含 0.8.1 字样）—— 贴回读命令输出 |
| ③ | **双仓 tag / Release id** | `git ls-remote` 两仓 tag SHA（须相同）；GitHub Release id + Gitee Release id + 各自资产数 |
| ④ | **池回写条数** | 本版涉及条目数、`releaseVersion=0.8.1` 命中数、4 条 `已开发未发布` 是否仍未被误标为完成 |

### 校验命令（复制即用）
```powershell
# ① 产物
Get-ChildItem releases/v0.8.1/*.{exe,apk,hap} | ForEach-Object { "$($_.Name) $($_.Length) $((Get-FileHash $_.FullName).Hash.ToLower())" }
# ② 线上
Get-Content website/update/latest.json -Raw | ConvertFrom-Json | Select-Object version,sha256
cd website/downloads && sha256sum -c SHA256SUMS
Select-String -Path website/download.html,website/changelog.html -Pattern '0\.8\.1'
# ③ 双仓
git ls-remote --tags origin v0.8.1; git ls-remote --tags gitee v0.8.1
# ④ 池
$p = Get-Content reqpool/requirements-pool.json -Raw -Encoding UTF8 | ConvertFrom-Json
@($p.items | Where-Object { $_.releaseVersion -eq '0.8.1' }).Count
@($p.items | Where-Object { $_.status -eq '已开发未发布' }).Count
```