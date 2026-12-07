<?php
/**
 * 登录：验证码 + password_verify → 签发 token（random_bytes 32B hex）
 * 服务端只存 sha256(token)，30 天有效 → JSON { token, user }
 * 速率限制：同 session 10 分钟 5 次
 */

declare(strict_types=1);

require __DIR__ . '/config.php';

try {
    if (!vip_rate_limit('login_attempts', 5, 600)) {
        vip_fail('尝试过于频繁，请 10 分钟后再试。', 429);
    }

    $in = vip_input();
    $email = strtolower(trim((string)($in['email'] ?? '')));
    $password = (string)($in['password'] ?? '');
    $captcha = strtolower(trim((string)($in['captcha'] ?? '')));

    vip_session();
    $answer = (string)($_SESSION['captcha'] ?? '');
    $_SESSION['captcha'] = '';
    if ($answer === '' || $captcha === '' || !hash_equals($answer, $captcha)) {
        vip_fail('验证码不正确或已过期，请刷新后重试。');
    }

    $pdo = vip_db();
    $st = $pdo->prepare('SELECT id, email, pass_hash, vip_level, expire_at, created_at
                         FROM users WHERE email = :email LIMIT 1');
    $st->execute([':email' => $email]);
    $user = $st->fetch();

    if (!$user || !password_verify($password, (string)$user['pass_hash'])) {
        // 统一话术，不暴露「邮箱不存在」
        vip_fail('邮箱或密码不正确。', 401);
    }

    $token = bin2hex(random_bytes(32));
    $expireTs = time() + VIP_TOKEN_TTL;
    $st = $pdo->prepare('INSERT INTO tokens (token_hash, user_id, created_at, expire_at)
                         VALUES (:th, :uid, :created, :expire)');
    $st->execute([
        ':th'      => vip_token_hash($token),
        ':uid'     => (int)$user['id'],
        ':created' => vip_now(),
        ':expire'  => gmdate('Y-m-d\TH:i:s\Z', $expireTs),
    ]);

    vip_json(true, '登录成功。', [
        'token' => $token,
        'user'  => [
            'email'      => (string)$user['email'],
            'vip_level'  => (string)$user['vip_level'],
            'expire_at'  => $user['expire_at'],
            'created_at' => (string)$user['created_at'],
        ],
    ]);
} catch (Throwable $e) {
    error_log('[vip-login] ' . $e->getMessage());
    vip_fail('服务暂时不可用，请稍后重试。', 500);
}
