# OpenSSL 静态库来源（aarch64-linux-ohos）

| 项 | 值 |
|---|---|
| 版本 | OpenSSL 3.0.15（EasyRDP ohos-deps 交叉编） |
| 目标三元组 | `aarch64-unknown-linux-ohos`（与 Jmail 鸿蒙 .so 同 target） |
| 原始位置 | `%TEMP%\easyrdp-ohos-poc\openssl-ohos\install`（EasyRDP 构建目标，会被反复重建） |
| 导入时刻 | 2026-12-14 05:0x（Jmail.CN 父级） |
| 文件数 / 体积 | 140 文件 / 10.4 MB |
| libcrypto.a | 7,763,906 B · sha256 `466840e1f7096ca9…` |
| libssl.a | 1,160,508 B · sha256 `103fcb9da89f4e14…` |

**为什么复制而不是直接复用 %TEMP%**：该目录是 EasyRDP `ohos-deps` 子代理（3–6h 交叉编 OpenSSL+FreeRDP）的构建目标，会被反复重写（2026-12-14 04:41:38 实测到变动）；直接链接可能拿到半成品。复制进项目后，`OPENSSL_DIR` 指向此目录，产物可复现。

**对产物可比性的影响**：OpenSSL 来自**另一个项目**的构建（EasyRDP），但**同 target、同 NDK/sysroot**。若需完全自证，可用 `scripts\build-core-ohos.ps1` 的 vendored 分支（perl 已就绪）重编一份替换本目录。

**更新方式**：删除本目录 → 重跑 `build-core-ohos.ps1`（会自动从 %TEMP% 重新导入），或手工 `copy` 新版本覆盖后更新上表哈希。