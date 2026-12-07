<?php
/**
 * 会员信息：Authorization: Bearer <token> 鉴权（nginx 需转发该头）
 * tokens 表 sha256 比对 + 过期校验 → 返回用户 JSON
 */

declare(strict_types=1);

require __DIR__ . '/config.php';

try {
    $token = vip_bearer_token();
    if ($token === '') {
        vip_fail('未登录或登录已过期。', 401);
    }

    $pdo = vip_db();
    $st = $pdo->prepare('SELECT t.expire_at AS token_expire,
                                u.id, u.email, u.vip_level, u.expire_at, u.created_at
                         FROM tokens t JOIN users u ON u.id = t.user_id
                         WHERE t.token_hash = :th LIMIT 1');
    $st->execute([':th' => vip_token_hash($token)]);
    $row = $st->fetch();

    if (!$row) {
        vip_fail('登录状态无效，请重新登录。', 401);
    }
    if (strtotime((string)$row['token_expire']) === false
        || strtotime((string)$row['token_expire']) < time()) {
        $del = $pdo->prepare('DELETE FROM tokens WHERE token_hash = :th');
        $del->execute([':th' => vip_token_hash($token)]);
        vip_fail('登录已过期，请重新登录。', 401);
    }

    vip_json(true, 'ok', [
        'user' => [
            'email'      => (string)$row['email'],
            'vip_level'  => (string)$row['vip_level'],
            'expire_at'  => $row['expire_at'],
            'created_at' => (string)$row['created_at'],
        ],
    ]);
} catch (Throwable $e) {
    error_log('[vip-me] ' . $e->getMessage());
    vip_fail('服务暂时不可用，请稍后重试。', 500);
}
