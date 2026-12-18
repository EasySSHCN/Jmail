<?php
/**
 * GET /api/download/token.php?f=<basename> —— 下载直链隐藏化：签名 Token 签发
 * （移植自 EasySSH 官网 api/download/token.php（R-20261119-007），按 LB 2026-12-14 指令）
 *
 * 流程：前端点击下载按钮 → fetch 本接口（f=basename）→ 返回 {ok, t, expires_in}
 *       → 前端 location.href = 'file.php?t=' + t（状态栏只见 token 端点）。
 *
 * 白名单：动态扫描 webroot downloads/ 下实际存在的
 *   Jmail-*.exe / Jmail-*.apk / Jmail-*.hap / SHA256SUMS
 *   + 旧用户升级救生包 Jmail-Upgrade-Fix*.cmd（2026-12-18 增，与 file.php 同口径）；
 *   白名单外一律 403，绝不透传任意路径（防路径穿越，basename 只取最后一段）。
 *
 * token 策略（相对 EasySSH 简化：滑动窗口改为「当日有效」）：
 *   token = 随机 32 hex + "." + HMAC-SHA256(前半段, 密钥) hex（总长 97）
 *   密钥持久化在 webroot 之外 data/download-secret.txt（不存在时 0600 创建，64 hex；部署时由服务器侧自动生成，不入仓）。
 *   会话记录 data/download-sessions.json：{ file, ip, created, expires_at, last_activity, active_conns }
 *   有效期 = 当日（本地零点前有效，expires_at = 当日 23:59:59.999）；file.php 逐次校验 expires_at。
 *   同 token 并发上限 16（file.php 校验），本接口复用预检；
 *   IP 绑定宽松模式 IP_BIND_MODE='loose24'：同 /24 网段放行（可 'strict'/'off'，两文件须一致）。
 *   同 file + 同网段窗口内已有活跃会话 → 直接复用（防刷 token）。
 *
 * 存储：data/（webroot 之外，HTTP 不可直接访问）；同 IP 限频复用 fb_ip_rate_ok。
 */

require __DIR__ . '/../feedback/common.php';   // fb_client_ip / fb_ip_rate_ok / fb_json_file_load / fb_json_file_save

// ==================== 常量（与 file.php 保持一致） ====================
define('DL_DATA_DIR', '/www/wwwroot/jmail-data'); // 服务器绝对路径：open_basedir 白名单内（/www/wwwroot/jmail-data）、webroot 之外；secret 不入仓纪律不变
define('DL_SECRET', DL_DATA_DIR . '/download-secret.txt');
define('DL_SESSIONS', DL_DATA_DIR . '/download-sessions.json');
define('DL_RATE_FILE', DL_DATA_DIR . '/download-token-ratelimit.json');
define('DL_WEBROOT', dirname(__DIR__, 2));                          // = /www/wwwroot/jmail.cn
define('DL_DOWNLOADS', DL_WEBROOT . '/downloads');
define('DL_CONCURRENCY_MAX', 16);              // 同 token 并发上限
define('DL_RATE_PER_HOUR', 60);                // 同 IP 签发上限（滑动小时窗）
define('IP_BIND_MODE', 'loose24');             // 'loose24' | 'strict' | 'off'

// ==================== 工具 ====================
function dl_json_out($obj, $code = 200) {
  http_response_code($code);
  header('Content-Type: application/json; charset=utf-8');
  header('Cache-Control: no-store');
  echo json_encode($obj, JSON_UNESCAPED_UNICODE);
  exit;
}

function dl_fail($msg, $code = 400) { dl_json_out(['ok' => false, 'message' => $msg], $code); }

/** 读取（不存在则 0600 创建）HMAC 密钥（64 hex） */
function dl_secret() {
  if (is_readable(DL_SECRET)) {
    $s = trim((string)file_get_contents(DL_SECRET));
    if (preg_match('/^[0-9a-f]{64}$/', $s)) return $s;
  }
  if (!is_dir(DL_DATA_DIR)) @mkdir(DL_DATA_DIR, 0775, true);
  $s = bin2hex(random_bytes(32));
  if (@file_put_contents(DL_SECRET, $s . "\n", LOCK_EX) === false) dl_fail('密钥初始化失败', 500);
  @chmod(DL_SECRET, 0600);
  return $s;
}

/**
 * 白名单：扫描 downloads/ 下实际存在的产物（basename => true）。
 * 与 SHA256SUMS 口径一致：三端当前与历史版本安装包 + 校验清单。
 */
function dl_whitelist() {
  $out = [];
  foreach ((array)@glob(DL_DOWNLOADS . '/Jmail-*.exe') as $f) { $out[basename($f)] = true; }
  foreach ((array)@glob(DL_DOWNLOADS . '/Jmail-*.apk') as $f) { $out[basename($f)] = true; }
  foreach ((array)@glob(DL_DOWNLOADS . '/Jmail-*.hap') as $f) { $out[basename($f)] = true; }
  // 旧用户升级救生包（0.8.15/0.8.16 → 0.8.17 一次性修复助手）：非 exe/apk/hap，须显式纳入
  foreach ((array)@glob(DL_DOWNLOADS . '/Jmail-Upgrade-Fix*.cmd') as $f) { $out[basename($f)] = true; }
  foreach ((array)@glob(DL_DOWNLOADS . '/SHA256SUMS') as $f) { $out[basename($f)] = true; }
  return $out;
}

/** /24 网段化（IPv4），IPv6 按完整地址 */
function dl_ip_key($ip) {
  if (IP_BIND_MODE === 'off') return '';
  if (IP_BIND_MODE === 'strict') return (string)$ip;
  if (filter_var($ip, FILTER_VALIDATE_IP, FILTER_FLAG_IPV4)) return long2ip(ip2long($ip) & 0xFFFFFF00); // /24
  return (string)$ip;
}

// ==================== 主流程 ====================
header('Cache-Control: no-store');

$now = (int)(microtime(true) * 1000);
$ip = fb_client_ip();

// 同 IP 限频（滑动小时窗口，复用 feedback/common.php）
if (!fb_ip_rate_ok(DL_RATE_FILE, DL_RATE_PER_HOUR, 3600 * 1000, 5000)) {
  dl_fail('请求过于频繁，请稍后再试', 429);
}

// f 参数：仅 basename，白名单校验
$f = isset($_REQUEST['f']) ? basename((string)$_REQUEST['f']) : '';
if ($f === '' || !isset(dl_whitelist()[$f])) {
  dl_fail('文件不存在或不在下载清单内', 403);
}

// 当日有效：expires_at = 本地当日 23:59:59.999
$expiresAt = (mktime(23, 59, 59, (int)date('n'), (int)date('j'), (int)date('Y')) + 1) * 1000;
$expiresIn = max(1, (int)round(($expiresAt - $now) / 1000));

// ---- 会话管理 ----
$sessions = fb_json_file_load(DL_SESSIONS);
if (!is_array($sessions)) $sessions = [];

// 清理：过期（跨日）会话
foreach ($sessions as $id => $s) {
  if (!is_array($s) || $now > (int)($s['expires_at'] ?? 0)) unset($sessions[$id]);
}
if (count($sessions) > 3000) $sessions = array_slice($sessions, -1500, null, true); // 防膨胀

// 已有同 file + 同网段(或同IP)且当日仍有效的活跃会话 → 直接复用（避免刷 token）
$reuse = null;
foreach ($sessions as $id => $s) {
  if (!is_array($s) || (string)($s['file'] ?? '') !== $f) continue;
  if ($now > (int)($s['expires_at'] ?? 0)) continue;
  if ((int)($s['active_conns'] ?? 0) >= DL_CONCURRENCY_MAX) continue;
  if (dl_ip_key((string)($s['ip'] ?? '')) !== dl_ip_key($ip)) continue;
  $reuse = $id;
  break;
}

$secret = dl_secret();

if ($reuse !== null) {
  $sessions[$reuse]['last_activity'] = $now;
  fb_json_file_save(DL_SESSIONS, $sessions);
  $id = $reuse; // 会话 id 即 token 前半段；以当前密钥重签（密钥不变则同串）
  $t = $id . '.' . hash_hmac('sha256', $id, $secret);
  dl_json_out(['ok' => true, 't' => $t, 'expires_in' => $expiresIn]);
}

// ---- 新签发 ----
$id = bin2hex(random_bytes(16));
$sessions[$id] = [
  'file' => $f,
  'ip' => (string)$ip,
  'created' => $now,
  'expires_at' => $expiresAt,
  'last_activity' => $now,
  'active_conns' => 0,
];
fb_json_file_save(DL_SESSIONS, $sessions);

$t = $id . '.' . hash_hmac('sha256', $id, $secret);
dl_json_out(['ok' => true, 't' => $t, 'expires_in' => $expiresIn]);
