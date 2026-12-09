# DevEco Studio 模拟器工单材料 v2（探针取证终版）

> 生成：2026-12-09 · Jmail 项目 · 证据链：harmony/itest-x64/（PROBE-REPORT 两轮 T0-T4 hilog 逐行原文 + 截图 + 探针源码）
> 提交渠道：华为开发者联盟工单（developer.huawei.com → 支持 → 在线提单，工具与平台类目）；或 DevEco Studio ≥26.0.0 Help → Collect Logs and Diagnostic Data / Feedback 工具窗按钮回传日志后附本材料。
> 工单标题建议：**DevEco 模拟器 5.1.0.235（API 19，x86_64）三方 Native so 运行时无法解析 libace_napi.z.so 导出符号——探针定位为全局符号作用域未包含 platformsdk 组，请核查镜像应用命名空间配置**

---

## 一、已证实事实（进程内探针实锤，两轮判定一致）

环境：Windows x86_64 宿主 · DevEco Studio hvigor 6 · 模拟器 emulator 5.1.0.235（镜像 API 19）· 被测：HAP 内三方 Native cdylib（Rust cdylib + 手写 NAPI 绑定，EM_X86_64 实证）· 对照：同源码 arm64 产物在 API 26 真机全链通过。

| # | 实锤 | 取证方式 |
|---|---|---|
| F1 | 三方 so 安装、dlopen 路径可访问（排除 namespace 拒载与架构不兼容：`install bundle successfully` + 冷启动 hilog 显示失败发生在**重定位阶段**） | `hdc install` + hilog `Error relocating .../libjmail_core_ohos.so: napi_create_promise: symbol not found` |
| F2 | 主 so 为**硬 UND 引用**（dynsym GLOBAL DEFAULT UND）+ RTLD_NOW 加载 → **重定位期即死**（constructor/ArkTS 均不可达）；NEEDED 仅 libc.so——未链接 libace_napi.z.so，NAPI 符号依赖运行时全局作用域 | `llvm-readelf -d / --dyn-syms`（双产物构建配置一致，排除构建差异） |
| F3 | **libace_napi.z.so 在应用进程内已映射**（/proc/self/maps：`/system/lib64/platformsdk/libace_napi.z.so` 4 段；maps 总行 2958，platformsdk 1076 段）——排除"库未加载" | 独立探针 so（零硬 NAPI UND，同 namespace 动态 import 一次通过）进程内读取 |
| F4 | `dlsym(RTLD_DEFAULT, "napi_create_promise")` **失败**，dlerror：`Symbol not found ... so=/system/bin/appspawn` → **全局作用域起点为 appspawn 闭包，platformsdk 组不可见** | 探针 T1（两轮一致） |
| F5 | `dlopen("/system/lib64/platformsdk/libace_napi.z.so", RTLD_NOW\|RTLD_GLOBAL)` **成功**（handle 两轮同值）；`dlsym(handle, ...)` 双符号 100% 解析（napi_create_promise=0x7feb3bfb3a40 等）——**符号本体完全可达，仅作用域缺位** | 探针 T2/T3 |
| F6 | **GLOBAL 重开不回填默认搜索域**：T2 显式 GLOBAL 加载成功后，`dlsym(RTLD_DEFAULT, ...)` 仍失败 → 排除"应用可自行绕行"；两轮（constructor + 引擎初始化后延迟 3s 线程）判定一致 → 排除时序 | 探针 T3/T4 |

隔离实验：纯 C 探针 so（无任何硬 NAPI UND，仅 dlsym/dlopen/hilog）在同 namespace 动态 import 一次通过——**排除 Rust 工具链与 napi 生态变量**。

## 二、待验证推断（标注推断，待华为侧内部核实）

1. 真机（API 26）同源码同绑定方式解析全通过 → 推断真机镜像的 ld.config.txt 应用命名空间包含 platformsdk 组（或引擎以 RTLD_GLOBAL 加载 NAPI 库）；模拟器镜像（API 19）收紧或缺失该配置。**模拟器内 shell uid=2000 无法读取 ld.config.txt 取证，请华为侧提供该镜像的应用命名空间配置片段核实。**
2. 正交变量待补：当前对照同时变更架构（x86_64/arm64）、系统版本（API 19/26）、设备形态（模拟器/真机）三变量。建议华为侧内部在 API 26 x86_64 模拟器与 API 19 arm64 设备复核定位是否镜像版本专属。
3. 模拟器与真机公开差异清单未见 Native so 符号作用域相关条目——若属预期差异，请公示文档。

## 三、影响

任何 DevEco 工程外构建的 NAPI 模块（Rust napi 生态 / 手写 C NAPI / NDK clang 直接编译）在模拟器上**冷启动重定位即失败**，无法做基础功能验证（连 NAPI 1.x 的 napi_create_promise 都不可达），模拟器"免真机快速验证"价值对三方 Native 场景失效。

## 四、期望要求（具体化）

1. 请核查模拟器 API 19 镜像 ld.config.txt 中**应用命名空间的搜索路径与共享库组是否包含 platformsdk**（appspawn 全局作用域起点不可见 libace_napi.z.so 是否预期）；
2. 如为预期差异，请提供**模拟器专用白名单文档与临时绕行指引**；
3. 建议在模拟器能力矩阵文档中公示"三方 Native so NAPI 符号作用域"限制项。

## 五、复现步骤

1. HAP：libs/x86_64/libjmail_core_ohos.so（三方 cdylib，硬 UND NAPI 符号，NEEDED 仅 libc.so）；
2. `hdc -t 127.0.0.1:5555 install -r app.hap` → success；
3. `hdc shell aa start -a EntryAbility -b <pkg>` → hilog 冷启动窗口出现 `Error relocating ...: napi_create_promise: symbol not found`（RTLD_NOW 重定位期）；
4. 探针对照：附零硬 NAPI UND 的探针 so 同 HAP 内动态 import → 一次通过，输出 T0-T4 证据（见 §一）。

## 六、附：应用侧临时绕行（按有效性排序，均已实测）

1. **主 so DT_NEEDED 直链 libace_napi.z.so**（构建期 target_link_libraries / Rust build-script 注入 `-l` 依赖）——NEEDED 闭包解析实测通畅（探针硬链接 libhilog_ndk.z.so 同路径旁证）；
2. **硬 UND 全部改 weak（`__attribute__((weak))`）+ 运行时 dlopen(RTLD_GLOBAL) 取 handle 后 dlsym(handle) 手工绑定**——handle 直取 100% 可达（注意：GLOBAL 重开不回填 RTLD_DEFAULT 域，必须用 handle 直取，见 F6）；
3. 不可行项备案：仅"初始化时显式 GLOBAL dlopen"**不足以**恢复 RTLD_DEFAULT 解析（F6）。

---

## 附：原文 v1 措辞修正对照（内部记录，工单正文已按 v2 表述）

| v1 原文 | v2 修正 |
|---|---|
| "判定为模拟器对三方 so 的动态链接 namespace 可见性缺口" | "探针定位为全局符号作用域未包含 platformsdk 组（appspawn 闭包起点）——dlopen 可达、重定位不可达，机理为符号作用域而非 namespace 拒载" |
| "库本身导出齐全" | "导出齐全 **且已映射入进程（4 段）**，但导出齐全不等于进程内全局可见" |
| "真机 ld.config.txt 允许应用域解析 platformsdk 组" | 标注"据真机行为推断，待华为侧内部核实" |
| "期望行为"笼统 | 具体化为核查模拟器 API19 镜像 ld.config 应用命名空间搜索路径/共享库组 + 如为预期差异提供白名单文档与绕行指引 |
| "dlopen 成功逐符号失败" | 机理修正：主 so 硬 UND 在 **RTLD_NOW 重定位阶段**即失败（dlopen 本身返回错误），逐符号失败表述仅适用于 weak 化后场景 |
