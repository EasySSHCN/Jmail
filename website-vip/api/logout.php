<?php
/**
 * 退出：销毁服务端 token（tokens 表）+ 会话 → JSON
 */

declare(strict_types=1);

require __DIR__ . '/config.php';

try {
    $token = vip_bearer_token();
    if ($token !== '') {
        $pdo = vip_db();
        $st = $pdo->prepare('DELETE FROM tokens WHERE token_hash = :th');
        $st->execute([':th' => vip_token_hash($token)]);
    }

    vip_session();
    $_SESSION = [];
    if (ini_get('session.use_cookies')) {
        $p = session_get_cookie_params();
        setcookie(session_name(), '', [
            'expires'  => time() - 42000,
            'path'     => $p['path'],
            'domain'   => $p['domain'],
            'secure'   => $p['secure'],
            'httponly' => $p['httponly'],
            'samesite' => $p['samesite'] ?? 'Lax',
        ]);
    }
    session_destroy();

    vip_json(true, '已退出。');
} catch (Throwable $e) {
    error_log('[vip-logout] ' . $e->getMessage());
    vip_fail('服务暂时不可用，请稍后重试。', 500);
}
