<?php
/**
 * Jmail VIP API 公共配置（jmail.vip 独立站）
 * 安全基线：PDO prepared 防 SQLi / 错误不泄露栈 / JSON 输出 / SQLite（jmail_vip.db）
 * 库与数据落盘 webroot 之外（/www/wwwroot/jmail_vip_data/），杜绝 HTTP 直链下载
 */

declare(strict_types=1);

define('VIP_DATA_DIR', dirname(__DIR__, 2) . '/jmail_vip_data');
define('VIP_DB_PATH', VIP_DATA_DIR . '/jmail_vip.db');
define('VIP_TOKEN_TTL', 30 * 86400); // 登录 token 30 天有效

// 不向客户端泄露任何错误细节
ini_set('display_errors', '0');
ini_set('log_errors', '1');
error_reporting(E_ALL);

/** 统一 JSON 输出并终止 */
function vip_json(bool $ok, string $msg, array $extra = []): void {
    if (!headers_sent()) {
        header('Content-Type: application/json; charset=utf-8', true);
        header('X-Content-Type-Options: nosniff');
        header('Referrer-Policy: no-referrer');
        header('Cache-Control: no-store');
    }
    echo json_encode(array_merge(['ok' => $ok, 'msg' => $msg], $extra), JSON_UNESCAPED_UNICODE);
    exit;
}

/** 失败输出（可选 HTTP 状态码） */
function vip_fail(string $msg, int $http = 400): void {
    if (!headers_sent() && $http !== 200) {
        http_response_code($http);
    }
    vip_json(false, $msg);
}

/** SQLite 连接（PDO prepared）+ 建表（幂等） */
function vip_db(): PDO {
    if (!is_dir(VIP_DATA_DIR)) {
        @mkdir(VIP_DATA_DIR, 0700, true);
    }
    $pdo = new PDO('sqlite:' . VIP_DB_PATH, null, null, [
        PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION,
        PDO::ATTR_DEFAULT_FETCH_MODE => PDO::FETCH_ASSOC,
    ]);
    $pdo->exec('PRAGMA journal_mode=WAL');
    $pdo->exec('PRAGMA busy_timeout=5000');
    vip_db_init($pdo);
    return $pdo;
}

function vip_db_init(PDO $pdo): void {
    $pdo->exec('CREATE TABLE IF NOT EXISTS users (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        email TEXT NOT NULL UNIQUE,
        pass_hash TEXT NOT NULL,
        created_at TEXT NOT NULL,
        vip_level TEXT NOT NULL DEFAULT \'vip\',
        expire_at TEXT
    )');
    $pdo->exec('CREATE TABLE IF NOT EXISTS tokens (
        token_hash TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL,
        created_at TEXT NOT NULL,
        expire_at TEXT NOT NULL
    )');
    $pdo->exec('CREATE INDEX IF NOT EXISTS idx_tokens_user ON tokens(user_id)');
}

/** 会话（验证码/速率限制用）；Cookie 收紧 */
function vip_session(): void {
    if (session_status() === PHP_SESSION_NONE) {
        if (session_id() === '' && !headers_sent()) {
            session_name('jmailvip');
            session_set_cookie_params([
                'lifetime' => 0,
                'path' => '/',
                'domain' => '',
                'secure' => (($_SERVER['HTTPS'] ?? '') !== '' && ($_SERVER['HTTPS'] ?? '') !== 'off')
                            || (($_SERVER['HTTP_X_FORWARDED_PROTO'] ?? '') === 'https'),
                'httponly' => true,
                'samesite' => 'Lax',
            ]);
            session_start();
        }
    }
}

/**
 * 速率限制：同一 session 在 $windowSec 窗口内最多 $max 次
 * 命中上限返回 false（调用方统一 429）
 */
function vip_rate_limit(string $key, int $max, int $windowSec): bool {
    vip_session();
    $now = time();
    if (!isset($_SESSION[$key]) || !is_array($_SESSION[$key])) {
        $_SESSION[$key] = [];
    }
    $_SESSION[$key] = array_values(array_filter($_SESSION[$key], static function ($ts) use ($now, $windowSec): bool {
        return is_int($ts) && ($now - $ts) < $windowSec;
    }));
    if (count($_SESSION[$key]) >= $max) {
        return false;
    }
    $_SESSION[$key][] = $now;
    return true;
}

/** 请求体解析：优先 JSON（前端 fetch），兼容表单编码 */
function vip_input(): array {
    $raw = file_get_contents('php://input');
    $data = json_decode($raw ?: '', true);
    if (is_array($data)) {
        return $data;
    }
    if (!empty($_POST)) {
        return $_POST;
    }
    return [];
}

/** token 服务端只存 sha256；明文仅签发时返回一次 */
function vip_token_hash(string $token): string {
    return hash('sha256', $token);
}

/** UTC ISO8601 时间串 */
function vip_now(): string {
    return gmdate('Y-m-d\TH:i:s\Z');
}

/** 从 Authorization: Bearer 头（或兜底 JSON body.token）取合法格式 token，失败返回空串 */
function vip_bearer_token(): string {
    $header = (string)($_SERVER['HTTP_AUTHORIZATION'] ?? ($_SERVER['REDIRECT_HTTP_AUTHORIZATION'] ?? ''));
    if (preg_match('/^\s*Bearer\s+([0-9a-fA-F]{64})\s*$/', $header, $m)) {
        return strtolower($m[1]);
    }
    $in = vip_input();
    $t = strtolower(trim((string)($in['token'] ?? '')));
    if (preg_match('/^[0-9a-f]{64}$/', $t)) {
        return $t;
    }
    return '';
}
