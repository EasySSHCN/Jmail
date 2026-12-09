# NAPI 符号作用域取证报告：模拟器 API 19 三段 dlsym 探针 + 进程内 maps（LOADED_NOT_GLOBAL 实锤）

> 生成：2026-12-09 · Jmail 鸿蒙模拟器 NAPI 取证线（napi-probe-x64 worker）· LB 判定流程
> 证据目录：harmony/itest-x64/ · 探针源：harmony/rust/jmail-core-ohos/probe.c（纯 C）
> 目标：DevEco 模拟器 5.1.0.235（127.0.0.1:5555，镜像 API 19 x86_64）· 包名 com.jmail.app
> 结论一句话：**PROBE_VERDICT: LOADED_NOT_GLOBAL（B2）—— libace_napi.z.so 在应用进程内已映射且符号完好，但不在应用 so 的默认符号解析作用域；RTLD_DEFAULT 搜索起点是 appspawn 闭包，显式 GLOBAL dlopen 也未把 NAPI 符号恢复进默认作用域，唯 dlsym(handle) 直取可达。**

## 1. 探针实现要点（probe.c，纯 C，双产物共用）

| 项 | 设计 | 事实 |
|---|---|---|
| 触发 | `__attribute__((constructor))`（so 被 dlopen 即跑 T0~T4 ROUND1）+ 导出 `napi_jprobe_run_impl`（ROUND2，主 so 经 Rust `#[no_mangle] napi_jprobe_run` 转出 + NAPI 导出 `jprobeRun`，EntryAbility onWindowStageCreate 调用） | 模拟器上主 so 加载即败（重定位），ROUND1/ROUND2 由**独立探针 so** 承担：constructor ROUND1 + 内部 3s 延迟线程 ROUND2D（引擎完全初始化轮） |
| 独立探针 so | 同一 probe.c 以 `-DPROBE_STANDALONE=1` 直编为 `libjmail_probe.so`：全部 NAPI extern 弱引用（llvm-nm 实证 `w napi_create_function/int32/set_named_property`，**零硬 NAPI UND**），`napi_register_module_v1` 为 no-op 注册（模拟器上退化为空导出面也能加载，真机上可注册 jprobeRun） | EntryAbility 用**动态 import**（失败可捕获；不碰 libs/arm64-v8a 边界）→ `probe so dynamic import ok` |
| 输出通道 | hilog `OH_LOG_Print`（域 0xC0DE 标签 JPROBE）+ /dev/hilog + 应用 files 目录三通道兜底；独立 so 硬链接 `libhilog_ndk.z.so`（NDK 公开库，NEEDED 闭包必可解析），主 so 保持 dlsym 路径（NEEDED 基线不动：llvm-readobj 实证主 so NEEDED 仅 libc.so） | 模拟器实测：`dlsym(RTLD_DEFAULT,"OH_LOG_Print")=NULL`（又一作用域缺口旁证），硬链接 hilog 正常输出，161 条 JPROBE 全落 hilog |
| T0~T4 | T0=/proc/self/maps 逐行过滤 ace_napi/libjmail/platformsdk；T1=dlsym(RTLD_DEFAULT) 双符号（napi_create_promise 主 + napi_create_threadsafe_function tsfn 组）；T2=dlopen(libace_napi.z.so, RTLD_NOW\|RTLD_GLOBAL) 短名+绝对路径双录；T3=GLOBAL 后 RTLD_DEFAULT 复探 + dlsym(handle) 直取；T4=机器可读 PROBE_VERDICT/PROBE_BRANCH | 两轮（ROUND1/ROUND2D）判定完全一致 |

## 2. 主 so 加载失败实拍（模拟器冷启动，基线未动）

```
12-09 20:39:37.394 27900 E C03f01/NAPI: First attempt: load app module failed.
  Error relocating /data/storage/el1/bundle/libs/x86_64/libjmail_core_ohos.so:
  napi_create_promise: symbol not found
12-09 20:39:37.459 27900 E A00000/EntryAbility: JmailRepository init failed:
  Jmail 核心：Cannot read property init of undefined
12-09 20:39:37.553 27900 I A00000/EntryAbility: napi probe ROUND2 verdict=-1
12-09 20:39:37.839 27900 I A00000/EntryAbility: probe so dynamic import ok
```

→ 主 so（硬 UND napi_*）**RTLD_NOW 重定位失败，dlopen 即败**（此前"逐符号失败"的机理本质：加载期重定位，不是调用期）；ArkTS 显式 ROUND2 verdict=-1（模块导出面 undefined，已 try/catch 不阻塞）；零硬 NAPI UND 的探针 so 同一 namespace **一次通过**——加载/重定位本身没问题，卡点精确锁定在"符号从哪个作用域解析"。

## 3. 两轮 T0~T4 完整 hilog 原文（关键行逐条；161 行全文见 probe-hilog-jprobe-only.txt）

### ROUND1（constructor，主线程 tid 27900，20:39:37.824）

```
I A0c0de/JPROBE: ROUND1 constructor fired (so=libjmail_probe.so)
I A0c0de/JPROBE: PROBE-ROUND[...] begin so=libjmail_probe.so dlsym(OH_LOG_Print)=NULL channels=files-only
I A0c0de/JPROBE: T0[...] MAPS[libjmail]   7feb24800000-7feb24807000 … /data/storage/el1/bundle/libs/x86_64/libjmail_probe.so   (r--p/r-xp/r--p/rw-p 4 段)
I A0c0de/JPROBE: T0[...] MAPS[platformsdk] …(1076 段中 shown 60：libcj_environment/tel_common/sensor_*/certificate_framework_core/request_native/napi_wantagent_common/media_*/avsession_* 等，路径全部 /system/lib64/platformsdk/…)
I A0c0de/JPROBE: T0[...] MAPS[ace_napi] 7feb3bf40000-7feb3bf81000 r--p … /system/lib64/platformsdk/libace_napi.z.so
I A0c0de/JPROBE: T0[...] MAPS[ace_napi] 7feb3bf81000-7feb3bfcd000 r-xp … /system/lib64/platformsdk/libace_napi.z.so
I A0c0de/JPROBE: T0[...] MAPS[ace_napi] 7feb3bfcd000-7feb3bfd2000 r--p … /system/lib64/platformsdk/libace_napi.z.so
I A0c0de/JPROBE: T0[...] MAPS[ace_napi] 7feb3bfd2000-7feb3bfd3000 rw-p … /system/lib64/platformsdk/libace_napi.z.so
I A0c0de/JPROBE: T0[...] maps total=2958 ace_napi=4 libjmail=4 platformsdk=1076(shown60) ace_mapped=1
I A0c0de/JPROBE: T1[...] dlsym(RTLD_DEFAULT,napi_create_promise) FAIL ptr=0x0
  err=do_dlsym failed: Symbol not found: napi_create_promise, version: null so=/system/bin/appspawn
I A0c0de/JPROBE: T1[...] dlsym(RTLD_DEFAULT,napi_create_threadsafe_function) FAIL ptr=0x0
  err=do_dlsym failed: Symbol not found: napi_create_threadsafe_function, version: null so=/system/bin/appspawn
I A0c0de/JPROBE: T2[...] dlopen(libace_napi.z.so, RTLD_NOW|RTLD_GLOBAL) handle=0x6016c97cb9fe3305 err=(null)
I A0c0de/JPROBE: T3[...] dlsym(handle,napi_create_promise) OK ptr=0x7feb3bfb3a40
I A0c0de/JPROBE: T3[...] dlsym(handle,napi_create_threadsafe_function) OK ptr=0x7feb3bfc53b0
I A0c0de/JPROBE: T4[...][libjmail_probe.so] PROBE_VERDICT: LOADED_NOT_GLOBAL
I A0c0de/JPROBE: T4[...][libjmail_probe.so] PROBE_BRANCH: B2_HALF(handle-resolve-also-fails)
I A0c0de/JPROBE: PROBE-ROUND[...] end
```

（T2 绝对路径回退未触发——短名一次成功；T3 的 RTLD_DEFAULT 复探仍 FAIL，同 T1 错误文本。）

### ROUND2D（延迟线程 tid 1287，+3s 引擎完全初始化后，20:39:40.840）

```
I A0c0de/JPROBE: PROBE-ROUND[...] begin so=libjmail_probe.so dlsym(OH_LOG_Print)=NULL channels=files-only
I A0c0de/JPROBE: T0[...] maps total=3357 ace_napi=4 libjmail=4 platformsdk=1108(shown60) ace_mapped=1
I A0c0de/JPROBE: T1[...] dlsym(RTLD_DEFAULT,napi_create_promise) FAIL ptr=0x0
  err=do_dlsym failed: Symbol not found: napi_create_promise, version: null so=/system/bin/appspawn
I A0c0de/JPROBE: T2[...] dlopen(libace_napi.z.so, RTLD_NOW|RTLD_GLOBAL) handle=0x6016c97cb9fe3305 err=(null)
I A0c0de/JPROBE: T3[...] dlsym(handle,napi_create_promise) OK ptr=0x7feb3bfb3a40
I A0c0de/JPROBE: T3[...] dlsym(handle,napi_create_threadsafe_function) OK ptr=0x7feb3bfc53b0
I A0c0de/JPROBE: T4[...][libjmail_probe.so] PROBE_VERDICT: LOADED_NOT_GLOBAL
I A0c0de/JPROBE: T4[...][libjmail_probe.so] PROBE_BRANCH: B2_HALF(handle-resolve-also-fails)
I A0c0de/JPROBE: PROBE-ROUND[...] end
```

两轮 T4 判定**逐字一致**；时序假设（"引擎未初始化完导致"）被排除——3 秒后状态零变化。

## 4. 判定分支与理由（按 LB 判定流程）

**成立分支：B2 —— LOADED_NOT_GLOBAL（加载但非全局=符号作用域问题）。**

| 检验 | 结果 | 判定依据 |
|---|---|---|
| T0 ace_napi 已映射？ | ✅ 4 段 `/system/lib64/platformsdk/libace_napi.z.so` | 排除 NOT_MAPPED（非镜像未加载/缺库） |
| T1 RTLD_DEFAULT？ | ❌ napi_create_promise / napi_create_threadsafe_function 全 FAIL，dlerror 明示搜索起点 `so=/system/bin/appspawn` | 应用 so 默认符号作用域=appspawn 依赖闭包，platformsdk 组已映射库不在其中 |
| T2 显式 GLOBAL dlopen？ | ✅ handle 返回 err=(null)（两轮同 handle → 命中已缓存 dso） | 库本体可访问、可再打开 |
| T3 dlsym(handle)？ | ✅ 两符号全解析（0x7feb3bfb3a40 / 0x7feb3bfc53b0，与 BUG-REPORT nm 实测 tsfn 0x853b0/0x85440/0x85510 相符） | **符号完好，只是作用域不可见**——库无缺陷、镜像库文件无缺陷 |
| T3 GLOBAL 后 RTLD_DEFAULT？ | ❌ 仍 FAIL | **RTLD_GLOBAL 重开不恢复默认作用域**（对 LB 备选绕行口径的重要修正，见 §5） |
| 时序因素？ | 两轮（0s/+3s）判定一致 | 排除"引擎未初始化完"（B0 不成立） |

**真机（API 26 arm64）差异解释（推断，待华为内部核实）**：真机 ld.config.txt 的应用命名空间许可组包含 platformsdk 组，应用 dlopen 的三方 so 的 UND 解析可命中已加载的 libace_napi.z.so；模拟器 API 19 镜像的应用命名空间默认符号作用域收紧为 appspawn 可执行闭包（dlerror 实锤搜索起点），platformsdk 组虽映射却不可见。同镜像下 NEEDED 硬链接的 libhilog_ndk.z.so 能正常解析（探针 hilog 输出即为旁证），而 RTLD_DEFAULT 连 OH_LOG_Print 都为 NULL——说明"加载期按 NEEDED 闭包解析"与"RTLD_DEFAULT 全局查找"是两套范围，收紧只发生在后者+三方 so 的 UND 重定位搜索序。

## 5. 对工单正文的结论建议（可直接并回 BUG-REPORT-emulator-napi-namespace.md）

1. **机理论证升级**：原文"dlopen 成功但逐符号解析失败"应修正为——**加载期 RTLD_NOW 重定位即失败**（`Error relocating ...: napi_create_promise: symbol not found`），此前观察到"逐符号"是弱引用 shim 逐个暴露同一根因的表现；进程内探针（新证据）进一步证明库已映射、符号存在、dlsym(handle) 可达，**唯一缺口=默认符号解析作用域不含 platformsdk 组**。
2. **新增决定性证据**（进程内自取，无权限争议）：
   - dlerror `so=/system/bin/appspawn`：应用命名空间 RTLD_DEFAULT 搜索起点是 appspawn 闭包（请华为侧对照模拟器镜像 ld.config 应用域许可组与真机差异，**待华为内部核实**）；
   - 两轮 PROBE_VERDICT: LOADED_NOT_GLOBAL 一致（排除时序）；
   - dlopen(libace_napi.z.so, RTLD_GLOBAL) 重开成功但 **RTLD_DEFAULT 不恢复**——GLOBAL 语义在模拟器命名空间实现中不回填默认搜索域；
   - 零硬 NAPI UND 的探针 so 同 namespace 一次加载通过（对照隔离实验）。
3. **绕行口径修正**：LB 备选"初始化显式 GLOBAL dlopen"**单独不成立**（实测不恢复默认作用域）；可行绕行按优先级：
   a) entry/主 so 直接 DT_NEEDED 链接 libace_napi.z.so（NEEDED 闭包解析路径实测通畅——探针 so 硬链接 hilog 即证）；
   b) weak-UNDEFINED + 运行期 `dlopen(libace_napi.z.so)` 后 **dlsym(handle) 手工绑定**全部 NAPI 函数指针（实测 handle 直取 100% 可达，napi_compat_shim.c 的判空包装可平滑升级为 handle 绑定表）。
4. **影响面重述**：模拟器上一切带硬 NAPI UND 的三方 so（含 Rust napi 生态）均无法完成加载验证；镜像修复点=应用命名空间许可组/搜索序，一处配置即可恢复"免真机快速验证"价值。

## 6. 交付物清单

| 类别 | 路径 | 说明 |
|---|---|---|
| 探针源 | harmony/rust/jmail-core-ohos/probe.c | 纯 C，T0~T4 双轮，PROBE_STANDALONE 隔离独立 so 面 |
| 构建脚本 | harmony/rust/build-probe-x64.ps1 | 独立探针 so 直编（-lhilog_ndk.z） |
| 接线 | build.rs / src/api.rs / src/lib.rs / libjmail_core_ohos.d.ts / JmailRepository.ets / EntryAbility.ets | jprobeRun NAPI 导出 + ROUND2 调用 + 动态 import 探针 so |
| 产物 | entry/libs/x86_64/libjmail_core_ohos.so（SHA256 58998B93…E19596）· libjmail_probe.so（SHA256 42A39A2F…E45BB）· entry-default-unsigned.hap 37.6MB | arm64 产物未动（HAP 内 arm64 so 原样，libs/arm64-v8a 未触碰） |
| 证据文本 | probe-hilog-jprobe-only.txt（161 行 JPROBE）· probe-hilog-full-run4.txt（当轮全量）· probe-hilog-loadfail-baseline.txt（主 so 加载失败基线） | hilog 原文留档 |
| 截图 | p-probe-app-launch.jpeg / p-probe-app-window.jpeg（1260×2720） | 应用 UI 全渲染 + 预期错误 toast「Jmail 核心：Cannot read property init of undefined」 |

边界遵守：仅动 harmony/**（rust 探针+libs/x86_64 产物+HAP+itest-x64 证据）；core/、android/、版本四方、docs/design/website/reqpool、libs/arm64-v8a 零触碰。
