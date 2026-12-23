# M1-W14b Android UniFFI so 构建预热报告（m1-w14b-android-jni-report）

> 2026-12-05 · 执行档 GLM-5.3-Flash（子代理 m1w14b-android-jni）· 输入：AGENTS.md、docs/m1-w14-mobile-build-report.md、docs/m1-w9-report.md、docs/m1-w13-mobile-icons-report.md
> 文件域：`android/`（MainActivity 接线 + jniLibs 落位）、`core/.tools/`（perl shim/openssl 预编译/构建辅助批处理，临时构建资产）、`core/bindings/android/`（只读核对）、本报告。core crates 源码零改动（只读编译）。禁 git commit/push。

## 0. 结论先行

| 项 | 结果 |
|---|---|
| cargo-ndk 三 ABI cdylib 构建 | ✅ arm64-v8a / armeabi-v7a / x86_64 全部 EXIT=0 |
| jniLibs 落位 | ✅ 三目录各含 libjmail_api.so（16.3/11.8/17.5MB，全部 >1MB 门限） |
| gradle 集成（双 flavor） | ✅ assembleCnDebug + assembleGlobalDebug BUILD SUCCESSFUL 1m7s |
| APK 内 so 校验 | ✅ 双 flavor 各含 lib/{arm64-v8a,armeabi-v7a,x86_64}/libjmail_api.so，解压字节与 jniLibs 源文件精确一致 |
| UniFFI scaffolding 冒烟 | ✅ so 内 `uniffi_jmail_api` 命名空间符号在案（加载运行时实测待真机，§5 L1） |
| System.loadLibrary 接线 | ✅ MainActivity 静态块 try/catch 显式加载 + Log 告警（M2 JNA 接线前降级不 crash） |

**M2 Android 绑定集成的构建侧未知数清零：so 产出→落位→打包→APK 全链真实走通，唯真机加载冒烟待设备。**

## 1. 前置探测与环境记录

| 项 | 结果 |
|---|---|
| cargo-ndk | **未预装 → `cargo install cargo-ndk --locked` 联网安装 v4.1.2，耗时 98s** |
| ANDROID_NDK | `ANDROID_NDK_HOME` 空、`ANDROID_HOME=<USERPROFILE>/<USER>\AppData\Local\Android\Sdk` 下枚举命中 `ndk\android-ndk-r27c`（Pkg.Revision **27.2.12479018**，r27c）；构建时显式注入 ANDROID_NDK_HOME |
| Rust Android targets | `rustup target list --installed`：aarch64-linux-android / armv7-linux-androideabi / x86_64-linux-android（另 i686）全在案 ✅ |
| .cargo/config.toml | core/.cargo 仅 ohos 条目；**Android 无需补 linker 条目**（cargo-ndk 自注入 `-C linker=<NDK clang>`，实测成立） |
| crate-type | jmail-api Cargo.toml `["lib","cdylib"]` 已在案（W3 绑定再生成时配好）✅ |

## 2. 三 ABI 构建全链（失败→修复实录，M2 可复用配方）

### 2.1 依赖链关键事实

`jmail-api → rusqlite（SQLCipher 同源特性，R-20261204-008 在案）→ libsqlite3-sys bundled-sqlcipher → openssl-sys`。Android NDK sysroot 不像 ohos SDK 自带 openssl → openssl-sys 回退 **openssl-src 源码构建**（OpenSSL 3.6.3），而源码构建强依赖 perl。这是 Android so 与既有 ohos/W16 Windows 配方的核心分叉点。

### 2.2 逐关实录（6 关）

| # | 现象 | 根因 | 解法 |
|---|---|---|---|
| K1 | `perl not found` | 系统 PATH 无 perl | 命中 Git for Windows 自带 MSYS perl（`C:\Program Files\Git\usr\bin\perl.exe`，unix 路径语义正确） |
| K2 | Git perl 缺 `Locale/Maketext/Simple.pm` 等核心模块 | Git 发行版 perl 精简裁剪 | **Strawberry Perl 5.42.3.1 portable.zip**（GitHub release 直连失败，ghfast.top 镜像 134s 成功，SHA-256 与 release 精确一致）解压至 `core\.tools\perl` |
| K3 | Strawberry perl 被拒：*"doesn't produce Unix like paths"* | MSWin32 原生 perl 无 unix 路径语义，openssl 跨编 unix 目标明确拒绝 | 弃用 Strawberry 主 perl，改用 **Git MSYS perl + PERL5LIB 补缺模块**：从 Strawberry `perl/lib` 拷贝纯 Perl 模块（Locale/Maketext、IPC/Cmd、Params/Check、ExtUtils 全树、Pod 全树、Module/Load 等）入 `core\.tools\perl-shim-lib` |
| K4 | XS 模块污染：`Cwd object version 3.89 does not match bootstrap parameter 3.94` | 盲拷把 Strawberry 5.42 的 XS 绑定模块（Cwd/Encode/Data::Dumper/version 等）带入 Git perl 5.36 | **纪律：PERL5LIB shim 只放纯 Perl 模块，XS 一律用宿主 perl 自带**；清洗后 `use IPC::Cmd + ExtUtils::MakeMaker` 自检通过 |
| K5 | gmake `0xc0000135`（DLL 缺失） | Strawberry gmake.exe 单拷缺运行时 DLL | PATH 补 `$tools\perl\c\bin`；`make` shim = Strawberry gmake 4.4.1（mingw），unix Makefile 的 sh 命令由 Git usr/bin 的 sh/rm/ln 兜底 |
| K6 | `C:Users<USER>...clang.exe: command not found`（反斜杠被 MSYS sh 吃掉） | **cargo-ndk 无条件覆写 CC_<triple> 为反斜杠绝对路径**（显式注入正斜杠 CC_<triple> 双拼写被其覆盖，实测）；openssl unix Makefile 经 sh 展开时反斜杠即转义符 | **绕开 openssl-src 源码构建链**：复用其已解压 OpenSSL 3.6.3 源码（`target/<triple>/release/build/openssl-sys-*/out/openssl-build/build/src`）拷至 `core\.tools\openssl-build\src`，在我方受控环境手动交叉构建三份 openssl，再以 `OPENSSL_DIR` 喂给 openssl-sys（OPENSSL_NO_VENDOR=1） |

### 2.3 openssl 三份预编译产物（`core\.tools\openssl-build\<abi>`）

| ABI | Configure 目标 | 特殊项 | libcrypto.a | libssl.a |
|---|---|---|---|---|
| arm64-v8a | linux-aarch64 + `--target=aarch64-linux-android21` | — | 11,512,002 B | 2,067,854 B |
| armeabi-v7a | linux-armv4 + `--target=armv7a-linux-androideabi21` | **no-asm**（K8） | 7,329,012 B | —（同目录在案） |
| x86_64 | linux-x86_64 + `--target=x86_64-linux-android21` | — | 11,606,832 B | 2,093,006 B |

构建期再踩两坑（配方必读）：
- **K7 反斜杠 prefix 进 C 宏**：`--prefix=B:\...` 被嵌入 cversion.c 字符串宏，`\o` 报 hex escape 编译错 → **所有 prefix 路径必须正斜杠**；
- **K8 make 派生 perl 失明**：PERL5LIB 在 `make→sh→perl` 链上变形（MSYS 路径语义边界），且盘符冒号会被 unix perl 当列表分隔符 → 解法双保险：PERL5LIB 用 **MSYS 挂载格式 `/b/...`**（直连 perl 场景），make 场景用**命令行变量覆盖** `make ... "PERL=perl -I/b/.../perl-shim-lib"`（命令行变量优先于 Makefile 赋值且自动传子 make）；
- **K9 armv7 汇编目标错配**：首轮 armv7 openssl（带 asm）编译出 aarch64 对象（`ghashv8-armx.o is incompatible with armelf_linux_eabi`，NDK clang 无显式 target 时默认 aarch64）→ armv7 重建加 **no-asm**（纯 C 实现；性能优化 M2 再评估）。

串行构建判据纪律：批处理 `run.cmd` 文件重定向日志 + `exit /b %ERRORLEVEL%`（cmd `%VAR%` 解析期展开坑 / pwsh NativeCommandError 假 exit 1 坑，W14 P5 教训延续）。三份 openssl 总耗时 2327s。

### 2.4 cargo-ndk 三连构建（OPENSSL_DIR 喂库）

`cargo ndk -t <abi> -o android/app/src/main/jniLibs build --release -p jmail-api` × 3（各目标先清 openssl-sys/libsqlite3-sys build 缓存）：

| 目标 | EXIT | 产出 so | 备注 |
|---|---|---|---|
| arm64-v8a | 0 | 17,090,432 B | 首轮即过（预编译 openssl 命中） |
| armeabi-v7a | 0 | 12,418,620 B | no-asm openssl 重建后过；首轮 cargo 曾瞬时失败（增量重放即过，疑似 AV/锁竞态，W9 坑 4 同源） |
| x86_64 | 0 | 18,337,720 B | 4m26s |

## 3. jniLibs 落位与 gradle/APK 校验

| 产物 | 大小 | SHA-256（抽样 arm64） |
|---|---|---|
| `android/app/src/main/jniLibs/arm64-v8a/libjmail_api.so` | 17,090,432 B（16.3MB） | `4642A475C39A79B9E6C4AF05C19ABD152B22333442804F4856421A0A7FE3A6A7` |
| `android/app/src/main/jniLibs/armeabi-v7a/libjmail_api.so` | 12,418,620 B（11.8MB） | — |
| `android/app/src/main/jniLibs/x86_64/libjmail_api.so` | 18,337,720 B（17.5MB） | — |

- **gradle**：`gradlew assembleCnDebug assembleGlobalDebug --no-daemon` → **BUILD SUCCESSFUL in 1m 7s**（76 tasks），GRADLE_EXIT=0；MainActivity 接线改动随编译通过（零 Kotlin 错误）。
- **APK 校验**（aapt 36.0.0 list + ZipFile 解压尺寸核对）：双 flavor APK 各含 `lib/{arm64-v8a,armeabi-v7a,x86_64}/libjmail_api.so`，解压尺寸与 jniLibs 源文件**字节精确一致**；`app-cn-debug.apk` 77,338,754 B / `app-global-debug.apk` 77,338,766 B（较 W14 28.1MB 基线 +45.7MB ≈ 三 so 未压缩直入，debug APK 对齐页不压缩所致；release/ABI splits 体积收口 = M2 门禁项，W14 L4 同源）。
- `lib/x86/libandroidx.graphics.path.so` 为 androidx 依赖自带，非本任务产物。
- **符号冒烟**：arm64 so 字节扫描 `uniffi_jmail_api` 命名空间符号命中 ✅（UniFFI setup_scaffolding 导出在案；lib.rs:1771 + jmail_model re-export）。

## 4. System.loadLibrary 冒烟准备 + M2 完整接线清单

**接线现状**：`MainActivity` 加 `companion object` 静态块 `System.loadLibrary("jmail_api")`（try/catch UnsatisfiedLinkError → `Log.w("JmailNative")` 告警不阻塞骨架启动；成功打 `Log.i`）。注释标明 M2 接线后由生成代码接管、本占位删除。

**关键事实**：UniFFI 生成的 Kotlin 绑定（`core/bindings/android/uniffi/jmail_api/jmail_api.kt`，4954 行）**不用裸 System.loadLibrary，走 JNA**：`loadIndirect<UniffiLib>(componentName = "jmail_api")` → JNA `Native.load` 自动 dlopen `libjmail_api.so`。因此 `System.loadLibrary` 仅为本轮冒烟占位（显式验证 so 可加载），不是 M2 的正式加载路径。

**M2 完整接线清单（05 §3.1 + build.gradle.kts 既有 TODO 对齐）**：
1. `app/build.gradle.kts` 加 JNA 依赖 `net.java.dev.jna:jna:5.x@aar`（UniFFI Kotlin 硬依赖）+ kotlinx-coroutines（suspend FFI 需要）；
2. 启用 sourceSets：`java.srcDirs("../../core/bindings/android")`（现有 TODO 注释块原样启用即可，jmail_model.kt + jmail_api.kt 双包在仓库）；
3. jniLibs 维持 `src/main/jniLibs`（已就位）或切 `core/bindings/android/jniLibs` 统一收纳（二选一，勿双源）；
4. 启动 fail-fast：so 内嵌 `core_version + schema_version` 校验（05 §3.1 版本防错配；生成侧 `uniffi` metadata 有 version 字段可取）；
5. 删除 MainActivity 的 System.loadLibrary 占位，改由首个 binding 调用（或 `JmailApi()` bootstrap）触发 JNA 加载；
6. R8/proguard 规则：JNA 与 uniffi 生成类 keep 规则（release R8 门禁项）；
7. ABI splits 启用（build.gradle.kts 注释块，05 §7.1）+ release strip（本轮 so 未 strip，release 体积收口时 `llvm-strip --strip-unneeded` 或 AGP 自动）。

## 5. 遗留项

| # | 项 | 阶段 | 说明 |
|---|---|---|---|
| L1 | 真机 System.loadLibrary / JNA 加载实测 | M2 W1-2 | 本轮设备未连接；adb install + logcat 验证 `JmailNative` tag 流程已备好（接线代码就位，装即测） |
| L2 | openssl armv7 no-asm 性能折价 | M2 优化项 | 纯 C 实现密码学运算慢于 asm 版；如需恢复：NDK wrapper clang（带显式 target 的 `armv7a-linux-androideabi21-clang.cmd`）替代裸 clang 驱动 .S，或统一走 prebuilt 规范产物 |
| L3 | openssl 预编译产物归属 | M2 工程化 | `core/.tools/openssl-build`（约 90MB）为本地临时构建资产；M2 应固化为 CI 步骤或 vendored 配方（本报告 §2.2/§2.3 即配方全量） |
| L4 | release R8 + ABI splits + strip 体积收口 | M2 门禁 | APK 73.8MB debug 形态，release 收口路径 W14 L4 同源 |
| L5 | i686 target 未构建 | M2 备用 | x86（32位模拟器）场景如需，同配方加 `-t x86` 即可 |

## 6. 变更文件清单

| 文件 | 变更 |
|---|---|
| android/app/src/main/kotlin/com/jmail/app/MainActivity.kt | companion object + System.loadLibrary("jmail_api") try/catch 接线 + Log import |
| android/app/src/main/jniLibs/{arm64-v8a,armeabi-v7a,x86_64}/libjmail_api.so | 新增三 so（构建产物，gitignore 域内） |
| core/.tools/ | 新增临时构建资产：strawberry-perl-portable.zip、perl/（便携解压）、perl-shim-lib/（纯 Perl 模块 shim）、perl-shim-bin/make.exe（gmake 拷贝）、openssl-build/（源码 + 三 ABI 预编译 + run.cmd 构建批处理） |
| docs/m1-w14b-android-jni-report.md | 本报告（新增） |

构建产物（gitignore 域内）：android/app/build/outputs/apk/{cn,global}/debug/*.apk。零 git 操作；core crates 源码零写入（.tools 为任务书授权临时脚本区）；reqpool/.github/design/scripts/windows/website/harmony/docs 其他文档零写入。

——报告完（v1.0 · 2026-12-05 · m1w14b-android-jni）
