# DevEco 模拟器 NAPI 符号解析差异工单材料 v3 终版（最小纯 C 复现补齐）

> **工单号：D660404（2026-12-09 已提交华为开发者联盟，跟踪中）**——华为回复工单结论后回填本文件"跟踪记录"节。

> 提交渠道：华为开发者联盟工单（developer.huawei.com → 支持 → 在线提单，工具与平台类目）；或 DevEco Studio 26.0.1 Help → 联系技术支持（M）。
> 附件：本文件 + harmony/itest-x64/{PROBE-REPORT, mini_napi.c, s*.jpeg, p*.jpeg} + 双产物 readelf 输出 + hilog 时间窗。
> 提交前环境信息（已实测填入）：DevEco Studio **26.0.1.450**（build 261.23567.138.36.2601450）· HarmonyOS SDK default（API 26 组合）· 模拟器 emulator **5.1.0.235**（镜像 API 19）· 宿主 **Windows 10 Pro 10.0.19045 build 19045**。

## 标题

DevEco 模拟器 5.1.0.235（API 19，x86_64）未链接 libace_napi.z.so 的三方 Native so 无法解析 NAPI 导出符号，与 API 26 真机行为不一致，请确认是否为预期差异

## 一、现象摘要

Windows x86_64 宿主环境（DevEco Studio 26.0.1.450，模拟器 emulator 5.1.0.235，镜像 API 19）。HAP 内三方 Native cdylib（硬 UND 引用 NAPI 符号，NEEDED 仅 libc.so，未按 DevEco 模板显式链接 libace_napi.z.so）在冷启动重定位阶段报 `Error relocating .../libjmail_core_ohos.so: napi_create_promise: symbol not found`。同镜像 `/system/lib64/platformsdk/libace_napi.z.so` 已映射进应用进程，dlopen 取得的 handle 直取符号 100% 可达，但 `dlsym(RTLD_DEFAULT)` 不可见。同源码 arm64 产物在 API 26 真机全链通过。**最小纯 C NAPI 模块（不经过 Rust 工具链，NDK clang 直接编译）同形态复现同样失败**——已完全排除 Rust 工具链变量（见 §五）。初步定位为模拟器与真机在全局符号作用域上的行为差异，请确认是否为预期设计。

## 二、已证实事实

| 编号 | 事实 | 取证 |
|---|---|---|
| F1 | 安装成功，失败发生在重定位阶段，排除架构不兼容与路径不可达 | hdc install 日志、hilog 原文 |
| F2 | 主 so 为 dynsym GLOBAL DEFAULT UND，NEEDED 仅 libc.so（两产物构建配置一致） | llvm-readelf -d / --dyn-syms 双产物输出 |
| F3 | libace_napi.z.so 已在应用进程内映射 4 段 | 探针读取 /proc/self/maps |
| F4 | dlsym(RTLD_DEFAULT, napi_create_promise) 失败，dlerror 显示 so=/system/bin/appspawn | 探针 T1，两轮一致 |
| F5 | 显式 dlopen 后 dlsym(handle) 双符号解析成功 | 探针 T2/T3 |
| F6 | 显式 RTLD_GLOBAL 加载后 RTLD_DEFAULT 仍不可见，排除应用自行绕行 | 探针 T3/T4，两轮一致 |
| F7 | **最小纯 C NAPI 模块同形态复现失败**：NDK clang 直编（未链接 libace_napi.z.so，NEEDED 仅 libc.so，硬 UND napi_module_register+napi_create_promise），动态 import 报 `Error relocating .../libmini_napi.so: napi_module_register: symbol not found` | §五.6 + hilog 原文 |

隔离实验闭环：无硬 NAPI UND 的纯 C 探针 so 同 namespace 动态 import 一次通过（证明加载机制与路径可达）；最小纯 C NAPI 模块（硬 UND）同形态失败（证明与构建语言/工具链无关，符号作用域问题实锤）。

## 三、影响范围

仅限未建立 libace_napi.z.so 的 DT_NEEDED 依赖、且以硬 UND 方式引用 NAPI 符号的三方 so 集成方式。该形态在模拟器上无法完成基础功能验证，需转真机。已实测构建期直链 libace_napi.z.so 后恢复正常，说明影响限于默认未链接的集成方式，并非所有三方 Native 模块。

## 四、请协助确认

1. 模拟器 API 19 镜像中应用进程的全局符号作用域不包含 platformsdk 组的 libace_napi.z.so，是否为预期设计。
2. 若为预期差异，请在模拟器与真机的差异文档中补充该限制及推荐集成方式。
3. 若确认为非预期，请按缺陷处理并评估后续镜像修复。

## 五、复现步骤

1. HAP 内置三方 cdylib，硬 UND 引用 NAPI 符号，NEEDED 仅 libc.so；
2. `hdc -t 127.0.0.1:5555 install -r app.hap`；
3. `hdc shell aa start -a EntryAbility -b <包名>`；
4. 冷启动 hilog 出现 `Error relocating ...: napi_create_promise: symbol not found`；
5. 同 HAP 内动态 import 零硬 NAPI UND 探针 so，输出 T0 至 T4 证据；
6. **最小纯 C 复现**：`mini_napi.c`（仅 napi/native_api.h + napi_module_register 构造注册 + Init 调 napi_create_promise，共约 25 行）→ NDK clang `--target=x86_64-linux-ohos -shared -fPIC` 直编（**不链接 libace_napi.z.so**）→ readelf 确认 NEEDED 仅 libc.so、符号 GLOBAL DEFAULT UND → 同 HAP 动态 import → **同样报 `Error relocating .../libmini_napi.so: napi_module_register: symbol not found`**。

## 六、已实测绕行

1. 构建期为主 so 建立 DT_NEEDED 直链 libace_napi.z.so，解析通畅，符合官方模板默认做法；
2. 硬 UND 改 weak，运行时 dlopen 取 handle 后 dlsym(handle) 手工绑定，handle 直取可达；
3. 仅初始化时显式 GLOBAL dlopen 不足以恢复 RTLD_DEFAULT 解析，不可作为单独方案。

## 七、附件

探针报告两轮 T0 至 T4 原文（PROBE-REPORT-emulator-napi-scope.md）、探针源码（probe.c/napi_compat_shim.c）、最小复现源码与 so（mini_napi.c/libmini_napi.so）、双产物 readelf 输出、hilog 时间窗（$TEMP/mini-hilog.txt 快照）、截图（s*.jpeg/p*.jpeg）。

## 跟踪记录

| 日期 | 事件 |
|---|---|
| 2026-12-09 | 工单 D660404 提交（华为开发者联盟，类目：开发测试工具与套件/模拟器/手机模拟器，API 版本号=19）；预期 1~2 个工作日首复 |
| （待回填） | 华为首次回复 / 结论 / 影响后续镜像版本 |
