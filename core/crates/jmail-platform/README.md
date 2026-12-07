# jmail-platform

**职责**：平台差异注入 trait 集合——`KeyStore`（凭据桥，D-15）、`Clock`、`ProxyProvider`（系统代理）、`Logger`（子系统分文件 + 脱敏，D-19）。核心不写平台分支（D-02），各端在壳工程实现这些 trait 后注入。

**边界**：
- 只依赖 `jmail-model`；定义契约，不含任何平台 API 调用。
- 各端实现落位：Windows 壳（DPAPI/主密码）、Android（Keystore）、鸿蒙（Asset Store）。

**不得做什么**（红线）：
- 不得在核心内直调 Win32/Android/HarmonyOS API——一切平台能力只经本 crate trait 注入。
- `KeyStore` 实现不得把明文凭据写盘/写日志；DB 只存 `cred_ref`（避坑 03⑦-6）。
- `Logger` 实现不得输出未脱敏的邮箱地址/服务器地址（D-19）。
