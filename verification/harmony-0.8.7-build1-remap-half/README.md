# build#1 的 `.so` —— "remap 半失效"实物证据（保留件，勿删）

> 保留原因（LEAD 2026-12-14 22:51 提醒 + 本项目纪律「哈希一旦不可复核，不得继续作为通过依据」）：
> 这份 `.so` 是 `--remap-path-prefix` **只部分生效**的实物，是后来四组受控实验与顺序修正的唯一物证。
> **不要用新版覆盖它。**

## 文件

| 文件 | 字节 | SHA-256 |
|---|---|---|
| `build1.hap` | 22,724,196 | `505f0ea5d0c77ce2335c871cdad9c6eb312a3b501f6313f53fe0606b24ad4a08` |
| `build1-libjmail_core_ohos.so`（从上述 HAP 解出） | 20,715,584 | `742d75449c85b097f09a6974122efb01b43bb340dca353971cab882aa522c1eb` |

来源：官网 `downloads/_superseded/Jmail-0.8.7-harmony-signed.hap.505f0ea5.bak`（2026-12-14 取回）。

## 它证明了什么

build#1（`config.toml` 第一版：最具体前缀在最前、最宽的 `B:\Users\ZhenAn=~` 在最后）的扫描结果：

```
\ZhenAn            = 0     ✅ 已重映射
B:\Users           = 0     ✅ 已重映射
B:\dev             = 0     ✅ 已重映射
deepseek-harness   = 21    ❌ 未处理
default-workspace  = 21    ❌ 未处理
\.cargo            = 404   ❌ 未处理
```

样本：
```
~\Documents\deepseek-harness\default-workspace\Jmail\core\crates\jmail-crypto
dev\.cargo\registry\src\rsproxy.cn-e3de039b2554c837\aho-corasick-1.1.5\src\packed\rabinkarp.rs
```

**读法**：`~\…` 说明 `B:\Users\ZhenAn` → `~` 赢了；`dev\.cargo\…` 说明 `B:\dev` → `dev` 赢了。
⇒ **宽（短）前缀覆盖了窄（长）前缀**，中间段原样保留。

## 结论（已由四组受控实验确认，不是推测）

`--remap-path-prefix` 多条时是 **last-match-wins（后出现者覆盖）**，不是"最长前缀优先"。

| 组 | 规则顺序 | `file!()` 输出 |
|---|---|---|
| A | 无 remap | `B:\Users\ZhenAn\Documents\...\Jmail\probe1.rs` |
| B | 只放长前缀 | `SENTINEL_LONG\probe1.rs` |
| C | 长在前 + 短在后 | `~SHORT\Documents\deepseek-harness\...` |
| D | 短在前 + 长在后 | `SENTINEL_LONG\probe1.rs` |

⇒ **正确写法：宽 → 窄，把最具体的放最后。** build#2 按此排列后，9 类禁用词全部 0。

## build#2 对照（当前发布物）

| | 字节 | SHA-256 | 残留 |
|---|---|---|---|
| `.so` | 20,711,728 | `4d7dbb924ff93c4db56abc7450d11c96daba71487168192b2aed4cc99ad44293` | **0** |
| HAP | 21,780,012 | `5c2ac67383bc9517565c6403ba9f3d20bb3c18b240acf99b6bb05105f8cdc6cb` | **0**（buildMode=release） |

差 **4,096B** —— 正是 remap 把长路径缩短后省下的量。
