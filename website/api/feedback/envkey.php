<?php
/**
 * GET /api/feedback/envkey.php —— 公开信封混淆密钥（Web 表单专用）
 *
 * 说明：本端点按设计公开（公开网页表单所需的信封密钥无法对访客保密），
 * master 的用途是协议完整性/轻量混淆，真实防护依赖 submit.php 限流
 * （同 IP 每小时 5 条、间隔 60 秒）与后台 admin 的 IP 白名单门禁。
 * 响应：{ ok:true, master:"<base64>", alg:"A256GCM-HS256" }
 */
require __DIR__ . '/common.php';

if (($_SERVER['REQUEST_METHOD'] ?? '') !== 'GET') fb_fail('仅支持 GET', 405);

// 频控：同 IP 每小时最多 30 次（防批量抓取噪音；正常表单访问 1 次即够）
if (!fb_ip_rate_ok(FB_DATA_DIR . '/envkey-ratelimit.json', 30)) {
  fb_fail('请求过于频繁，请稍后再试', 429);
}

$master = (string)(fb_keys()['master'] ?? '');
if ($master === '' || strpos($master, 'REPLACE_') === 0) fb_fail('服务端密钥未配置', 500);
fb_json_out(['ok' => true, 'master' => $master, 'alg' => 'A256GCM-HS256']);
