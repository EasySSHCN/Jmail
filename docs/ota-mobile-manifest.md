# 移动端 OTA 清单规范（`/ota/mobile/manifest.json` + `.sig`）

> 适用：Jmail 0.8.20+ 移动端（Android / HarmonyOS）OTA 清单。M1 交付：schema 规范 + 签名/发布/回读脚本 + core raw Ed25519 验签 FFI。
> 依据：`docs/ota-release-checklist-0820.md`（项目协调 2026-12-19 21:27 评审结论③：沿用现有 minisign raw Ed25519；`.sig`=64B raw；schema 带 `mobile`/`purpose` 防混用）、工作区根 `docs/六项目手机端OTA方案-20261219.md` §2.1/§2.2、`docs/08-engineering-release.md` §7.3.2 发布硬序。
> Windows `latest.json` / `latest-harmony.json` 继续走原有 minisign 容器（签 canonical）链，**本规范不改动、不混用**。

## 1. 位置与文件

| 渠道 | 清单 URL（相对官网根） | 本地生成目录（默认） |
|---|---|---|
| stable | `https://jmail.cn/ota/mobile/manifest.json` + `manifest.json.sig` | `website/ota/mobile/` |
| beta | `https://jmail.cn/ota/mobile/beta/manifest.json` + `manifest.json.sig` | `website/ota/mobile/beta/` |

- `manifest.json`：UTF-8 JSON（无 BOM、无 `\r`、末尾一个 LF），由脚本 `json.dumps(ensure_ascii=False, indent=2)` 稳定生成。客户端验签对象是 **HTTP 响应体的精确字节**（解压/去 chunked 后的实体字节），不做 canonical JSON、不做空白/换行归一。
- `manifest.json.sig`：**恰好 64 字节**的 raw Ed25519 签名（二进制），直接对 `manifest.json` 的上述精确字节签名。
- 两个文件都必须带 `Cache-Control: no-cache`（建议 `no-cache, must-revalidate`；`verify-online` 硬校验，缺头 FAIL）。`Content-Type` 建议 `application/json; charset=utf-8` 与 `application/octet-stream`；服务器不得改写/转码/加 BOM/做 CRLF 转换。不要在 JSON 前后追加注释或脚本。
- beta 渠道客户端（设置内开启 beta 后）读取 `/ota/mobile/beta/manifest.json`；stable 读取 `/ota/mobile/manifest.json`。两份清单各自独立签名，`channel` 字段必须与所在路径渠道一致。

## 2. 签名格式与公钥（fail-closed）

- 签名算法：**纯 raw Ed25519 over `manifest.json` 原始字节**（RFC 8032；无 prehash、无 BLAKE2b）。
- 密钥：**沿用现有生产 minisign 密钥**（项目协调 评审结论③，不新建钥）。
  - 公钥（32 字节 raw，hex）：`dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87`
  - minisign key id：`D6C93E94CE554EC2`（公钥文件 `secrets-vault/jmail/minisign/minisign.pub`，不入库）。
- 生成（唯一路径，`scripts/ota-mobile-manifest.py build`）：
  1. 组装清单对象 → `json.dumps(ensure_ascii=False, indent=2) + "\n"` → UTF-8 字节（即被签字节）；
  2. `minisign -S -l -s minisign.key -m manifest.json -x manifest.json.minisig`（**必须 `-l` legacy**；口令只经 stdin）；
  3. 解 `.minisig` 第 2 行 base64（74B = 2B 算法 `Ed` + 8B keyid + 64B 签名），**断言算法字节 == `Ed`**（遇到 prehashed `ED` 直接失败），断言 keyid 与公钥 keyid 一致，取后 64B 写入 `manifest.json.sig`；
  4. 双自验：Python raw Ed25519 直接验证 + `minisign -V -p minisign.pub`；再落盘回读字节、验签、schema —— 任一失败非零退出。
- 客户端验签：用内置 32B raw 公钥对 `manifest.json` 响应字节与 64B `.sig` 做 Ed25519 验签；**先验签，后解析 JSON**；长度不为 64/32、弱公钥（全零/单位元）、验签失败一律中止，不得继续解析/下载。
- 轮转窗口：`manifest.json` 与 `.sig` 分开取；若取到不同版本导致验签失败，客户端可**重新拉取一次**（两件都重取）并再次验签；仍失败则 fail-closed 报错，不得忽略签名或沿用旧结果。发布方上传顺序：**先 `.sig` 后 `manifest.json`**（切换点在 manifest 落位；窗口内客户端只会验签失败并重试，不会接受错配）。
- 密钥轮转未在本版实现（评审结论③沿用现钥）；将来轮转需发版内置新公钥（可保留 prev 槽）并同步发布脚本默认公钥常量。

## 3. 清单 schema

`SCHEMA = "jmail.ota.mobile/1"`，`PURPOSE = "ota-mobile-manifest"`。

```json
{
  "schema": "jmail.ota.mobile/1",
  "mobile": { "schema": "jmail.ota.mobile/1", "channel": "stable" },
  "purpose": "ota-mobile-manifest",
  "channel": "stable",
  "generatedAt": "2026-12-20T08:00:00+08:00",
  "platforms": {
    "android": {
      "appId": "cn.jmail.app",
      "variants": [
        {
          "abi": "arm64-v8a",
          "version": "0.8.20",
          "versionCode": 80200,
          "url": "https://jmail.cn/downloads/Jmail-0.8.20-cn-arm64.apk",
          "sha256": "<64 hex 小写，APK 整文件 SHA-256>",
          "size": 26044887,
          "minSdk": 29,
          "channel": "stable",
          "minVersion": "0.8.20",
          "notes": "更新说明（中文/emoji 原样，JSON 转义交给 json.dumps）",
          "publishedAt": "2026-12-20T08:00:00+08:00",
          "rolloutPercent": 100
        }
      ]
    },
    "harmony": {
      "appId": "com.jmail.app",
      "variants": [
        {
          "version": "0.8.20",
          "versionCode": 33,
          "url": "https://jmail.cn/downloads/Jmail-0.8.20-harmony-signed.hap",
          "sha256": "<64 hex 小写，HAP 整文件 SHA-256>",
          "size": 21990632,
          "api": 12,
          "channel": "stable",
          "minVersion": "0.8.20",
          "notes": "更新说明",
          "publishedAt": "2026-12-20T08:00:00+08:00",
          "rolloutPercent": 100
        }
      ]
    }
  }
}
```

### 3.1 顶层字段（字段集固定，不允许多/少；未知字段 → schema 失败）

| 字段 | 类型 | 说明 |
|---|---|---|
| `schema` | string | 固定 `"jmail.ota.mobile/1"` |
| `mobile` | object | 固定 `{"schema": "jmail.ota.mobile/1", "channel": "stable"\|"beta"}`；`mobile.schema` 与顶层 `schema` 相同、`mobile.channel` 与顶层 `channel` 相同 |
| `purpose` | string | 固定 `"ota-mobile-manifest"` |
| `channel` | string | `stable` / `beta`；必须等于所在清单路径的渠道 |
| `generatedAt` | string | ISO8601 **带时区**（生成时刻，脚本默认当前 +08:00） |
| `platforms` | object | 非空；键只能是 `android` / `harmony`（某平台本次无产物时可缺省该键，客户端视为「该平台无更新」；不得用空 variants 表示） |

**防与 Windows `latest.json` 混用**：`latest.json` 顶层为 `version/pub_date/notes/min_version/url/sha256/signature`，无 `schema`/`mobile`/`purpose`。移动端校验器必须先要求 `schema == "jmail.ota.mobile/1"`、`purpose == "ota-mobile-manifest"`、`mobile` 域存在，并**显式拒绝**含 `signature` / `pub_date` / `min_version` / `$comment` 任一键的清单（脚本校验器已实现）。客户端**不得**再读 `/update/latest.json` 比版本（M2 起 Android 关于页改为消费本清单）。

### 3.2 `platforms.android`

`{ "appId": "cn.jmail.app", "variants": [...] }`；`variants` 非空，按 `abi` 唯一（`arm64-v8a`、`armeabi-v7a`）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `abi` | string | `arm64-v8a` / `armeabi-v7a`（与 APK 实际 ABI 一致） |
| `version` | string | 发布版本（如 `0.8.20`；**不含** flavor 后缀 `-cn`/`-global`；所有 variant 的 version 必须一致）；与 `versionCode` 一起用于展示与 `minVersion` 口径 |
| `versionCode` | int>0 | Android versionCode（0.8.20 起 release 基线：0.8.19=80190 → 0.8.20=80200；**严格递增**，客户端要求 `variant.versionCode > 当前已安装 versionCode`） |
| `url` | string | 必须 `https`，host ∈ `jmail.cn`/`www.jmail.cn`/`jmail.vip`/`www.jmail.vip`，路径以 `.apk` 结尾；当前为 `/downloads/<文件名>` 直链（免 token） |
| `sha256` | string | 64 位**小写** hex，APK 整文件 SHA-256 |
| `size` | int>0 | APK 字节数 |
| `minSdk` | int>0 | APK 支持的最低 Android SDK（0.8.20 基线 = 29；设备 SDK < minSdk 的 variant 不选） |
| `channel` | string | 必须等于清单 `channel` |
| `minVersion` | string | **允许直接升级的最低当前版本**（发布版本口径，如 `0.8.21` 清单可设 `0.8.20`）。当前版本 < `minVersion` ⇒ 阻断自动升级，提示用户到官网手动下载；缺省（脚本）= 本次 `version`，即默认不允许更老版本直接升。版本号比较建议按 `versionCode` 语义（`minVersion` 仅作展示/兜底；实现方需与 `version` 对齐） |
| `notes` | string | 更新说明（可为空串；非空字符串） |
| `publishedAt` | string | ISO8601 带时区（本 variant 发布时刻） |
| `rolloutPercent` | int 0..100 | 灰度比例；0 = 暂停下发，100 = 全量。桶算法属 M4（建议安装 ID 哈希取桶），M1 客户端可把 `<100` 视为「按实现方灰度规则放量」；不满足灰度条件的设备提示“暂无更新”而非“已是最新”需按 M4 口径 |

### 3.3 `platforms.harmony`

`{ "appId": "com.jmail.app", "variants": [...] }`；`variants` 非空，按 `versionCode` 唯一。

| 字段 | 类型 | 说明 |
|---|---|---|
| `version` | string | 发布版本（如 `0.8.20`；**不含**端后缀；所有 variant 一致） |
| `versionCode` | int>0 | Harmony versionCode（**独立序列**：0.8.19=32 → 0.8.20=33；不受 Android 80190/80200 口径影响；严格递增） |
| `url` | string | 必须 `https`、host 白名单同上、路径以 `.hap` 结尾（Harmony 0.8.20 M3b 起用于应用内下载；失败/兜底仍可指向官网下载页） |
| `sha256` | string | 64 位小写 hex，HAP 整文件 SHA-256 |
| `size` | int>0 | HAP 字节数 |
| `api` | int>0 | 运行所需的最低兼容 API（`compatibleSdkVersion` 口径；0.8.20 基线 = 12；设备 API < api 则该 variant 不可用） |
| `channel` | string | 必须等于清单 `channel` |
| `minVersion` | string | 同 Android：允许直接升级的最低当前版本；缺省 = 本次 `version` |
| `notes` | string | 更新说明 |
| `publishedAt` | string | ISO8601 带时区 |
| `rolloutPercent` | int 0..100 | 灰度比例（同 Android） |

## 4. 客户端校验顺序（Android / Harmony 共用；任一不满足 fail-closed）

1. 选渠道路径（stable/beta）→ 拉 `manifest.json` 与 `manifest.json.sig`（`Cache-Control: no-cache`；限定最大体积，如 manifest ≤ 512 KiB、sig 必须 64B）。
2. **先 raw 验签**：内置公钥 32B + `sig` 64B + `manifest.json` 原始字节 → core `verifyOtaSignature`；失败 → 重新拉取一次两件再验；仍失败 → 中止，展示“更新检查失败/签名校验失败”（**不得显示“已是最新”**）。
3. 解析 JSON → 校验 §3（`schema` / `mobile` / `purpose` / `channel` / 字段集 / 类型 / URL 白名单 / `.apk`/`.hap` 后缀 / sha256 格式 / 平台 appId）。
4. 选 variant：平台 appId 匹配本应用包名；Android 选 `abi` == 本机主 ABI（无匹配且非 arm64 设备 → 提示官网）；`minSdk` ≤ 设备 SDK；`api` ≤ 设备 API；`channel` == 当前渠道；`versionCode` > 当前已安装 versionCode；当前版本 ≥ `minVersion`（否则提示官网手动升级）；`rolloutPercent` 灰度（M4 桶算法）。
5. 下载（Harmony 0.8.20 M3b 起 `request.agent` 应用内下载；Android 应用内下载）→ 核对字节数 `size` 与整文件 `sha256` → Android 再核对 APK 包名/versionCode/签名证书 SHA-256 == `613272222baff00b5d555240d8fd9a2fe8ba71bb1d32052e961497c9024a7be0`（release key，见 `ota-release-checklist-0820.md`）→ Android 交系统安装器；Harmony 校验通过后 `DocumentViewPicker` 保存 → `viewData` best-effort/系统文件管理引导（普通应用不能代码安装）。
6. 任一失败：不安装、明示原因；不做自动降级。

> 0.8.20 起 Android 切 release key（0.8.19 及更早为 debug 签名）：首次从 ≤0.8.19 直接覆盖安装会被系统拒绝；旧版客户端读不到本清单，需提示「导出备份→卸载→重装 0.8.20」。Harmony 0.8.19 及更早无 OTA 逻辑，需官网下载；当前 0.8.20 HAP 为 debug profile（普通设备安装受限），普通用户需通过系统文件管理/系统确认安装（应用不能代码安装）。M2 OTA 回归基线 = **0.8.20 release → 0.8.21 候选**。

## 5. 生成 / 校验脚本（`scripts/ota-mobile-manifest.py`）

依赖：Python 3.10+、现有 `minisign.exe`（`core/.tools/minisign/minisign-win64/minisign.exe`）、Python 包 `cryptography`（或 `PyNaCl`）用于 raw Ed25519 自验/回读。**脚本不执行上传**；口令只从 `secrets-vault/jmail/minisign/MINISIGN_PASSWORD` 读入并只经 stdin 传给 minisign（不打印、不落盘）。默认公钥必须是生产公钥（硬校验 hex）；本地测试用 `--allow-non-production-key`（生产发布禁止）。

### 5.1 build（生成 + 签名 + 自验 + 落盘回读）

```powershell
# 0.8.20 stable（产物齐全后；--releases 可给多个目录，自动按 Jmail-0.8.20-*.apk / *harmony-signed.hap 找）
python scripts\ota-mobile-manifest.py build `
  --version 0.8.20 `
  --android-version-code 80200 --harmony-version-code 33 `
  --releases releases\v0.8.20 --releases releases\v0.8.20-harmony `
  --channel stable `
  --notes-file evidence\release-0820\notes.txt `
  --min-version 0.8.20 --min-sdk 29 --api 12 --rollout-percent 100

# 也可以显式传产物
python scripts\ota-mobile-manifest.py build --version 0.8.20 `
  --android-version-code 80200 --harmony-version-code 33 `
  --apk64 releases\v0.8.20\Jmail-0.8.20-cn-arm64.apk `
  --apkv7 releases\v0.8.20\Jmail-0.8.20-cn-armv7.apk `
  --hap releases\v0.8.20-harmony\Jmail-0.8.20-harmony-signed.hap `
  --notes "更新说明..." --channel beta

# 本地测试（非生产测试钥；输出到临时目录）
python scripts\ota-mobile-manifest.py build ... --out-dir tmp\ota-test `
  --secret-key tmp\test.key --pubkey-file tmp\test.pub --password-file tmp\empty.pw --allow-non-production-key
```

- 默认输出：stable → `website/ota/mobile/manifest.json`+`.sig`；beta → `website/ota/mobile/beta/manifest.json`+`.sig`；可用 `--out-dir` 覆盖（写入 `manifest.json.tmp`/`manifest.json.sig.tmp` 后 `replace` 原子落位）。
- 关键参数：`--android-version-code`（有 APK 时必填）、`--harmony-version-code`（有 HAP 时必填）、`--min-version`（缺省=本次 version）、`--min-sdk`（缺省 29）、`--api`（缺省 12）、`--rollout-percent`（缺省 100）、`--published-at`/`--generated-at`（缺省当前 +08:00）、`--downloads-base`（缺省 `https://jmail.cn/downloads`）。
- 退出 0 且 stdout 含 `OTA-MANIFEST-BUILD-RESULT=PASS`、`MANIFEST_SHA256=`、`SIG_SHA256=`、`BYTES=`；任何失败非零退出并打印 `OTA-MANIFEST-RESULT=FAIL`。

### 5.2 verify-local（本地 raw 验签 + schema）

```powershell
python scripts\ota-mobile-manifest.py verify-local --manifest website\ota\mobile\manifest.json --channel stable
# 测试钥：--pubkey-file tmp\test.pub（或 --pubkey-hex <64hex>）
```
PASS 标记：`OTA-MANIFEST-VERIFY-LOCAL-RESULT=PASS`。

### 5.3 verify-artifacts（切清单前，线上产物回读）

```powershell
python scripts\ota-mobile-manifest.py verify-artifacts --manifest website\ota\mobile\manifest.json --channel stable
```
对每个 variant：`HEAD` 200 且 `Content-Length == size`；`GET` 200 流式全量校验字节数 == `size`、sha256 == `sha256`。全部 PASS 才输出 `OTA-MANIFEST-ARTIFACTS-RESULT=PASS`；任一失败非零退出。**必须在切清单之前运行**（发布硬序 H1/H2）。

### 5.4 verify-online（上传后回读）

```powershell
python scripts\ota-mobile-manifest.py verify-online --channel stable --local-dir website\ota\mobile
# beta: --channel beta --local-dir website\ota\mobile\beta
```
- GET `https://jmail.cn/ota/mobile/manifest.json` 与 `.sig`（`Cache-Control: no-cache`、`Pragma: no-cache` 请求头）；校验响应 `Cache-Control` 含 `no-cache`（缺头 FAIL，排障才用 `--allow-missing-no-cache`）。
- 断言 `.sig` 恰 64B → **raw 验签**（先于 JSON 解析）→ schema/渠道校验 → 如给 `--local-dir` 则与本地 `manifest.json`/`.sig` **逐字节一致** → 再跑全部 variant 的产物回读（同 verify-artifacts）。
- PASS 标记：`OTA-MANIFEST-ONLINE-RESULT=PASS channel=<ch> variants=N`；任一失败非零退出。
- `--base-url`（缺省 `https://jmail.cn`）与 `--fetch-base` 仅供本地/预发验证（本地 HTTP 服务器）；**正式发布门禁不得用 `--fetch-base`**。测试钥用 `--pubkey-file/--pubkey-hex`。

### 5.5 发布硬序（`docs/08-engineering-release.md` §7.3.2；不可颠倒）

1. 构造并落档产物（APK arm64/armv7、HAP…）→ `build` 生成清单到 `website/ota/mobile[/beta]/`（本地自验 PASS）。
2. 上传**全部产物**到 `/downloads/`。
3. 跑 `verify-artifacts`（默认生产地址，无 `--fetch-base`）：**实测线上产物 URL HEAD 200 + GET 200 + size + sha256 全对齐 → PASS**。
4. 只有第 3 步 PASS 才上传清单：先上传 `manifest.json.sig`，再上传 `manifest.json`（切换点；记录时刻）。旧清单备份保留（回滚=恢复上一份已签名清单+对应产物，不做客户端降级）。
5. 跑 `verify-online --local-dir ...`：线上清单 raw 验签 + schema + 与本地字节一致 + 产物回读全 PASS；回执逐项写 URL / HTTP 状态 / 远端 sha256 / 一致性 / 切换前后时刻。
6. 任一步失败即停：不得先切清单再补产物；不得跳过验签。

> 服务器配置待办（发布前完成）：`/ota/` 路径需 `Cache-Control: no-cache`（manifest 与 .sig）；`/ota/mobile/` 静态文件随 `website/` 同步；不要对 `.sig` 做 gzip 外的任何改写。`verify-online` 会硬校验 `no-cache`。

## 6. core 验签 FFI（Android / Harmony 共用）

实现：`core/crates/jmail-api/src/ota.rs`（纯函数 + 单测）+ `core/crates/jmail-api/src/lib.rs` 根级导出：

```rust
// 根级纯函数（Harmony NAPI 桥 / 单测直接调用）
pub fn verify_ota_signature(data: Vec<u8>, sig: Vec<u8>, pubkey: Vec<u8>) -> bool;
pub fn ota_mobile_public_key() -> Vec<u8>; // 32B raw，生产公钥
// UniFFI 导出（Android）：JmailCore 实例方法
#[uniffi::export] impl JmailCore {
    pub fn verify_ota_signature(&self, data: Vec<u8>, sig: Vec<u8>, pubkey: Vec<u8>) -> bool;
    pub fn ota_mobile_public_key(&self) -> Vec<u8>;
}
```
- `ring::signature::UnparsedPublicKey::new(&ED25519, pubkey).verify(data, sig)`；长度不为 64/32、弱公钥（全零/单位元）、验签失败 → `false`。不 panic、不联网、不解析 JSON、无副作用（Android 侧经已有 `JmailCore` 实例调用；Harmony NAPI 直接用根级函数、无需 init）。
- **`pubkey` 必须是 App 内置可信常量**（`otaMobilePublicKey()` / core 内置），禁止从网络/清单/URL 参数取公钥；`verify_ota_signature` 的 `pubkey` 参数保留是为了测试向量与规则测试，生产调用直接传 `otaMobilePublicKey()`。
- ring 实测注意：`ED25519` 不拒绝小阶公钥（全零公钥+全零签名对部分消息可通过），因此 `ota.rs` 显式拒绝全零与 `01 00..00` 两个平凡弱公钥；单测 `tampering_and_bad_lengths_return_false` 覆盖。

### 6.1 Android（UniFFI → Kotlin）

绑定已重生成入库：`core/bindings/android/uniffi/jmail_api/jmail_api.kt`（`JmailCore` 成员方法 `verifyOtaSignature(data: ByteArray, sig: ByteArray, pubkey: ByteArray): Boolean` 与 `otaMobilePublicKey(): ByteArray`）：

```kotlin
// manifestBytes / sigBytes 必须是响应原始字节（ByteArray），不得解析后再序列化
val ok: Boolean = core.verifyOtaSignature(manifestBytes, sigBytes, core.otaMobilePublicKey())
if (!ok) { /* fail-closed：中止，不解析 JSON */ }
// M2 Android OtaSignature.verify(core, data, sig, OtaLogic.hexToBytes(OTA_PUBKEY_HEX)) 的反射候选名
// "verifyOtaSignature" 即生成的方法名（3×ByteArray → Boolean，非 suspend）。
```
- 绑定生成（新增/改动 `#[uniffi::export]` 后必须重生成并入库，CI 校验同步）：
  ```powershell
  cd core
  cargo build --offline -p jmail-api --lib
  cargo run --offline -p jmail-api --bin uniffi-bindgen -- generate `
    --library target/debug/jmail_api.dll --language kotlin --out-dir bindings/android
  ```
  （`docs/05-android.md` §3.1 同口径；ktlint 缺失只告警不影响生成。**注意**：本次重生成同时带入了此前已入库源码但绑定未同步的既有漂移——`FolderRecord` 新增 `delimiter/isSelectable/isNoInferiors`、`SpecialUse` 新增 `ALL/FLAGGED/IMPORTANT`、`jmail_model` 对应字段——属源码↔绑定同步修正，非 OTA 改动引入。）
- Android 端 native so（`libjmail_api.so`）需按常规由 `scripts/build-android.ps1` 重编，确保含 `verify_ota_signature` 符号；M1 不产包。

### 6.2 Harmony（NAPI 桥）

Harmony 不走 UniFFI，按现有许可码验签写法新增 NAPI 导出（`harmony/rust/jmail-core-ohos/src/api.rs` / `src/lib.rs`）：
- NAPI：`verifyOtaSignature(dataB64: string, sigB64: string, pubkeyB64: string) => Promise<boolean>`（标准 base64 桥，同 `applyRevokeManifest`；`pubkeyB64` 空串 = core 内置生产公钥；长度不符/验签失败 resolve `false`，base64 非法 reject）。
- `.d.ts`：`harmony/entry/src/main/ets/commons/core/libjmail_core_ohos.d.ts` 已同步声明。
- ArkTS 包装：`JmailRepository.verifyOtaSignature(data: Uint8Array, sig: Uint8Array, pubkey?: Uint8Array): Promise<boolean>`（省略 pubkey 即内置公钥）：
  ```ts
  const ok = await JmailRepository.verifyOtaSignature(manifestBytes, sigBytes);
  ```
- **需重建 so 后 ArkTS 运行时才有该符号**：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-core-ohos.ps1`（cargo → `harmony/entry/libs/arm64-v8a/libjmail_core_ohos.so`），随 HAP 构建带出；M1 只改源码/d.ts/包装，**未重编 so**（见待办）。M3 接入前须完成重建与真机/模拟器回归。

## 7. 测试与证据（M1）

```powershell
# Python 单测（12 用例：build/verify-local/schema/verify-artifacts/verify-online/beta/篡改/404/no-cache/字节不一致）
cd Jmail
python -m unittest discover -s scripts\tests -p "test_ota_mobile_manifest.py" -v

# Rust core 单测（9 用例：RFC 8032 TEST1/TEST2、生产 minisign legacy 0.8.19 向量、篡改/弱公钥/长度、ring 自签自验、FFI 导出/对象方法）
cd core
cargo test --offline -p jmail-api --lib ota::tests
```

- Python：`Ran 12 tests ... OK`。
- Rust：`test result: ok. 9 passed; 0 failed`。
- Harmony NAPI crate：`powershell -NoProfile -ExecutionPolicy Bypass -File harmony\rust\check-ohos.ps1` → `cargo check exit=0` / `CHECK OK`（aarch64-unknown-linux-ohos；仅 check，未重编 `.so`）。
- 生产签名链端到端（不发布）：用生产 minisign 钥对 `releases/v0.8.19` 产物在**临时目录**生成并回读 `manifest.json`+`.sig`（`--channel stable --out-dir <tmp>`），`OTA-MANIFEST-BUILD-RESULT=PASS`（manifest 1972B sha256=`02cea7319230cf38d33bc06bb1a79b6115293b4e941fb445e095a7b4d8d19dd4`，sig 64B sha256=`25bd7d0706785048b22185798fe3d99a501ae28d1b8d12af139dd33b7e06a7d4`）、`verify-local` PASS；仅本地临时文件，未上传、未写 `website/`。
- 只读线上产物回读（`verify-artifacts`，用上述生产签名的 0.8.19 临时清单，默认生产地址）：3/3 PASS —— apk64 26,044,891B sha256 `89d67f5f…4a11`；apkv7 20,625,065B sha256 `521b8177…1463`；hap 21,990,632B sha256 `c86fa5a6…fe06`（HEAD 200 + GET 200 + size/sha 对齐；未改线上任何文件）。

## 8. M2 / M3 / M4 待办（本 M1 未做）

- **M2 Android**：`OtaManager` 拉清单（no-cache）→ `verifyOtaSignature` → schema/ABI/minSdk/versionCode/minVersion/channel 校验 → 下载 → size/sha256 → APK 包名/versionCode/证书摘要（`613272…a7be0`）→ FileProvider + 系统安装器；关于页/设置 UI 改走本清单（不再读 Windows `latest.json`）；release keystore 硬失败改造与构建门禁属 M2。
- **M3 Harmony 阶段 A（已由 M3b 扩展）**：`JmailRepository.verifyOtaSignature` 消费签名清单 → 版本/平台/appId/api/`minVersion` 比较 → 提示 → 应用内下载（`request.agent`）→ 校验（size/SHA-256/HAP module）→ `DocumentViewPicker` 保存 → `viewData` best-effort/系统文件管理引导；不做应用内直接安装；beta 开关读 `/ota/mobile/beta/manifest.json`；失败不得显示“已是最新”。
- **M4**：`rolloutPercent` 桶算法（安装 ID 哈希）+ beta 渠道 UI + 发布闸门加项（mobile manifest 注册到发布脚本/硬序检查单）+ 官网 `/ota/` 目录部署与 nginx `Cache-Control: no-cache` 配置。
- **发布前**：`website/ota/` 目录尚未创建任何真实清单（本 M1 不产生 0.8.20 清单；0.8.20 产物构建后由发布会话用 §5.1 生成并按 §5.5 硬序发布）。
- **Harmony so/HAP**：`.so` 需在发布前按流程重建（`scripts/build-core-ohos.ps1`）后才包含 `verifyOtaSignature` NAPI 符号；0.8.20 HAP 当前为 debug profile（仅登记 UDID，普通设备安装受限）；release HAP / AppGallery 上架延后，In-house/上架另裁（见 `ota-release-checklist-0820.md`）。
- **版本对齐**：0.8.20 四处版本源（tauri.conf.json / core Cargo.toml / Android build.gradle.kts / Harmony app.json5）与 Android versionCode 80200、Harmony 33 由版本 bump 流程落实；本 M1 未改版本号。
