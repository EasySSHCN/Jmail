import io, glob, re, sys
"""静态检查：JmailRoutes.compose(...) 的调用点参数完整性。

背景（2026-12-12）：onForward 漏传 replyTo，导致转发页全空。这类"参数漏传"在
编译期完全合法（都有默认值），只有 UI 行为才暴露。用静态检查兜住。
"""
issues = []
for path in glob.glob("android/app/src/main/kotlin/**/*.kt", recursive=True):
    src = io.open(path, encoding="utf-8").read()
    for m in re.finditer(r"JmailRoutes\.compose\(([^)]*)\)", src):
        args = m.group(1)
        line = src[:m.start()].count("\n") + 1
        has_forward = "forward = true" in args or "forward=true" in args
        has_replyto = "replyTo" in args
        has_draft = "draft" in args
        has_thread = "threadId" in args
        # 规则：forward=true 必须同时有 replyTo（否则 ComposeScreen 预填拿不到 msg）
        if has_forward and not has_replyto:
            issues.append(f"{path}:{line}  forward=true 但缺 replyTo -> {args.strip()}")
        # 规则：forward=true 必须有 threadId
        if has_forward and not has_thread:
            issues.append(f"{path}:{line}  forward=true 但缺 threadId -> {args.strip()}")
if issues:
    print("FAIL: 发现 %d 处参数漏传" % len(issues))
    for i in issues: print("  " + i)
    sys.exit(1)
print("PASS: 所有 JmailRoutes.compose 调用参数完整")