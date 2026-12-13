# ⛔ 本仓禁止推送（PUSH FORBIDDEN）

> 立规：LEAD 2026-12-13 裁定 ②；执行：Jmail.CN 父级会话，`.git/hooks/pre-push` 已硬拦。

## 一句话

**本仓（`Jmail\`）只是开发工作树，永远不作为推送源。推送只走干净副本 `..\backup\Jmail-clean-20261213\`。**

## 为什么

1. 2026-12-13 已把 `VIP/` 从本仓 14 个未推提交的历史中剔除（重写后基线 `ef09f2e`），并在此后于 HEAD 移除 `website-vip/`、`releases/`（`8c7836e`）。
2. 干净副本在**全史重写**基础上又剔除了 `VIP/` `website-vip/` `releases/` `website/downloads/`，其历史与本仓**已经分叉**（同一批提交、不同 hash）。
3. 因此在本仓执行任何 `git push` 都会把**已被剔除的 VIP 闭源代码/大二进制重新带回公开仓**——这是不可逆事故（旧提交可被 `git gc` 前的 reflog、被克隆的镜像长期保存）。
4. 硬拦已生效：`.git/hooks/pre-push` 检测到本仓推送直接 `exit 1`。

## 唯一例外：LEAD 一次性授权文件（2026-12-13 裁定 C）

推前由 **LEAD** 生成 `.git/LEAD-PUSH-AUTH`，三行：

```
head=<要推的完整 sha>
remote=<origin|github>
at=<时间戳>
```

hook 四项校验全过才放行：①`head` == 当前 `HEAD`（防授权后 HEAD 被改）②`remote` ∈ {origin, github} 且与本次推送目标一致 ③`refs/remotes/<remote>/main` 存在 ④该 ref 是 `HEAD` 的祖先（**只放快进**）。放行后打印一行 `AUDIT PUSH-ALLOWED …` 写入 `.git/PUSH-AUDIT.log` 并**删除授权文件**（一次性）。

**任何情况下不得 `git push --no-verify`、不得 `git push --force`**——`--no-verify` 会绕过本闸门，等于闸门不存在。

## 正确做法

| 场景 | 命令 |
|---|---|
| 发布/同步公开仓 | `cd ..\backup\Jmail-clean-20261213` → 在该副本内 `git push --force-with-lease --tags origin main`（需 LEAD 发 GO） |
| 让本仓跟随远端 | 先备份工作树在途改动，再 `git fetch origin` + `git reset --hard origin/main`；**不要 `rebase` 后直推** |
| 只是想看远端有什么 | `git fetch --dry-run origin`（只读，安全） |

## 解除条件

仅当 LEAD/LB 书面裁定「本仓与公开历史合并为一」并完成一次受控的 `fetch + reset --hard`（含工作树在途备份与解冻记录）后，才可移除 `.git/hooks/pre-push`。**在此之前任何声称"临时推一下没关系"的说法一律无效。**
